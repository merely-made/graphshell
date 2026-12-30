//! Route complete unary requests to the production-shaped qualification
//! adapters. A queue belongs to one binding, never one invocation.
use chirograph::{ProjectionSession, SessionOpen, SessionOpened};
use graphshell_endpoint::channel::Serve;
use graphshell_endpoint::wit::{
    Failure, SessionGate, WitServer,
    testkit::{CountdownGate, FixtureEndpoint},
};
use settings_wit::{
    SettingsServer,
    testkit::{FixtureGate, FixtureOwner},
};
use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, Mutex},
    task::Waker,
};
use tokio::runtime::Handle;
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::{JoinHandle, spawn_blocking};
use wit_bindgen_wrpc::futures::{StreamExt, stream::FuturesUnordered};

pub const IN_FLIGHT: usize = 8;
type Answer = oneshot::Sender<io::Result<Vec<u8>>>;
type Call = (Vec<u8>, Answer);
type Queue = mpsc::Sender<Call>;
struct Binding(mpsc::Receiver<Call>, Arc<Lapse>);
impl Serve for Binding {
    fn serve(mut self, reply: impl AsyncFn(&[u8]) -> io::Result<Vec<u8>>) -> io::Result<()> {
        Handle::current().block_on(async {
            let mut pending = FuturesUnordered::new();
            let reply = &reply;
            let cancelled = &self.1.cancelled;
            loop {
                tokio::select! {
                    call = self.0.recv(), if pending.len() < IN_FLIGHT => {
                        let Some((bytes, mut answer)) = call else { return Ok(()) };
                        pending.push(async move {
                            tokio::select! {
                                _ = answer.closed() => cancelled.notify_one(),
                                result = reply(&bytes) => { let _ = answer.send(result); }
                            }
                        });
                    }
                    _ = pending.next(), if !pending.is_empty() => (),
                }
            }
        })
    }
}

pub struct Routes {
    pub large: Option<Arc<crate::large::Probe>>,
    projection: Queue,
    settings: Queue,
}
impl Routes {
    pub async fn dispatch(&self, instance: &str, request: Vec<u8>) -> io::Result<Vec<u8>> {
        let queue = match instance {
            "mere:script/projection-session@0.1.0-lifecycle" => &self.projection,
            // RC.3 uses the semver compatibility track of a released WIT
            // interface; the private prerelease above keeps the full version.
            "mere:script/settings@0.1" => &self.settings,
            _ => return Err(io::Error::other(format!("unbound interface {instance}"))),
        };
        let (answer, result) = oneshot::channel();
        queue
            .send((request, answer))
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        result.await.map_err(|_| io::ErrorKind::BrokenPipe)?
    }
}

#[derive(Default)]
pub struct Lapse {
    pub parked: Notify,
    pub cancelled: Notify,
    pub closed: Notify,
    state: Mutex<(bool, BTreeMap<ProjectionSession, Waker>)>,
}
impl Lapse {
    pub fn revoke(&self) {
        let wake = {
            let mut state = self.state.lock().unwrap();
            state.0 = true;
            std::mem::take(&mut state.1)
        };
        for waker in wake.into_values() {
            waker.wake()
        }
    }
    pub fn check(&self) -> Result<(), Failure> {
        if self.state.lock().unwrap().0 {
            Err(Failure::Revoked)
        } else {
            Ok(())
        }
    }
}

pub struct Gate {
    pub inner: CountdownGate,
    pub lapse: Arc<Lapse>,
}
impl SessionGate for Gate {
    fn open(
        &mut self,
        request: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), Failure> {
        self.lapse.check()?;
        self.inner.open(request)
    }
    fn recheck(&mut self, id: &ProjectionSession) -> Result<(), Failure> {
        self.lapse.check()?;
        self.inner.recheck(id)
    }
    fn wake_on_lapse(&mut self, id: &ProjectionSession, waker: &Waker) -> bool {
        let mut state = self.lapse.state.lock().unwrap();
        if state.0 {
            waker.wake_by_ref();
        } else if state.1.insert(id.clone(), waker.clone()).is_none() {
            self.lapse.parked.notify_one();
        }
        true
    }
    fn closed(&mut self, id: &ProjectionSession) {
        self.lapse.state.lock().unwrap().1.remove(id);
        self.inner.closed(id);
        self.lapse.closed.notify_one();
    }
}

pub type Projection = WitServer<FixtureEndpoint, Gate>;
pub type Settings = SettingsServer<FixtureOwner, FixtureGate>;
pub struct Providers {
    projection: JoinHandle<Projection>,
    settings: JoinHandle<Settings>,
}
impl Providers {
    pub fn start(endpoint: FixtureEndpoint, allowance: usize) -> (Self, Routes, Arc<Lapse>) {
        let (projection, calls) = mpsc::channel(IN_FLIGHT);
        let (settings, reads) = mpsc::channel(IN_FLIGHT);
        let lapse = Arc::<Lapse>::default();
        let gate = Gate {
            inner: CountdownGate::new(allowance),
            lapse: lapse.clone(),
        };
        let events = lapse.clone();
        let writes = lapse.clone();
        let tasks = Self {
            projection: spawn_blocking(move || {
                graphshell_endpoint::wit::serve(
                    WitServer::new(endpoint, gate),
                    Binding(calls, events),
                )
                .unwrap()
            }),
            settings: spawn_blocking(move || {
                let owner = SettingsServer::new(FixtureOwner::default(), FixtureGate::default());
                settings_wit::serve(owner, Binding(reads, writes)).unwrap()
            }),
        };
        (
            tasks,
            Routes {
                projection,
                settings,
                large: None,
            },
            lapse,
        )
    }
    pub async fn join(self) -> (Projection, Settings) {
        let projection = self.projection.await.unwrap();
        assert_eq!(projection.open_sessions(), 0);
        (projection, self.settings.await.unwrap())
    }
}
