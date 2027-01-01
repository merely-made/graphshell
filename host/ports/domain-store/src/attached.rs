use std::cell::RefCell;
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use catchment::{HomeId, MereBlobRef};
use kernel::graph::Graph;
use mere::session::SessionGraph;
use mere_records::Held;
use mere_records::keyed::{Merging, Records, Vocabulary};
use mere_resident::domain_client::{
    ATTEMPTS, DomainClient, Line, MOVED, Seen, Versions, ensure_domain_for,
};
use mere_resident::embedded_reservoir::{ApplicationReservoirOptions, ReservoirAttachment};
use ostiary::app_admission::AppId;
use ostiary::declaration::AppDeclaration;
use personae::{PersonaId, ProfileId};
use serde_json::Value;

use graphshell_door::projection::AppBrokerClient;

use crate::worker::{Reply, Worker, closed};
use crate::{Change, RecordDomain, RecordMere, Select, Step, err};

type Work = Box<dyn for<'a> FnOnce(&'a mut Option<Client>) -> Working<'a> + Send>;
type Working<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

const FETCH: Duration = Duration::from_secs(20);
pub const SESSION: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone)]
pub struct DomainUse<R> {
    pub app: &'static str,
    pub declaration: AppDeclaration,
    pub domain: &'static str,
    pub title: &'static str,
    pub vocabulary: Vocabulary,
    pub rules: R,
}

#[derive(Clone)]
struct Part {
    title: Arc<str>,
    select: Option<Select>,
    seen: Arc<Mutex<Option<Seen>>>,
}

impl Part {
    fn now(&self, seen: Option<Seen>) {
        *self.seen.lock().unwrap_or_else(|held| held.into_inner()) = seen;
    }

    fn seen(&self) -> Option<Seen> {
        *self.seen.lock().unwrap_or_else(|held| held.into_inner())
    }
}

const READINGS: usize = 8;

/// The versions read last, so that the next one is read by what changed.
#[derive(Default)]
struct Readings(RefCell<VecDeque<(Graph, Records)>>);

impl Readings {
    fn read(&self, vocabulary: &Vocabulary, graph: &Graph) -> Result<Records, String> {
        let mut held = self.0.borrow_mut();
        let version = graph.resources().version();
        let same = |(one, _): &(Graph, _)| one.resources().version() == version;
        if let Some(at) = held.iter().position(same) {
            return Ok(held[at].1.clone());
        }
        let since =
            |(one, records): &(Graph, Records)| vocabulary.read_since((one, records), graph);
        let records = held.iter().find_map(since);
        let records = records.unwrap_or_else(|| vocabulary.read(graph))?;
        held.truncate(READINGS - 1);
        held.push_front((graph.clone(), records.clone()));
        Ok(records)
    }
}

enum Ask {
    Lines(Part, Reply<Vec<Versions<Records>>>),
    Update(Part, Change, Reply<Records>),
    Moved(Part, Reply<bool>),
    Discard(Part, Reply<()>),
    Sessions(Work),
}

enum Body {
    Store(Vec<u8>, Reply<Value>),
    Read(Value, Reply<Vec<u8>>),
}

pub struct Resident {
    pub endpoint: String,
    pub shared_root: std::path::PathBuf,
    pub vault_dir: std::path::PathBuf,
}

impl Resident {
    pub fn configured() -> Self {
        Self {
            endpoint: ostiary::app_admission::configured_app_endpoint(),
            shared_root: catchment::shared_root::shared_root(),
            vault_dir: personae::default_vault_dir(),
        }
    }
}

pub struct Embedded(Worker<()>);

impl Embedded {
    pub fn start<R>(
        used: &DomainUse<R>,
        resident: &Resident,
        profile: Option<&ProfileId>,
    ) -> Result<Self, String> {
        let options = ApplicationReservoirOptions {
            endpoint: resident.endpoint.clone(),
            application: AppId::new(used.app),
            declaration: used.declaration.clone(),
            domain: catchment::DomainId::new(used.domain).map_err(err)?,
            shared_root: resident.shared_root.clone(),
            vault_dir: resident.vault_dir.clone(),
            profile: profile.cloned(),
            persona: None,
            session_duration: SESSION,
        };
        Self::hold(used.app, async move || {
            let mut prompt = dramatis_resident::startup_vault::NativeOrTerminal {
                native: mere_resident::identity_ui::SystemNativeIdentityUi::default(),
            };
            ReservoirAttachment::open_application(options, &mut prompt, |routes| async {
                routes.with_resident_defaults().map_err(err)
            })
            .await
            .map_err(err)
        })
    }

    pub fn hold(
        app: &'static str,
        open: impl AsyncFnOnce() -> Result<ReservoirAttachment, String> + Send + 'static,
    ) -> Result<Self, String> {
        Worker::start(format!("{app}-resident"), move |runtime, opened, stop| {
            let attachment = match runtime.block_on(open()) {
                Ok(attachment) => attachment,
                Err(error) => return drop(opened.send(Err(error))),
            };
            let _ = opened.send(Ok(()));
            let _ = stop.recv();
            if let Err(error) = runtime.block_on(attachment.close()) {
                eprintln!("[{app}] the shared store closed with an error: {error}");
            }
        })
        .map(Self)
    }
}

type Persona = Arc<OnceLock<String>>;
type Selected = Option<(PersonaId, HomeId)>;

struct Workers {
    records: Worker<Ask>,
    bodies: Worker<Body>,
    _embedded: Option<Embedded>,
}

#[derive(Clone)]
pub struct Attached {
    persona: Persona,
    home: Option<HomeId>,
    part: Part,
    workers: Arc<Workers>,
}

impl Attached {
    pub fn join<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        resident: &Resident,
        profile: Option<&ProfileId>,
    ) -> Result<Self, String> {
        let embedded = Embedded::start(used, resident, profile)?;
        Self::open(used, resident.endpoint.clone(), None, Some(embedded))
    }

    pub fn persona(&self) -> &str {
        self.persona.get().map_or("", String::as_str)
    }

    pub fn open<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        endpoint: String,
        persona: Option<PersonaId>,
        embedded: Option<Embedded>,
    ) -> Result<Self, String> {
        Self::attach(used, endpoint, persona, None, embedded)
    }

    /// Open or create the domain in the chosen Mere. Record and body
    /// workers keep that address across reconnects and sub-selections.
    ///
    /// # Errors
    /// Reject a different resident persona or missing route permission.
    pub fn open_in<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        endpoint: String,
        persona: PersonaId,
        home: HomeId,
        embedded: Option<Embedded>,
    ) -> Result<Self, String> {
        Self::attach(used, endpoint, None, Some((persona, home)), embedded)
    }

    /// None means the legacy personal open.
    pub fn home(&self) -> Option<HomeId> {
        self.home
    }

    fn attach<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        endpoint: String,
        expected: Option<PersonaId>,
        selected: Selected,
        embedded: Option<Embedded>,
    ) -> Result<Self, String> {
        let known = Persona::default();
        if let Some(persona) = selected.map(|(persona, _)| persona).or(expected) {
            let _ = known.set(persona.as_uuid().to_string());
        }
        let persona = known.clone();
        let bodies = bodies(used.clone(), endpoint.clone(), persona.clone(), selected)?;
        let part = Part {
            title: used.title.into(),
            select: None,
            seen: Arc::default(),
        };
        let used = used.clone();
        let worker = Worker::start(
            format!("{}-records", used.app),
            move |runtime, opened, asks| {
                let mut client =
                    match runtime.block_on(connect(&used, &endpoint, &persona, selected)) {
                        Ok(client) => {
                            let _ = opened.send(Ok(()));
                            Some(client)
                        },
                        Err(error) => return drop(opened.send(Err(error))),
                    };
                let readings = Readings::default();
                while let Ok(ask) = asks.recv() {
                    runtime.block_on(async {
                        if client.is_none() {
                            client = connect(&used, &endpoint, &persona, selected).await.ok();
                        }
                        match ask {
                            Ask::Lines(part, reply) => {
                                let lines = lines(&used, &part, &mut client, &readings).await;
                                let seen = client.as_ref().and_then(DomainClient::seen);
                                part.now(lines.as_ref().ok().and(seen));
                                let _ = reply.send(lines.map(|(_, versions)| versions));
                            },
                            Ask::Update(part, change, reply) => {
                                part.now(None);
                                let saved =
                                    update(&used, &part, &mut client, &change, &readings).await;
                                let _ = reply.send(saved);
                            },
                            Ask::Moved(part, reply) => {
                                let moved = match part.seen() {
                                    Some(seen) => moved(&mut client, seen).await,
                                    None => Ok(true),
                                };
                                let _ = reply.send(moved);
                            },
                            Ask::Discard(part, reply) => {
                                part.now(None);
                                let gone = discard(&used, &part, &mut client, &readings).await;
                                let _ = reply.send(gone);
                            },
                            Ask::Sessions(work) => work(&mut client).await,
                        }
                    });
                }
                if let Some(client) = client {
                    let _ = runtime.block_on(client.close());
                }
            },
        )?;
        Ok(Self {
            persona: known,
            home: selected.map(|(_, home)| home),
            part,
            workers: Arc::new(Workers {
                records: worker,
                bodies,
                _embedded: embedded,
            }),
        })
    }
}

impl Attached {
    pub(crate) fn work<T: Send + 'static>(
        &self,
        work: impl for<'a> FnOnce(
            &'a mut Client,
        ) -> Pin<Box<dyn Future<Output = Result<T, String>> + 'a>>
        + Send
        + 'static,
    ) -> Result<T, String> {
        self.workers.records.ask(|reply| {
            Ask::Sessions(Box::new(move |client| {
                Box::pin(async move {
                    let done = match client.as_mut() {
                        Some(held) => work(held).await,
                        None => Err(closed()),
                    };
                    if done.as_ref().is_err_and(|reason| reason != MOVED) {
                        *client = None;
                    }
                    let _ = reply.send(done);
                })
            }))
        })
    }
}

impl RecordDomain for Attached {
    fn only(&self, title: &str, select: Select) -> Self {
        Self {
            part: Part {
                title: title.into(),
                select: Some(select),
                seen: Arc::default(),
            },
            ..self.clone()
        }
    }

    fn discard(&self) -> Result<(), String> {
        let part = self.part.clone();
        self.workers.records.ask(|reply| Ask::Discard(part, reply))
    }
}

impl RecordMere for Attached {
    fn lines(&self) -> Result<Vec<Versions<Records>>, String> {
        let part = self.part.clone();
        self.workers.records.ask(|reply| Ask::Lines(part, reply))
    }

    fn update(&self, change: Change) -> Result<Records, String> {
        let part = self.part.clone();
        let records = &self.workers.records;
        records.ask(|reply| Ask::Update(part, change, reply))
    }

    fn moved(&self) -> Result<bool, String> {
        let part = self.part.clone();
        self.workers.records.ask(|reply| Ask::Moved(part, reply))
    }

    fn store(&self, body: Vec<u8>) -> Result<Value, String> {
        self.workers.bodies.ask(|reply| Body::Store(body, reply))
    }

    fn body(&self, reference: Value) -> Result<Vec<u8>, String> {
        let bodies = &self.workers.bodies;
        bodies.ask(|reply| Body::Read(reference, reply))
    }
}

pub(crate) type Client = DomainClient<AppBrokerClient>;

fn bodies<R: Merging + Clone + Send + Sync + 'static>(
    used: DomainUse<R>,
    endpoint: String,
    persona: Persona,
    selected: Selected,
) -> Result<Worker<Body>, String> {
    Worker::start(
        format!("{}-bodies", used.app),
        move |runtime, opened, asks| {
            let _ = opened.send(Ok(()));
            let mut client = None;
            while let Ok(ask) = asks.recv() {
                runtime.block_on(async {
                    if client.is_none() {
                        client = connect(&used, &endpoint, &persona, selected).await.ok();
                    }
                    match ask {
                        Body::Store(body, reply) => {
                            let _ = reply.send(store(&mut client, &body).await);
                        },
                        Body::Read(reference, reply) => {
                            let body = fetch(&mut client, reference);
                            let within = tokio::time::timeout(FETCH, body).await;
                            let late = |_| Err("its device did not answer in time".into());
                            let _ = reply.send(within.unwrap_or_else(late));
                        },
                    }
                });
            }
            if let Some(client) = client {
                let _ = runtime.block_on(client.close());
            }
        },
    )
}

async fn store(client: &mut Option<Client>, body: &[u8]) -> Result<Value, String> {
    let held = client.as_mut().ok_or_else(closed)?;
    let stored = held.store_body(body).await;
    if stored.is_err() {
        *client = None;
    }
    serde_json::to_value(stored?).map_err(err)
}

async fn fetch(client: &mut Option<Client>, reference: Value) -> Result<Vec<u8>, String> {
    let reference: MereBlobRef = serde_json::from_value(reference).map_err(err)?;
    let mut held = client.take().ok_or_else(closed)?;
    let body = held.read_body(&reference).await?;
    *client = Some(held);
    Ok(body)
}

async fn connect<R: Merging + Clone + Send + Sync + 'static>(
    used: &DomainUse<R>,
    endpoint: &str,
    persona: &Persona,
    selected: Selected,
) -> Result<Client, String> {
    let (app, declaration) = (AppId::new(used.app), used.declaration.clone());
    let client = if let Some((expected, home)) = selected {
        DomainClient::open_in(endpoint, app, declaration, used.domain, expected, home).await?
    } else {
        let expected = persona.get().map(String::as_str);
        let found =
            ensure_domain_for(endpoint, &app, &declaration, used.domain, expected, None).await?;
        if *persona.get_or_init(|| found.clone()) != found {
            return Err("the running resident keeps another persona's data".into());
        }
        DomainClient::open(endpoint, app, declaration, used.domain).await?
    };
    let (vocabulary, rules) = (used.vocabulary, used.rules.clone());
    let check =
        move |from: Option<&Graph>, graph: &Graph| vocabulary.check_from(&rules, from, graph);
    Ok(client.checked_by(Arc::new(check)))
}

async fn lines<R>(
    used: &DomainUse<R>,
    part: &Part,
    client: &mut Option<Client>,
    readings: &Readings,
) -> Result<(Vec<Line>, Vec<Versions<Records>>), String> {
    let held = client.as_mut().ok_or_else(closed)?;
    let lines = match held.lines().await {
        Ok(lines) => lines,
        Err(error) => {
            *client = None;
            return Err(error);
        },
    };
    let mut kept = Vec::new();
    for line in lines {
        let versions = line.versions(|graph| readings.read(&used.vocabulary, graph))?;
        let holds = |head: &Records| *head != Records::default();
        let ours = versions.heads.iter().any(holds);
        let mut graphs = line.heads.iter().map(|head| &head.graph);
        if ours || graphs.all(|graph| Held::of(graph).resources.is_empty()) {
            kept.push((line, versions));
        }
    }
    let wanted = |(_, versions): &(Line, Versions<Records>)| {
        let mut filled = versions
            .heads
            .iter()
            .filter(|head| **head != Records::default());
        filled.any(|head| part.select.as_ref().is_none_or(|select| select(head)))
    };
    if part.select.is_some() || kept.iter().any(wanted) {
        kept.retain(wanted);
    }
    let one = kept.iter().any(|(line, _)| !line.causal) || !kept.iter().any(wanted);
    if part.select.is_none() && one {
        kept.truncate(1);
    }
    Ok(kept.into_iter().unzip())
}

async fn moved(client: &mut Option<Client>, since: Seen) -> Result<bool, String> {
    let held = client.as_mut().ok_or_else(closed)?;
    let moved = held.moved(Some(since)).await;
    if moved.is_err() {
        *client = None;
    }
    moved
}

async fn discard<R>(
    used: &DomainUse<R>,
    part: &Part,
    client: &mut Option<Client>,
    readings: &Readings,
) -> Result<(), String> {
    for _ in 0..ATTEMPTS {
        let (lines, _) = lines(used, part, client, readings).await?;
        let held = client.as_mut().ok_or_else(closed)?;
        match held.discard(&lines).await {
            Err(reason) if reason == MOVED => {},
            Err(reason) => {
                *client = None;
                return Err(reason);
            },
            Ok(()) => return Ok(()),
        }
    }
    Err(MOVED.into())
}

async fn update<R: Merging>(
    used: &DomainUse<R>,
    part: &Part,
    client: &mut Option<Client>,
    change: &Change,
    readings: &Readings,
) -> Result<Records, String> {
    let put = |graph: &mut Graph, records: &Records| {
        let held = readings.read(&used.vocabulary, graph)?;
        if used.rules.by_record().is_none() {
            used.rules.validate(records)?;
            return used.vocabulary.write_over(graph, &held, records);
        }
        let from = graph.clone();
        used.vocabulary.write_over(graph, &held, records)?;
        used.vocabulary.check_from(&used.rules, Some(&from), graph)
    };
    for _ in 0..ATTEMPTS {
        let (lines, versions) = lines(used, part, client, readings).await?;
        let step = change(&versions)?;
        let held = client.as_mut().ok_or_else(closed)?;
        let (saved, records) = match step {
            Step::Together(records) => {
                let change = |graph: &mut Graph| put(graph, &records);
                (held.settle(&part.title, &lines, change).await, records)
            },
            Step::Apart {
                line,
                head,
                records,
            } => {
                let change = |graph: &mut Graph| put(graph, &records);
                let head = &lines[line].heads[head];
                (held.edit_head(head, change).await, records)
            },
        };
        match saved {
            Err(reason) if reason == MOVED => {},
            Err(reason) => {
                *client = None;
                return Err(reason);
            },
            Ok(()) => return Ok(records),
        }
    }
    Err(MOVED.into())
}

#[test]
fn selected_attachment_does_not_widen_the_application_declaration() {
    #[derive(Clone)]
    struct Rules;
    impl Merging for Rules {
        fn validate(&self, _: &Records) -> Result<(), String> {
            panic!("undeclared route reached the validator")
        }
    }
    let used = DomainUse {
        app: "reader",
        declaration: AppDeclaration::default(),
        domain: "notes",
        title: "Notes",
        vocabulary: Vocabulary {
            prefix: "urn:notes:",
            class: "urn:notes:entry",
            body: "urn:notes:body",
        },
        rules: Rules,
    };
    let home = HomeId(*PersonaId::new().as_uuid());
    let result = Attached::open_in(&used, String::new(), PersonaId::new(), home, None);
    assert!(result.err().unwrap().contains("not declared"));
}
