//! What every program is linked to. An interface is offered whether or not the
//! run may use it, so a refusal is the answer to a call, not a failed start.
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

use guest_sandbox::{Floor, Guest, wasmtime};
use tokio::sync::Semaphore;
use wasmtime::component::{Accessor, HasData, Linker, Resource};
use wasmtime::{Engine, Result};
use wasmtime_wasi::p2::bindings::sockets as v2;
use wasmtime_wasi::p2::{self, DynPollable, SocketError};
use wasmtime_wasi::p3;
use wasmtime_wasi::p3::bindings::sockets as v3;
use wasmtime_wasi::sockets::{WasiSockets, WasiSocketsCtxView, WasiSocketsView as _};
use wasmtime_wasi_http::{
    Error as HttpError, RequestOptions, WasiBody, WasiHttp, WasiHttpCtx, WasiHttpCtxView,
    WasiHttpHooks, default_hooks,
};

use crate::network::{Policy, domain};

/// One run's part of its store, beside what `guest-sandbox` keeps there.
pub(crate) struct Access {
    policy: Policy,
    lookups: BTreeMap<u32, String>,
    http: WasiHttpCtx,
    requests: Requests,
}

impl Access {
    /// `requests` limits how many the run may have open at a time.
    pub fn new(policy: Policy, requests: usize) -> Self {
        Self {
            requests: Requests {
                policy: policy.clone(),
                room: Arc::new(Semaphore::new(requests.min(Semaphore::MAX_PERMITS))),
            },
            policy,
            lookups: BTreeMap::new(),
            http: WasiHttpCtx::new(),
        }
    }
}

pub(crate) fn linker(engine: &Engine) -> Result<Linker<Guest<Access>>> {
    let mut linker = Linker::new(engine);
    let l = &mut linker;
    // A 0.3 program may use 0.2 through its language runtime. Bind the
    // versioned interfaces independently of the exported entry point.
    guest_sandbox::link_wasi(l, Floor::Interactive)?;
    p3::cli::add_to_linker(l)?;
    p3::clocks::add_to_linker(l)?;
    p3::filesystem::add_to_linker(l)?;
    p3::random::add_to_linker(l)?;

    let options = p2::bindings::LinkOptions::default();
    v2::network::add_to_linker::<_, WasiSockets>(l, &(&options).into(), |g| g.sockets())?;
    v2::instance_network::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v2::tcp::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v2::tcp_create_socket::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v2::udp::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v2::udp_create_socket::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v2::ip_name_lookup::add_to_linker::<_, Names>(l, names)?;
    v3::types::add_to_linker::<_, WasiSockets>(l, |g| g.sockets())?;
    v3::ip_name_lookup::add_to_linker::<_, Names>(l, names)?;

    {
        use wasmtime_wasi_http::p2::bindings::LinkOptions;
        use wasmtime_wasi_http::p2::bindings::http::{outgoing_handler, types};
        outgoing_handler::add_to_linker::<_, WasiHttp>(l, http)?;
        types::add_to_linker::<_, WasiHttp>(l, &(&LinkOptions::default()).into(), http)?;
    }
    {
        use wasmtime_wasi_http::p3::bindings::http::{client, types};
        client::add_to_linker::<_, WasiHttp>(l, http)?;
        types::add_to_linker::<_, WasiHttp>(l, http)?;
    }
    Ok(linker)
}

pub(crate) fn http(guest: &mut Guest<Access>) -> WasiHttpCtxView<'_> {
    let (access, wasi) = guest.parts();
    WasiHttpCtxView {
        hooks: &mut access.requests,
        ctx: &mut access.http,
        table: wasi.table,
    }
}

/// Every hop is a request of its own: neither generation of `wasi:http`
/// follows a redirect, and none carries the host's credentials.
struct Requests {
    policy: Policy,
    room: Arc<Semaphore>,
}

type Sending = Box<dyn Future<Output = Result<(), HttpError>> + Send>;

impl WasiHttpHooks for Requests {
    fn send_request(
        &mut self,
        mut request: http::Request<WasiBody>,
        options: Option<RequestOptions>,
        received: Sending,
    ) -> Box<dyn Future<Output = Result<(http::Response<WasiBody>, Sending), HttpError>> + Send>
    {
        let room = self.room.clone().try_acquire_owned();
        let admitted = self.policy.admit(request.uri()).and_then(|to| match room {
            Ok(place) => Ok((to, place)),
            Err(_) => Err(HttpError::ConnectionLimitReached),
        });
        let (to, place) = match admitted {
            Ok(admitted) => admitted,
            Err(refused) => return Box::new(async { Err(refused) }),
        };
        *request.uri_mut() = to;
        let sending = Box::into_pin(default_hooks().send_request(request, options, received));
        Box::new(async move {
            let (response, connection) = sending.await?;
            let connection: Sending = Box::new(async move {
                let _place = place;
                Box::into_pin(connection).await
            });
            Ok((response, connection))
        })
    }
}

struct Names;

impl HasData for Names {
    type Data<'a> = NamesView<'a>;
}

struct NamesView<'a> {
    policy: &'a Policy,
    lookups: &'a mut BTreeMap<u32, String>,
    sockets: WasiSocketsCtxView<'a>,
}

fn names(guest: &mut Guest<Access>) -> NamesView<'_> {
    let (access, wasi) = guest.parts();
    NamesView {
        policy: &access.policy,
        lookups: &mut access.lookups,
        sockets: WasiSocketsCtxView {
            ctx: wasi.ctx.sockets(),
            table: wasi.table,
        },
    }
}

impl v2::network::Host for NamesView<'_> {
    fn convert_error_code(&mut self, error: SocketError) -> Result<v2::network::ErrorCode> {
        self.sockets.convert_error_code(error)
    }

    fn network_error_code(
        &mut self,
        error: Resource<wasmtime::Error>,
    ) -> Result<Option<v2::network::ErrorCode>> {
        self.sockets.network_error_code(error)
    }
}

impl v2::network::HostNetwork for NamesView<'_> {
    fn drop(&mut self, network: Resource<v2::network::Network>) -> Result<()> {
        v2::network::HostNetwork::drop(&mut self.sockets, network)
    }
}

impl v2::ip_name_lookup::Host for NamesView<'_> {
    fn resolve_addresses(
        &mut self,
        network: Resource<v2::network::Network>,
        name: String,
    ) -> Result<Resource<v2::ip_name_lookup::ResolveAddressStream>, SocketError> {
        let domain = domain(&name);
        if domain
            .as_ref()
            .is_some_and(|name| !self.policy.may_look_up(name))
        {
            return Err(v2::network::ErrorCode::AccessDenied.into());
        }
        let stream = self.sockets.resolve_addresses(network, name)?;
        if let Some(domain) = domain {
            self.lookups.insert(stream.rep(), domain);
        }
        Ok(stream)
    }
}

impl v2::ip_name_lookup::HostResolveAddressStream for NamesView<'_> {
    fn resolve_next_address(
        &mut self,
        stream: Resource<v2::ip_name_lookup::ResolveAddressStream>,
    ) -> Result<Option<v2::network::IpAddress>, SocketError> {
        use v2::network::IpAddress::{Ipv4, Ipv6};
        let name = self.lookups.get(&stream.rep());
        let found = self.sockets.resolve_next_address(stream)?;
        if let (Some(name), Some(address)) = (name, &found) {
            let address: IpAddr = match *address {
                Ipv4((a, b, c, d)) => [a, b, c, d].into(),
                Ipv6((a, b, c, d, e, f, g, h)) => [a, b, c, d, e, f, g, h].into(),
            };
            self.policy.found(name, [address]);
        }
        Ok(found)
    }

    fn subscribe(
        &mut self,
        stream: Resource<v2::ip_name_lookup::ResolveAddressStream>,
    ) -> Result<Resource<DynPollable>> {
        self.sockets.subscribe(stream)
    }

    async fn drop(
        &mut self,
        stream: Resource<v2::ip_name_lookup::ResolveAddressStream>,
    ) -> Result<()> {
        self.lookups.remove(&stream.rep());
        v2::ip_name_lookup::HostResolveAddressStream::drop(&mut self.sockets, stream).await
    }
}

impl v3::ip_name_lookup::Host for NamesView<'_> {}

impl v3::ip_name_lookup::HostWithStore<Guest<Access>> for Names {
    async fn resolve_addresses(
        store: &Accessor<Guest<Access>, Self>,
        name: String,
    ) -> Result<Result<Vec<v3::types::IpAddress>, v3::ip_name_lookup::ErrorCode>> {
        use v3::types::IpAddress::{Ipv4, Ipv6};
        let policy = store.with(|mut access| access.get().policy.clone());
        let domain = domain(&name);
        if domain
            .as_ref()
            .is_some_and(|name| !policy.may_look_up(name))
        {
            return Ok(Err(v3::ip_name_lookup::ErrorCode::AccessDenied));
        }
        let sockets = store.with_getter::<WasiSockets>(|guest| guest.sockets());
        let found = WasiSockets::resolve_addresses(&sockets, name).await?;
        if let (Some(name), Ok(found)) = (&domain, &found) {
            policy.found(
                name,
                found.iter().map(|address| match *address {
                    Ipv4((a, b, c, d)) => IpAddr::from([a, b, c, d]),
                    Ipv6((a, b, c, d, e, f, g, h)) => IpAddr::from([a, b, c, d, e, f, g, h]),
                }),
            );
        }
        Ok(found)
    }
}
