//! Wasmtime's projection imports, also used by the P7 Pulley host.
//! The embedding supplies the generated interface modules and boxed service.
use std::task::Poll;

use graphshell_endpoint::values::Cross;
use graphshell_endpoint::wit::Failure;
use graphshell_endpoint::wit::bindings::{Handler, Session};
use wasmtime::component::{Accessor, HasSelf, Resource, ResourceTable};

use super::{Service, SessionRep, projections, ps, scenes, scores};

pub struct Imports {
    pub(super) service: Option<Service>,
    pub(super) table: ResourceTable,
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
