//! Upstream settings callers and service, only for native RPC qualification.
use crate::{Cross, Remote, SettingsCalls, SettingsServer, bindings as b};
use graphshell_endpoint::channel::{Serve, Transport, block_on, caller, request};
use std::{
    io,
    sync::{Arc, Mutex},
};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/settings_rpc.rs"));
}
use generated::exports::mere::script::settings as s;
use generated::mere::script::settings as api;
cross_settings!(api);
cross_settings!(s);

pub const MAX_FRAME: usize = 1 << 20;

struct Service<T>(Mutex<T>);
impl<T: b::Handler + Send + 'static> s::Handler for Arc<Service<T>> {
    async fn snapshot(&self, r: String) -> io::Result<Result<s::SettingsSnapshot, s::Failure>> {
        Ok(self.0.lock().unwrap().snapshot(r).cross())
    }
    async fn write(&self, r: s::WriteRequest) -> io::Result<s::WriteOutcome> {
        Ok(self.0.lock().unwrap().write(r.cross()).cross())
    }
}

/// Serve the private settings binding.
/// # Errors
/// Returns the first protocol or channel failure.
pub fn serve<P, G>(
    server: SettingsServer<P, G>,
    channel: impl Serve,
) -> io::Result<SettingsServer<P, G>>
where
    SettingsServer<P, G>: b::Handler + Send + 'static,
{
    let svc = Arc::new(Service(Mutex::new(server)));
    channel.serve(async |frame| {
        let mut reply = Vec::new();
        let (header, stream) = request(frame, &mut reply)?;
        let call = generated::handle(&svc, &header.instance, &header.name, stream)
            .map_err(|_| io::Error::other("unknown settings call"))?;
        call.await.map_err(io::Error::other)?;
        Ok(reply)
    })?;
    Arc::into_inner(svc)
        .ok_or_else(|| io::Error::other("unfinished settings call"))?
        .0
        .into_inner()
        .map_err(|_| io::Error::other("provider panicked"))
}

pub struct Client<T>(pub T);

impl<T: Transport> SettingsCalls for Client<T> {
    fn snapshot(&mut self, r: String) -> Result<Result<b::SettingsSnapshot, b::Failure>, String> {
        block_on(api::snapshot(caller(&mut self.0), &r))
            .map(Cross::cross)
            .map_err(|e| e.to_string())
    }
    fn write(&mut self, r: b::WriteRequest) -> Result<b::WriteOutcome, String> {
        block_on(api::write(caller(&mut self.0), &r.cross()))
            .map(Cross::cross)
            .map_err(|e| e.to_string())
    }
}

impl<T: Transport> Remote<Client<T>> {
    pub fn new(transport: T) -> Self {
        Self::over(Client(transport))
    }
}
