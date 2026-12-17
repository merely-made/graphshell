// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Projection sessions to and from component guests (capability door C0, hosting contract
//! R7).
//!
//! [`ProjectionGuest`] hosts a component that exports `projection-session`: a
//! `projection-provider`, or a `projection-relay` given the session it re-offers. It is a
//! [`SessionCalls`], so `WitCarrier::new(guest)` is a carrier like any other and a consumer
//! cannot tell a guest from a native provider.
//!
//! [`Imports`] and [`link`] are the other side: they serve a native session, usually a
//! [`WitServer`], to a component that imports one. A [`relay`](graphshell_endpoint::relay)
//! served there gives the component several guests to mount, native or component, each on
//! its own carrier.

use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use graphshell_endpoint::values::{Cross, projections as w};
use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::{self, Failure, SessionCalls};
use guest_sandbox::{Budget, Floor, Guest, GuestStore};
use tokio::sync::oneshot;
use wasmtime::Engine;
use wasmtime::component::{Accessor, HasSelf, Linker, Resource, ResourceAny, ResourceTable};

/// The host's record of a session a guest opened through its import.
pub struct SessionRep(Session);

mod relay {
    wasmtime::component::bindgen!({
        path: "../wit",
        world: "projection-relay",
        exports: { default: async },
        imports: { default: async },
        with: { "mere:script/projection-session.session": super::SessionRep },
    });
}

/// The generated imports, for a world of the caller's own to name in bindgen's `with`: the
/// session, and the interfaces its values come from.
pub use relay::mere::script::{projection_session as session, projections, scenes, scores};
use session as ps;

graphshell_endpoint::cross_session_values!(relay::mere::script);

/// How a projection guest is run.
#[derive(Clone, Copy, Debug)]
pub struct Terms {
    /// What each call may spend.
    pub budget: Budget,
    /// How long a call to the guest's `wait-notice` may wait. It replaces the budget's
    /// deadline for that call alone; the fuel still holds. A guest still waiting at the
    /// limit is spent, and its carrier reports a disconnect. It does not bound
    /// [`SessionCalls::poll_wait`], whose caller can stop polling.
    pub notice_wait: Duration,
}

impl Default for Terms {
    fn default() -> Self {
        Self {
            budget: Budget::interactive(),
            notice_wait: Duration::from_secs(60 * 60),
        }
    }
}

/// The session a guest is served: the generated handler, usually a
/// [`WitServer`](wit::WitServer).
pub type Service = Box<dyn Handler + Send>;

/// The session served to one guest, and the handles it holds.
pub struct Imports {
    service: Option<Service>,
    table: ResourceTable,
}

impl Imports {
    #[must_use]
    pub fn new(service: Service) -> Self {
        Self {
            service: Some(service),
            table: ResourceTable::new(),
        }
    }

    fn on<T>(
        &mut self,
        session: &Resource<SessionRep>,
        call: impl FnOnce(&mut dyn Handler, &Session) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let gone = || Failure::Refused("no such session".into());
        let session = &self.table.get(session).map_err(|_| gone())?.0;
        call(&mut **self.service.as_mut().ok_or_else(gone)?, session)
    }

    fn service(&mut self) -> Result<&mut Service, Failure> {
        self.service
            .as_mut()
            .ok_or_else(|| Failure::Refused("no session is served here".into()))
    }
}

/// Serve `projection-session` to a guest whose host data holds an [`Imports`].
///
/// # Errors
///
/// It is already linked.
pub fn link<T: AsMut<Imports> + Send + 'static>(
    linker: &mut Linker<Guest<T>>,
) -> wasmtime::Result<()> {
    ps::add_to_linker::<_, HasSelf<Imports>>(linker, |g| g.data.as_mut())
}

impl AsMut<Imports> for Imports {
    fn as_mut(&mut self) -> &mut Self {
        self
    }
}

type Served = Resource<SessionRep>;

impl projections::Host for Imports {}
impl scenes::Host for Imports {}
impl scores::Host for Imports {}

impl ps::Host for Imports {
    async fn mounts(&mut self) -> Result<Vec<String>, ps::Failure> {
        self.service().and_then(|s| s.mounts()).cross()
    }

    async fn discover(
        &mut self,
        mount: Option<String>,
    ) -> Result<ps::EndpointDescriptor, ps::Failure> {
        self.service().and_then(|s| s.discover(mount)).cross()
    }

    async fn open(
        &mut self,
        mount: Option<String>,
        request: ps::SessionOpen,
    ) -> Result<(Served, ps::SessionOpened), ps::Failure> {
        let opened = self.service().and_then(|s| s.open(mount, request.cross()));
        let (session, opened) = opened.map_err(Cross::cross)?;
        match self.table.push(SessionRep(session.clone())) {
            Ok(held) => Ok((held, opened.cross())),
            Err(full) => {
                if let Ok(service) = self.service() {
                    service.drop_session(session);
                }
                Err(ps::Failure::Refused(full.to_string()))
            },
        }
    }
}

impl<T: Send + 'static> ps::HostSessionWithStore<T> for HasSelf<Imports> {
    /// The store is free between polls, so the guest's other calls go on.
    async fn wait_notice(
        accessor: &Accessor<T, Self>,
        s: Served,
    ) -> Result<ps::Notice, ps::Failure> {
        let next = std::future::poll_fn(|cx| {
            accessor.with(|mut imports| {
                let polled = imports
                    .get()
                    .on(&s, |h, s| Ok(h.session_wait_notice(cx, s)));
                polled.unwrap_or_else(|failure| Poll::Ready(Err(failure)))
            })
        });
        next.await.cross()
    }
}

impl ps::HostSession for Imports {
    async fn snapshot(
        &mut self,
        s: Served,
        ask: ps::ProjectionAsk,
    ) -> Result<ps::Envelope, ps::Failure> {
        self.on(&s, |h, s| h.session_snapshot(s, ask.cross()))
            .cross()
    }
    async fn fetch(
        &mut self,
        s: Served,
        address: ps::ContentHash,
    ) -> Result<ps::ResourceBytes, ps::Failure> {
        self.on(&s, |h, s| h.session_fetch(s, address.cross()))
            .cross()
    }
    async fn chunk(
        &mut self,
        s: Served,
        address: ps::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<ps::ResourceChunk, ps::Failure> {
        self.on(&s, |h, s| {
            h.session_chunk(s, address.cross(), offset, length)
        })
        .cross()
    }
    async fn resume(
        &mut self,
        s: Served,
        ask: ps::ResumeAsk,
    ) -> Result<ps::ResumeReply, ps::Failure> {
        self.on(&s, |h, s| h.session_resume(s, ask.cross())).cross()
    }
    async fn intent(
        &mut self,
        s: Served,
        call: ps::IntentCall,
    ) -> Result<ps::IntentResult, ps::Failure> {
        self.on(&s, |h, s| h.session_intent(s, call.cross()))
            .cross()
    }
    async fn query(&mut self, s: Served, ask: ps::QueryAsk) -> Result<ps::QueryPage, ps::Failure> {
        self.on(&s, |h, s| h.session_query(s, ask.cross())).cross()
    }
    async fn retained_pages(
        &mut self,
        s: Served,
        limits: ps::RetainedLimits,
    ) -> Result<ps::RetainedPages, ps::Failure> {
        self.on(&s, |h, s| h.session_retained_pages(s, limits.cross()))
            .cross()
    }
    async fn suspend(&mut self, s: Served) -> Result<(), ps::Failure> {
        self.on(&s, |h, s| h.session_suspend(s)).cross()
    }
    async fn take_notice(&mut self, s: Served) -> Result<Option<ps::Notice>, ps::Failure> {
        self.on(&s, |h, s| h.session_take_notice(s)).cross()
    }
    async fn drop(&mut self, s: Served) -> wasmtime::Result<()> {
        let held = self.table.delete(s)?;
        if let Some(service) = &mut self.service {
            service.drop_session(held.0);
        }
        Ok(())
    }
}

/// A `wait-notice` under way in the guest, and where its answer goes.
struct Waiting {
    session: ResourceAny,
    answer: oneshot::Receiver<wasmtime::Result<Result<ps::Notice, ps::Failure>>>,
}

/// A live component that serves projection sessions.
pub struct ProjectionGuest {
    store: GuestStore<Imports>,
    bindings: Arc<relay::ProjectionRelay>,
    waiting: Vec<Waiting>,
    terms: Terms,
}

impl ProjectionGuest {
    /// Instantiate a provider from the exact bytes supplied. `mounts` is the session a
    /// relay re-offers; without it a component that imports one does not instantiate.
    /// `engine` comes from [`crate::guarded_engine`]; keep a [`crate::Watchdog`] on it.
    ///
    /// # Errors
    ///
    /// The bytes are not a component of either world, or it failed to start.
    pub fn attach(
        engine: &Engine,
        bytes: &[u8],
        mounts: Option<Service>,
        terms: Terms,
    ) -> wasmtime::Result<Self> {
        let component = guest_sandbox::compile(engine, bytes)?;
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Interactive)?;
        if mounts.is_some() {
            link(&mut linker)?;
        }
        let imports = Imports {
            service: mounts,
            table: ResourceTable::new(),
        };
        let mut store = GuestStore::new(
            engine,
            Floor::Interactive,
            terms.budget,
            Vec::new(),
            imports,
        )?;
        let bindings = store
            .run(|store| relay::ProjectionRelay::instantiate_async(store, &component, &linker))?;
        Ok(Self {
            store,
            bindings: Arc::new(bindings),
            waiting: Vec::new(),
            terms,
        })
    }

    /// The wait under way on `session`, started if there is none.
    fn waiting(&mut self, session: ResourceAny) -> wasmtime::Result<Waiting> {
        if let Some(at) = self.waiting.iter().position(|w| w.session == session) {
            return Ok(self.waiting.swap_remove(at));
        }
        let bindings = self.bindings.clone();
        let (give, answer) = oneshot::channel();
        self.store.armed().spawn(async move |accessor| {
            let calls = bindings.mere_script_projection_session().session();
            let _ = give.send(calls.call_wait_notice(accessor, session).await);
            Ok(())
        })?;
        Ok(Waiting { session, answer })
    }
}

fn gave_up(_: oneshot::error::RecvError) -> wasmtime::Error {
    wasmtime::format_err!("the wait was dropped")
}

/// A trap is the component gone: the session cannot go on.
fn trapped(error: wasmtime::Error) -> Failure {
    Failure::Disconnected(format!(
        "the projection guest stopped: {}",
        error.root_cause()
    ))
}

fn called<T: Cross<O>, O>(
    answer: wasmtime::Result<Result<T, projections::Failure>>,
) -> Result<O, Failure> {
    answer.map_err(trapped)?.cross()
}

impl SessionCalls for ProjectionGuest {
    type Session = ResourceAny;

    fn mounts(&mut self) -> Result<Vec<String>, Failure> {
        let calls = self.bindings.mere_script_projection_session();
        called(self.store.run(|store| calls.call_mounts(store)))
    }
    fn discover(&mut self, mount: Option<&str>) -> Result<w::EndpointDescriptor, Failure> {
        let calls = self.bindings.mere_script_projection_session();
        called(self.store.run(|store| calls.call_discover(store, mount)))
    }
    fn open(
        &mut self,
        mount: Option<&str>,
        request: w::SessionOpen,
    ) -> Result<(ResourceAny, w::SessionOpened), Failure> {
        let calls = self.bindings.mere_script_projection_session();
        let request = request.cross();
        let answer = self
            .store
            .run(|store| calls.call_open(store, mount, &request));
        match answer.map_err(trapped)? {
            Ok((session, opened)) => Ok((session, opened.cross())),
            Err(failure) => Err(failure.cross()),
        }
    }
    fn snapshot(&mut self, s: &ResourceAny, ask: w::ProjectionAsk) -> Result<w::Envelope, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let ask = ask.cross();
        called(self.store.run(|store| calls.call_snapshot(store, *s, &ask)))
    }
    fn fetch(
        &mut self,
        s: &ResourceAny,
        address: w::ContentHash,
    ) -> Result<w::ResourceBytes, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let address = address.cross();
        called(self.store.run(|store| calls.call_fetch(store, *s, address)))
    }
    fn chunk(
        &mut self,
        s: &ResourceAny,
        address: w::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<w::ResourceChunk, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let address = address.cross();
        called(
            self.store
                .run(|store| calls.call_chunk(store, *s, address, offset, length)),
        )
    }
    fn resume(&mut self, s: &ResourceAny, ask: w::ResumeAsk) -> Result<w::ResumeReply, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let ask = ask.cross();
        called(self.store.run(|store| calls.call_resume(store, *s, &ask)))
    }
    fn intent(&mut self, s: &ResourceAny, call: w::IntentCall) -> Result<w::IntentResult, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let call = call.cross();
        called(self.store.run(|store| calls.call_intent(store, *s, &call)))
    }
    fn query(&mut self, s: &ResourceAny, ask: w::QueryAsk) -> Result<w::QueryPage, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let ask = ask.cross();
        called(self.store.run(|store| calls.call_query(store, *s, &ask)))
    }
    fn retained_pages(
        &mut self,
        s: &ResourceAny,
        limits: w::RetainedLimits,
    ) -> Result<w::RetainedPages, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        let limits = limits.cross();
        called(
            self.store
                .run(|store| calls.call_retained_pages(store, *s, limits)),
        )
    }
    fn suspend(&mut self, s: &ResourceAny) -> Result<(), Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_suspend(store, *s)))
    }
    fn take_notice(&mut self, s: &ResourceAny) -> Result<Option<wit::Notice>, Failure> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_take_notice(store, *s)))
    }
    fn wait_notice(&mut self, s: &ResourceAny) -> Result<wit::Notice, Failure> {
        let mut waiting = self.waiting(*s).map_err(trapped)?;
        let answer = &mut waiting.answer;
        let wait = self.terms.notice_wait;
        called(self.store.run_within(wait, |store| async move {
            store
                .run_concurrent(async |_| answer.await)
                .await?
                .map_err(gave_up)?
        }))
    }
    fn poll_wait(
        &mut self,
        s: &ResourceAny,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<wit::Notice, Failure>>> {
        let mut waiting = match self.waiting(*s) {
            Ok(waiting) => waiting,
            Err(error) => return Poll::Ready(Some(Err(trapped(error)))),
        };
        let answer = &mut waiting.answer;
        match self.store.poll(cx, async |_| answer.await) {
            Poll::Pending => {
                self.waiting.push(waiting);
                Poll::Pending
            },
            Poll::Ready(answer) => {
                let answer = answer.and_then(|answer| answer.map_err(gave_up)?);
                Poll::Ready(Some(called(answer)))
            },
        }
    }
    fn close(&mut self, s: ResourceAny) -> Result<(), Failure> {
        if let Some(at) = self.waiting.iter().position(|w| w.session == s) {
            // The guest lends the session to its wait, so the wait must return first.
            let mut answer = self.waiting.swap_remove(at).answer;
            let _ = self.suspend(&s);
            let ended = self.store.run(|store| async move {
                store
                    .run_concurrent(async |_| (&mut answer).await.map(drop))
                    .await
            });
            ended
                .map_err(trapped)?
                .map_err(|gone| trapped(gave_up(gone)))?;
        }
        self.store
            .run(|store| s.resource_drop_async(store))
            .map_err(trapped)
    }
}
