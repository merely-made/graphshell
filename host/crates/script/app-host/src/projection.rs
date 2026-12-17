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
//! [`WitServer`], to a component that imports one.

use std::time::Duration;

use graphshell_endpoint::ProjectionNoticeSource;
use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::{self, Fault, SessionCalls, SessionGate, WitServer};
use guest_sandbox::{Budget, Floor, Guest, GuestStore};
use wasmtime::Engine;
use wasmtime::component::{HasSelf, Linker, Resource, ResourceAny, ResourceTable};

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

use relay::exports::mere::script::projection_session as out;
/// The generated import, for a world of the caller's own to name in bindgen's `with`.
pub use relay::mere::script::projection_session as session;
use session as ps;

/// A native session a guest can be served: the generated handler, and a notice check that
/// returns at once, because a host call that blocks the thread cannot be cut off.
pub trait ProjectionService: Handler + Send {
    /// The session's next notice, if one is ready.
    ///
    /// # Errors
    ///
    /// The session lapsed or its provider failed.
    fn poll_notice(&mut self, session: &Session) -> Result<Option<wit::Notice>, wit::Failure>;
}

impl<E, G> ProjectionService for WitServer<E, G>
where
    Self: Handler + Send,
    E: ProjectionNoticeSource,
    <E as ProjectionNoticeSource>::Error: std::fmt::Display,
    G: SessionGate,
{
    fn poll_notice(&mut self, session: &Session) -> Result<Option<wit::Notice>, wit::Failure> {
        WitServer::poll_notice(self, session)
    }
}

/// How a projection guest is run.
#[derive(Clone, Copy, Debug)]
pub struct Terms {
    /// What each call may spend.
    pub budget: Budget,
    /// How long a call to the guest's `wait-notice` may wait. It replaces the budget's
    /// deadline for that call alone; the fuel still holds. A guest still waiting at the
    /// limit is spent, and its carrier reports a disconnect.
    pub notice_wait: Duration,
    /// How often a wait on an imported session checks for a notice.
    pub notice_poll: Duration,
}

impl Default for Terms {
    fn default() -> Self {
        Self {
            budget: Budget::interactive(),
            notice_wait: Duration::from_secs(60 * 60),
            notice_poll: Duration::from_millis(5),
        }
    }
}

/// The session served to one guest, and the handles it holds.
pub struct Imports {
    service: Option<Box<dyn ProjectionService>>,
    table: ResourceTable,
    notice_poll: Duration,
}

impl Imports {
    #[must_use]
    pub fn new(service: Box<dyn ProjectionService>, notice_poll: Duration) -> Self {
        Self {
            service: Some(service),
            table: ResourceTable::new(),
            notice_poll,
        }
    }

    fn on<T>(
        &mut self,
        session: &Resource<SessionRep>,
        call: impl FnOnce(&mut dyn ProjectionService, &Session) -> Result<T, wit::Failure>,
    ) -> Result<T, ps::Failure> {
        let gone = || ps::Failure::Refused("no such session".into());
        let session = &self.table.get(session).map_err(|_| gone())?.0;
        let service = self.service.as_deref_mut().ok_or_else(gone)?;
        call(service, session).map_err(to_guest)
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

fn to_guest(f: wit::Failure) -> ps::Failure {
    match f {
        wit::Failure::Revoked => ps::Failure::Revoked,
        wit::Failure::Expired => ps::Failure::Expired,
        wit::Failure::TooLarge(n) => ps::Failure::TooLarge(n),
        wit::Failure::Refused(s) => ps::Failure::Refused(s),
        wit::Failure::Malformed(s) => ps::Failure::Malformed(s),
        wit::Failure::Disconnected(s) => ps::Failure::Disconnected(s),
    }
}

fn from_guest(f: out::Failure) -> wit::Failure {
    match f {
        out::Failure::Revoked => wit::Failure::Revoked,
        out::Failure::Expired => wit::Failure::Expired,
        out::Failure::TooLarge(n) => wit::Failure::TooLarge(n),
        out::Failure::Refused(s) => wit::Failure::Refused(s),
        out::Failure::Malformed(s) => wit::Failure::Malformed(s),
        out::Failure::Disconnected(s) => wit::Failure::Disconnected(s),
    }
}

fn notice(n: wit::Notice) -> ps::Notice {
    ps::Notice {
        epoch: n.epoch,
        revision: n.revision,
    }
}

type Bytes = Result<Vec<u8>, ps::Failure>;
type Served = Resource<SessionRep>;

impl ps::Host for Imports {
    async fn discover(&mut self) -> Bytes {
        match &mut self.service {
            Some(service) => service.discover().map_err(to_guest),
            None => Err(ps::Failure::Refused("no session is served here".into())),
        }
    }

    async fn open(&mut self, request: Vec<u8>) -> Result<(Served, Vec<u8>), ps::Failure> {
        let Some(service) = &mut self.service else {
            return Err(ps::Failure::Refused("no session is served here".into()));
        };
        let (session, opened) = service.open(request).map_err(to_guest)?;
        match self.table.push(SessionRep(session.clone())) {
            Ok(held) => Ok((held, opened)),
            Err(full) => {
                service.drop_session(session);
                Err(ps::Failure::Refused(full.to_string()))
            },
        }
    }
}

impl ps::HostSession for Imports {
    async fn snapshot(&mut self, s: Served, ask: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_snapshot(s, ask))
    }
    async fn fetch(&mut self, s: Served, address: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_fetch(s, address))
    }
    async fn chunk(&mut self, s: Served, address: Vec<u8>, offset: u64, length: u32) -> Bytes {
        self.on(&s, |service, s| {
            service.session_chunk(s, address, offset, length)
        })
    }
    async fn resume(&mut self, s: Served, request: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_resume(s, request))
    }
    async fn intent(&mut self, s: Served, call: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_intent(s, call))
    }
    async fn query(&mut self, s: Served, request: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_query(s, request))
    }
    async fn retained_pages(&mut self, s: Served, request: Vec<u8>) -> Bytes {
        self.on(&s, |service, s| service.session_retained_pages(s, request))
    }
    async fn suspend(&mut self, s: Served) -> Result<(), ps::Failure> {
        self.on(&s, |service, s| service.session_suspend(s))
    }
    async fn take_notice(&mut self, s: Served) -> Option<ps::Notice> {
        self.on(&s, |service, s| Ok(service.session_take_notice(s)))
            .ok()?
            .map(notice)
    }
    async fn wait_notice(&mut self, s: Served) -> Result<ps::Notice, ps::Failure> {
        loop {
            // Rechecked each round, so a revocation ends the wait.
            if let Some(n) = self.on(&s, |service, s| service.poll_notice(s))? {
                return Ok(notice(n));
            }
            guest_sandbox::pause(self.notice_poll).await;
        }
    }
    async fn drop(&mut self, s: Served) -> wasmtime::Result<()> {
        let held = self.table.delete(s)?;
        if let Some(service) = &mut self.service {
            service.drop_session(held.0);
        }
        Ok(())
    }
}

/// A live component that serves projection sessions.
pub struct ProjectionGuest {
    store: GuestStore<Imports>,
    bindings: relay::ProjectionRelay,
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
        mounts: Option<Box<dyn ProjectionService>>,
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
            notice_poll: terms.notice_poll,
        };
        let mut store =
            GuestStore::new(engine, Floor::Interactive, terms.budget, Vec::new(), imports)?;
        let bindings = store.run(|store| {
            relay::ProjectionRelay::instantiate_async(store, &component, &linker)
        })?;
        Ok(Self {
            store,
            bindings,
            terms,
        })
    }
}

/// A trap is the component gone: the session cannot go on.
fn trapped(error: wasmtime::Error) -> Fault {
    Fault::Disconnected(format!("the projection guest stopped: {error}"))
}

fn called<T>(answer: wasmtime::Result<Result<T, out::Failure>>) -> Result<T, Fault> {
    answer.map_err(trapped)?.map_err(|f| from_guest(f).into())
}

impl SessionCalls for ProjectionGuest {
    type Session = ResourceAny;

    fn discover(&mut self) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session();
        called(self.store.run(|store| calls.call_discover(store)))
    }
    fn open(&mut self, request: Vec<u8>) -> Result<(ResourceAny, Vec<u8>), Fault> {
        let calls = self.bindings.mere_script_projection_session();
        called(self.store.run(|store| calls.call_open(store, &request)))
    }
    fn snapshot(&mut self, s: &ResourceAny, ask: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_snapshot(store, *s, &ask)))
    }
    fn fetch(&mut self, s: &ResourceAny, address: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_fetch(store, *s, &address)))
    }
    fn chunk(
        &mut self,
        s: &ResourceAny,
        address: Vec<u8>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(
            self.store
                .run(|store| calls.call_chunk(store, *s, &address, offset, length)),
        )
    }
    fn resume(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_resume(store, *s, &request)))
    }
    fn intent(&mut self, s: &ResourceAny, call: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_intent(store, *s, &call)))
    }
    fn query(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_query(store, *s, &request)))
    }
    fn retained_pages(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(
            self.store
                .run(|store| calls.call_retained_pages(store, *s, &request)),
        )
    }
    fn suspend(&mut self, s: &ResourceAny) -> Result<(), Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        called(self.store.run(|store| calls.call_suspend(store, *s)))
    }
    fn take_notice(&mut self, s: &ResourceAny) -> Result<Option<wit::Notice>, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        let taken = self.store.run(|store| calls.call_take_notice(store, *s));
        Ok(taken.map_err(trapped)?.map(|n| wit::Notice {
            epoch: n.epoch,
            revision: n.revision,
        }))
    }
    fn wait_notice(&mut self, s: &ResourceAny) -> Result<wit::Notice, Fault> {
        let calls = self.bindings.mere_script_projection_session().session();
        let wait = self.terms.notice_wait;
        called(
            self.store
                .run_within(wait, |store| calls.call_wait_notice(store, *s)),
        )
        .map(|n| wit::Notice {
            epoch: n.epoch,
            revision: n.revision,
        })
    }
    fn close(&mut self, s: ResourceAny) -> Result<(), Fault> {
        self.store
            .run(|store| s.resource_drop_async(store))
            .map_err(trapped)
    }
}
