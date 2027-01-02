//! One-use draft offers. All addresses, access and pending messages are
//! connection-local to the resident; nothing enters a domain or sync log.
use super::client::Client;
use chirograph::{CarrierRequestBody, CarrierResponseBody, IntentInvocation, IntentResult};
use ostiary::{app_admission::AppId, declaration::AppDeclaration};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use uuid::Uuid;
pub(super) mod desk;
#[cfg(test)]
mod import_tests;

const SCHEMA: &str = "mere.authoring.live/v1";
pub(super) const INTENT: &str = "mere.authoring.live";
const MAX: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Material {
    Text(Vec<String>),
    Bytes(Vec<Vec<u8>>),
    Tree(Vec<(Option<u32>, String)>),
    Arrangement { ticks: u64, spans: Vec<(u64, u64)> },
    Statements { terms: Vec<Term>, quads: Vec<Quad> },
}
pub type Quad = (u32, u32, u32, Option<u32>);
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Term {
    Iri(String),
    Literal(String),
    Blank,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TextEdit {
    Replace {
        window: u32,
        start: u64,
        end: u64,
        value: String,
    },
    Copy {
        window: u32,
        start: u64,
        end: u64,
        to_window: u32,
        offset: u64,
    },
    Move {
        window: u32,
        start: u64,
        end: u64,
        to_window: u32,
        offset: u64,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TreeEdit {
    SetText(String),
    Remove,
    InsertBefore(String),
    AppendChild(String),
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum StatementEdit {
    Assert(Quad),
    Withdraw(Quad),
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Edits {
    Text(Vec<TextEdit>),
    Bytes(Vec<(u32, u64, u64, Vec<u8>)>),
    Tree(Vec<(u32, TreeEdit)>),
    Arrangement(Vec<(u32, u64, u64)>),
    Statements(Vec<StatementEdit>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Command {
    Read,
    Review(Edits),
    Check,
    Apply,
    Closed(String),
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Decision {
    Yes,
    Applied,
    Refused(String),
    Stale,
    Unknown(String),
}

#[derive(Debug)]
pub struct Request {
    pub caller: String,
    pub tool: String,
    pub command: Command,
    answer: mpsc::Sender<Decision>,
    lease: Option<mpsc::Sender<mpsc::Sender<bool>>>,
}
impl Request {
    /// Check the exact pending request on the same admitted connection.
    /// A disconnected, expired or superseded call is not a write grant.
    pub fn is_live(&self) -> bool {
        if matches!(self.command, Command::Closed(_)) {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        self.lease.as_ref().is_some_and(|l| l.send(tx).is_ok())
            && rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }

    pub fn reply(self, decision: Decision) {
        let _ = self.answer.send(decision);
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Listing {
    pub id: Uuid,
    pub app: String,
    pub label: String,
}
#[derive(Serialize, Deserialize)]
struct Message {
    schema: String,
    nonce: Uuid,
    action: Op,
}
#[derive(Serialize, Deserialize, Debug)]
pub(super) enum Op {
    RequestRead(catchment::HomeId),
    ReadGranted,
    Share(String),
    List,
    Pull(Uuid),
    Held(Uuid, Uuid),
    Ready(Uuid),
    Reply(Uuid, Uuid, Decision, Option<Material>),
    Ask(Uuid, String, Command),
    Poll(Uuid, Uuid),
    Cancel(Uuid),
    Inspect(catchment::HomeId, pandect::common_graph::Reference, bool),
    ImportV1(Box<super::imports::Request>),
}
#[derive(Serialize, Deserialize, Debug)]
pub(super) enum Out {
    Granted(Option<super::common::Reading>),
    Offered(Uuid),
    Choices(Vec<Listing>),
    Wait,
    Received(Uuid, String, String, Command),
    Sent(Uuid),
    Result(Decision, Option<Material>),
    Ack,
    Closed(String),
    ImportV1(Box<super::imports::Reply>),
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
impl Client {
    pub async fn request_read(&mut self, home: catchment::HomeId) -> Result<(), String> {
        self.0.open_session().await.map_err(err)?;
        match self.exchange(Op::RequestRead(home)).await? {
            Out::Ack => Ok(()),
            _ => Err("Missing reader".into()),
        }
    }
    pub async fn inspect(
        &mut self,
        home: catchment::HomeId,
        item: pandect::common_graph::Reference,
        temporary: bool,
    ) -> Result<(), String> {
        self.0.open_session().await.map_err(err)?;
        match self.exchange(Op::Inspect(home, item, temporary)).await? {
            Out::Ack => Ok(()),
            _ => Err("The owner viewer did not respond.".into()),
        }
    }
    pub async fn temporary_read(&mut self) -> Result<Option<super::common::Reading>, String> {
        match self.exchange(Op::ReadGranted).await? {
            Out::Granted(view) => Ok(view),
            _ => Err("Missing grant".into()),
        }
    }

    pub(super) async fn exchange(&mut self, action: Op) -> Result<Out, String> {
        let nonce = Uuid::new_v4();
        let payload = chirograph::wire::encode(&Message {
            schema: SCHEMA.into(),
            nonce,
            action,
        })
        .map_err(err)?;
        if payload.len() > MAX {
            return Err("The selection exceeds the local handoff limit".into());
        }
        let snapshot = self
            .0
            .snapshot(chirograph::ProjectionRequest {
                version: self.0.projection_version(),
                ..super::ReservoirEndpoint::request()
            })
            .await
            .map_err(err)?;
        let intent = IntentInvocation {
            session: snapshot.session,
            target: super::RESERVOIR_INSTANCE,
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: INTENT.into(),
            payload,
        };
        match self
            .0
            .request_body(CarrierRequestBody::Intent(intent))
            .await
            .map_err(err)?
        {
            CarrierResponseBody::Intent(IntentResult::Accepted) => {},
            CarrierResponseBody::Intent(IntentResult::Rejected { reason }) => return Err(reason),
            _ => return Err("Live request not confirmed. Reopen the offer.".into()),
        }
        let name = format!("{SCHEMA}/{nonce}");
        let value = self
            .0
            .read_cards()
            .await
            .map_err(err)?
            .into_iter()
            .flat_map(|c| c.card.values)
            .find(|v| v.label == name)
            .ok_or("Live request reply missing")?
            .value;
        serde_json::from_str(&value).map_err(err)
    }
}

/// Holds exactly one recipient-side offer. Drop to revoke. The owner
/// validates its revision on each command, including just before applying.
#[derive(Debug)]
pub struct Owner {
    messages: Mutex<mpsc::Receiver<Request>>,
    revoked: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.revoked
            .store(true, std::sync::atomic::Ordering::Release);
    }
}
impl Owner {
    pub fn poll(&self) -> Option<Request> {
        let request = self.messages.lock().ok()?.try_recv().ok()?;
        (matches!(request.command, Command::Closed(_)) || request.is_live()).then_some(request)
    }
    pub fn share(
        endpoint: String,
        app: &str,
        declaration: AppDeclaration,
        label: String,
        material: Material,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        if label.trim().is_empty() || label.len() > 128 || label.chars().any(char::is_control) {
            return Err("Choose a short offer label".into());
        }
        if serde_json::to_vec(&material).map_err(err)?.len() > MAX / 2 {
            return Err("Offer a smaller selection".into());
        }
        let (tx, rx) = mpsc::channel();
        let owner = Self {
            messages: Mutex::new(rx),
            revoked: Arc::default(),
        };
        let revoked = owner.revoked.clone();
        let app = AppId::new(app);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(err)?;
        std::thread::Builder::new()
            .name("draft-offer".into())
            .spawn(move || {
                let serve = async {
                    let mut client = Client::connect(&endpoint, app, declaration).await?;
                    client.0.open_session().await.map_err(err)?;
                    let Out::Offered(id) = client.exchange(Op::Share(label)).await? else {
                        return Err("Offer not accepted".to_string());
                    };
                    while !revoked.load(std::sync::atomic::Ordering::Acquire) {
                        match client.exchange(Op::Pull(id)).await? {
                            Out::Wait => tokio::time::sleep(Duration::from_millis(300)).await,
                            Out::Closed(why) => return Ok(why),
                            Out::Received(request, caller, tool, command) => {
                                let read = command == Command::Read;
                                let apply = command == Command::Apply;
                                let (answer, replies) = mpsc::channel();
                                let (lease, probes) = mpsc::channel::<mpsc::Sender<bool>>();
                                tx.send(Request {
                                    lease: Some(lease),
                                    caller,
                                    tool,
                                    command,
                                    answer,
                                })
                                .map_err(err)?;
                                wake();
                                let choice = loop {
                                    if let Ok(probe) = probes.try_recv() {
                                        let live = !revoked
                                            .load(std::sync::atomic::Ordering::Acquire)
                                            && matches!(
                                                client.exchange(Op::Held(id, request)).await,
                                                Ok(Out::Ack)
                                            );
                                        let _ = probe.send(live);
                                        if !live {
                                            return Err("The caller has left".into());
                                        }
                                    }
                                    match replies.try_recv() {
                                        Ok(choice) => break choice,
                                        Err(mpsc::TryRecvError::Empty)
                                            if !revoked
                                                .load(std::sync::atomic::Ordering::Acquire) =>
                                        {
                                            tokio::time::sleep(Duration::from_millis(15)).await;
                                        },
                                        _ => {
                                            break Decision::Refused(
                                                "The offer was withdrawn".into(),
                                            );
                                        },
                                    }
                                };
                                let value =
                                    (read && choice == Decision::Yes).then(|| material.clone());
                                let final_answer = apply || choice != Decision::Yes;
                                let Out::Ack = client
                                    .exchange(Op::Reply(id, request, choice, value))
                                    .await?
                                else {
                                    return Err("Reply not confirmed".into());
                                };
                                if final_answer {
                                    return Ok("Offer finished".into());
                                }
                            },
                            _ => return Err("Unexpected owner response".into()),
                        }
                    }
                    Ok("Offer withdrawn".into())
                };
                let message = rt
                    .block_on(async {
                        tokio::time::timeout(Duration::from_secs(900), serve)
                            .await
                            .unwrap_or_else(|_| Err("Offer expired".into()))
                    })
                    .unwrap_or_else(|e| e);
                let (answer, _) = mpsc::channel();
                let _ = tx.send(Request {
                    caller: String::new(),
                    tool: String::new(),
                    lease: None,
                    command: Command::Closed(message),
                    answer,
                });
                wake();
            })
            .map_err(err)?;
        Ok(owner)
    }
}

/// One initiator connection remains in place across preview, check and
/// commit. A lost result terminates the handoff, never resubmits it.
pub struct Session {
    client: Client,
    tool: String,
    known: Vec<Uuid>,
}
impl Session {
    pub async fn connect(
        endpoint: &str,
        app: &str,
        declaration: AppDeclaration,
        tool: String,
    ) -> Result<Self, String> {
        let mut client = Client::connect(endpoint, AppId::new(app), declaration).await?;
        client.0.open_session().await.map_err(err)?;
        Ok(Self {
            client,
            tool,
            known: vec![],
        })
    }
    pub async fn ready(&mut self, id: Uuid) -> bool {
        matches!(self.client.exchange(Op::Ready(id)).await, Ok(Out::Ack))
    }
    pub async fn offers(&mut self) -> Result<Vec<Listing>, String> {
        let Out::Choices(list) = self.client.exchange(Op::List).await? else {
            return Err("Missing offers".into());
        };
        Ok(list)
    }
    pub async fn read(&mut self, id: Uuid) -> Result<Material, String> {
        let (answer, value) = self.call(id, Command::Read).await?;
        if let (Decision::Yes, Some(v)) = (answer, value) {
            self.known.push(id);
            return Ok(v);
        }
        Err("The owner did not release this selection".into())
    }
    pub async fn ask(&mut self, id: Uuid, command: Command) -> Result<Decision, String> {
        if !self.known.contains(&id) {
            return Err("Target not admitted".into());
        }
        self.call(id, command).await.map(|v| v.0)
    }
    async fn call(
        &mut self,
        id: Uuid,
        command: Command,
    ) -> Result<(Decision, Option<Material>), String> {
        let ask = async {
            let Out::Sent(request) = self
                .client
                .exchange(Op::Ask(id, self.tool.clone(), command))
                .await?
            else {
                return Err("Owner missing".into());
            };
            loop {
                match self.client.exchange(Op::Poll(id, request)).await? {
                    Out::Result(choice, value) => return Ok((choice, value)),
                    Out::Wait => tokio::time::sleep(Duration::from_millis(250)).await,
                    Out::Closed(why) => return Err(why),
                    _ => return Err("Owner did not confirm the request".into()),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(180), ask)
            .await
            .map_err(|_| "Owner did not confirm in time".to_string())?
    }
    pub async fn cancel(&mut self, id: Uuid) {
        let _ = self.client.exchange(Op::Cancel(id)).await;
    }
}
