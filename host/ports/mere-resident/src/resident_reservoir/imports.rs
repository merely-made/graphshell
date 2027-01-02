//! Native owners keep their validators, encryption and save routes. The trusted
//! Mere window alone selects a plan and approves its audience. Nothing here
//! asks the broker to hold the source body or construct a candidate graph.
pub use super::choices::Location;
use ostiary::declaration::AppDeclaration;
use pandect::SessionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub source: Location,
    pub destination: Location,
    /// True unless the trusted review established equal or narrower reach.
    pub widening: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub item: Item,
    /// Stable owner evidence for this saved content and dependency selection.
    pub version: String,
    /// Exact destination precondition, distinct from the source version.
    /// Empty only for an unresolved comparison with choices. It cannot be approved.
    pub destination: String,
    pub required: Vec<String>,
    pub optional: Vec<Item>,
    pub selected: Vec<String>,
    /// A graph node URL or UUID, not a title. Only an exact unique match can link.
    pub source_node: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmed {
    pub key: String,
    pub node: Option<String>,
}

/// An owner may put several independent histories in one Mere. The session
/// identifies the history, not its current revision. A new one is named only
/// after the owner has reopened it. A selector chooses where, not what, to copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTarget {
    /// None requests a fresh history. Never match that request to a prior copy.
    pub existing: Option<SessionId>,
    /// Exact selected option, absent when the owner chose the only destination.
    pub selector: Option<String>,
}

pub type Check = std::sync::Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// Called off the async runtime on one worker. Refuse ambiguous material.
/// Re-read both sides, call check immediately before each write (including
/// bodies and retry callbacks) and report only a checked durable read-back.
pub trait Owner: Send + 'static {
    fn catalog(&mut self, pair: Pair) -> Result<Vec<Item>, String>;
    fn plan(&mut self, pair: Pair, key: &str, selected: &[String]) -> Result<Plan, String>;
    fn install(&mut self, pair: Pair, plan: &Plan, check: Check) -> Result<Confirmed, String>;

    /// Return the target alongside the comparison from the same snapshot.
    fn compare(
        &mut self,
        pair: Pair,
        key: &str,
        selected: &[String],
    ) -> Result<(Plan, Option<SessionTarget>), String> {
        self.plan(pair, key, selected).map(|plan| (plan, None))
    }

    /// Only for comparisons with a session target. Confirm the installed
    /// history separately from any optional common-graph endpoint.
    fn install_in(
        &mut self,
        _pair: Pair,
        _plan: &Plan,
        _target: &SessionTarget,
        _check: Check,
    ) -> Result<(Confirmed, SessionId), String> {
        Err("This owner does not support session-specific imports.".into())
    }
}

use super::client::Client;
use super::live::{Op, Out};
use ostiary::app_admission::AppId;
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::Duration;
use uuid::Uuid;

pub(super) mod broker;
const GONE: &str = "Import review ended or the owner is no longer connected.";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) enum Task {
    Catalog,
    Plan(String, Vec<String>),
    Install(Plan),
    InstallIn(Plan, SessionTarget),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) enum Answer {
    Catalog(Vec<Item>),
    Plan(Plan),
    Installed(Confirmed),
    PlanIn(Plan, SessionTarget),
    InstalledIn(Confirmed, SessionId),
}

impl Answer {
    pub(super) fn comparison(self) -> Option<(Plan, Option<SessionTarget>)> {
        match self {
            Self::Plan(p) => Some((p, None)),
            Self::PlanIn(p, target) => Some((p, Some(target))),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Request {
    Poll,
    Check(Uuid),
    Reply(Uuid, Result<Answer, String>),
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply {
    Wait,
    Work(Uuid, Pair, Task),
    Ok,
}

type Worker = Arc<Mutex<Box<dyn Owner>>>;
type Call = mpsc::SyncSender<Result<(), String>>;

/// Keep this handle with the native application, never with a saved document.
#[derive(Clone, Debug)]
pub struct Service {
    _lifetime: Arc<()>,
}

pub fn serve(
    endpoint: String,
    app: &str,
    declaration: AppDeclaration,
    owner: impl Owner,
) -> Result<Service, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let service = Service {
        _lifetime: Arc::new(()),
    };
    let life = Arc::downgrade(&service._lifetime);
    let owner: Worker = Arc::new(Mutex::new(Box::new(owner)));
    let app = AppId::new(app);
    std::thread::Builder::new()
        .name("mere-imports".into())
        .spawn(move || {
            rt.block_on(async {
                while life.upgrade().is_some() {
                    if let Ok(mut client) =
                        Client::connect(&endpoint, app.clone(), declaration.clone()).await
                    {
                        if client.0.open_session().await.is_ok() {
                            let _ = listen(&mut client, &life, &owner).await;
                        }
                        let _ = client.close().await;
                    }
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(service)
}

async fn call(c: &mut Client, r: Request) -> Result<Reply, String> {
    match c.exchange(Op::ImportV1(Box::new(r))).await? {
        Out::ImportV1(out) => Ok(*out),
        _ => Err(GONE.into()),
    }
}

async fn listen(c: &mut Client, life: &Weak<()>, owner: &Worker) -> Result<(), String> {
    while life.upgrade().is_some() {
        let (id, pair, task) = match call(c, Request::Poll).await? {
            Reply::Work(id, pair, task) => (id, pair, task),
            Reply::Wait => {
                tokio::time::sleep(Duration::from_millis(700)).await;
                continue;
            },
            _ => return Err(GONE.into()),
        };
        let (tx, mut checks) = tokio::sync::mpsc::unbounded_channel::<Call>();
        let worker = owner.clone();
        let probe: Check = Arc::new(move || {
            let (cb, reply) = mpsc::sync_channel(1);
            tx.send(cb).map_err(|_| GONE)?;
            reply
                .recv_timeout(Duration::from_secs(10))
                .map_err(|_| GONE)?
        });
        // Keep the probe channel alive until the blocking adapter has exited.
        let p = probe.clone();
        let mut work = tokio::task::spawn_blocking(move || {
            let mut adapter = worker.lock().map_err(|_| GONE)?;
            execute(&mut **adapter, pair, task, p)
        });
        let result = loop {
            tokio::select! {
                reply = &mut work => break reply.map_err(|_|GONE)?,
                Some(cb) = checks.recv() => {
                    let valid = life.upgrade().is_some()
                        && matches!(call(c,Request::Check(id)).await,Ok(Reply::Ok));
                    let _ = cb.send(if valid {Ok(())} else { Err(GONE.into()) });
                    if !valid { return Err(GONE.into()) }
                }
            }
        };
        if !matches!(call(c, Request::Reply(id, result)).await?, Reply::Ok) {
            return Err(GONE.into());
        }
    }
    Ok(())
}

pub(super) fn execute(
    owner: &mut dyn Owner,
    pair: Pair,
    task: Task,
    check: Check,
) -> Result<Answer, String> {
    if pair.source.persona != pair.destination.persona || pair.source == pair.destination {
        return Err("Choose two distinct Meres of this persona.".into());
    }
    check()?;
    match task {
        Task::Catalog => owner.catalog(pair).map(Answer::Catalog),
        Task::Plan(key, selected) => match owner.compare(pair, &key, &selected)? {
            (plan, None) => Ok(Answer::Plan(plan)),
            (plan, Some(target)) => Ok(Answer::PlanIn(plan, target)),
        },
        Task::Install(plan) => apply(owner, pair, plan, None, check),
        Task::InstallIn(plan, target) => apply(owner, pair, plan, Some(target), check),
    }
}

fn apply(
    owner: &mut dyn Owner,
    pair: Pair,
    plan: Plan,
    target: Option<SessionTarget>,
    check: Check,
) -> Result<Answer, String> {
    if plan.destination.is_empty() {
        return Err("Choose a destination before approving the copy.".into());
    }
    let (current, scope) = owner.compare(pair, &plan.item.key, &plan.selected)?;
    if current != plan || scope != target {
        return Err("The owner’s comparison changed. Review again.".into());
    }
    check()?;
    match target {
        None => owner.install(pair, &plan, check).map(Answer::Installed),
        Some(target) => {
            let (confirmed, session) = owner.install_in(pair, &plan, &target, check)?;
            Ok(Answer::InstalledIn(confirmed, session))
        },
    }
}
