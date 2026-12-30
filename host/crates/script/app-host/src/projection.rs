use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use graphshell_endpoint::values::{Cross, projections as w};
use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::{self, Failure, SessionCalls};
use guest_sandbox::{Budget, Floor, Guest, GuestStore};
use tokio::sync::oneshot;
use wasmtime::Engine;
use wasmtime::component::{HasSelf, Linker, ResourceAny, ResourceTable};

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

pub use relay::mere::script::{projection_session as session, projections, scenes, scores};
use session as ps;

graphshell_endpoint::cross_session_values!(relay::mere::script);

#[derive(Clone, Copy, Debug)]
pub struct Terms {
    pub budget: Budget,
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

pub type Service = Box<dyn Handler + Send>;

mod imports;
pub use imports::Imports;

pub fn link<T: AsMut<Imports> + Send + 'static>(
    linker: &mut Linker<Guest<T>>,
) -> wasmtime::Result<()> {
    ps::add_to_linker::<_, HasSelf<Imports>>(linker, |g| g.data.as_mut())
}

struct Waiting {
    session: ResourceAny,
    answer: oneshot::Receiver<wasmtime::Result<Result<ps::Notice, ps::Failure>>>,
}

pub struct ProjectionGuest {
    store: GuestStore<Imports>,
    bindings: Arc<relay::ProjectionRelay>,
    waiting: Vec<Waiting>,
    terms: Terms,
}

impl ProjectionGuest {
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
