use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};

wasmtime::component::bindgen!({
    path: "../../../../crates/graphshell-endpoint/wit",
    world: "document-core",
    exports: { default: async },
});

use mere::script::document::{DocumentQuery, DocumentView, Mutation, ViewNode};

#[path = "../../../crates/script/document-host/src/net.rs"]
#[allow(dead_code)]
mod net;
use net::host_in_origins;

fn content_hash(kind: &str, text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET;
    for byte in kind.bytes().chain([0]).chain(text.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
    }
    hash
}

struct Node {
    id: u64,
    parent: Option<u64>,
    kind: String,
    text: String,
}

pub struct Document {
    nodes: Vec<Node>,
    next_id: u64,
    pub revision: u64,
}

impl Document {
    pub fn page() -> Self {
        let mut doc = Document {
            nodes: Vec::new(),
            next_id: 1,
            revision: 0,
        };
        let root = doc.create(None, "#document", "");
        let body = doc.create(Some(root), "body", "");
        let p = doc.create(Some(body), "p", "");
        doc.create(Some(p), "#text", "Hello");
        doc
    }

    fn create(&mut self, parent: Option<u64>, kind: &str, text: &str) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(Node {
            id,
            parent,
            kind: kind.into(),
            text: text.into(),
        });
        id
    }

    pub fn texts(&self) -> String {
        let texts: Vec<&str> = self
            .nodes
            .iter()
            .filter(|n| n.kind == "#text")
            .map(|n| n.text.as_str())
            .collect();
        texts.join(",")
    }

    fn view(&self, query: &DocumentQuery) -> DocumentView {
        let in_scope = |n: &Node| match query {
            DocumentQuery::WholeDocument => true,
            DocumentQuery::Subtree(root) => self.is_within(n.id, *root),
        };
        let nodes = self
            .nodes
            .iter()
            .filter(|n| in_scope(n))
            .map(|n| ViewNode {
                id: n.id,
                parent: n.parent,
                kind: n.kind.clone(),
                text: n.text.clone(),
                content_hash: content_hash(&n.kind, &n.text),
            })
            .collect();
        DocumentView {
            revision: self.revision,
            nodes,
        }
    }

    fn is_within(&self, mut id: u64, root: u64) -> bool {
        loop {
            if id == root {
                return true;
            }
            match self
                .nodes
                .iter()
                .find(|n| n.id == id)
                .and_then(|n| n.parent)
            {
                Some(parent) => id = parent,
                None => return false,
            }
        }
    }

    fn apply(&mut self, expected: u64, changes: &[Mutation]) -> Applied {
        if expected != self.revision {
            return Applied::Conflict(self.revision);
        }
        for change in changes {
            let named = match change {
                Mutation::SetText(a) => a.node,
                Mutation::Remove(id) => *id,
                Mutation::InsertBefore(a) => a.reference,
                Mutation::AppendChild(a) => a.parent,
            };
            if !self.nodes.iter().any(|n| n.id == named) {
                return Applied::UnknownNode(named);
            }
        }
        if changes.is_empty() {
            return Applied::Applied(self.revision);
        }
        for change in changes {
            match change {
                Mutation::SetText(a) => {
                    if let Some(n) = self.nodes.iter_mut().find(|n| n.id == a.node) {
                        if n.kind == "#text" {
                            n.text = a.text.clone();
                        }
                    }
                },
                Mutation::Remove(id) => {
                    let doomed: Vec<u64> = self
                        .nodes
                        .iter()
                        .filter(|n| self.is_within(n.id, *id))
                        .map(|n| n.id)
                        .collect();
                    self.nodes.retain(|n| !doomed.contains(&n.id));
                },
                Mutation::InsertBefore(a) => {
                    let at = self.nodes.iter().position(|n| n.id == a.reference);
                    if let Some(at) = at {
                        let parent = self.nodes[at].parent;
                        let id = self.next_id;
                        self.next_id += 1;
                        let node = Node {
                            id,
                            parent,
                            kind: a.new.kind.clone(),
                            text: a.new.text.clone(),
                        };
                        self.nodes.insert(at, node);
                    }
                },
                Mutation::AppendChild(a) => {
                    self.create(Some(a.parent), &a.new.kind, &a.new.text);
                },
            }
        }
        self.revision += 1;
        Applied::Applied(self.revision)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    Applied(u64),
    Conflict(u64),
    UnknownNode(u64),
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub fuel: Option<u64>,
    pub epoch_deadline: Option<u64>,
    pub tick_every_imports: u64,
    pub memory_cap: Option<usize>,
    pub origins: Vec<String>,
    pub max_fetches_per_turn: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            fuel: None,
            epoch_deadline: None,
            tick_every_imports: 0,
            memory_cap: None,
            origins: vec!["example.com".into()],
            max_fetches_per_turn: 32,
        }
    }
}

pub(crate) struct Watched {
    pub(crate) inner: StoreLimits,
    pub(crate) peak_bytes: usize,
    pub(crate) denied: u32,
}

impl ResourceLimiter for Watched {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let allowed = self.inner.memory_growing(current, desired, maximum)?;
        if allowed {
            self.peak_bytes = self.peak_bytes.max(desired);
        } else {
            self.denied += 1;
        }
        Ok(allowed)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.inner.table_growing(current, desired, maximum)
    }
}

pub struct ScriptHost {
    pub doc: Document,
    pub logs: Vec<String>,
    limits: Watched,
    engine: Engine,
    origins: Vec<String>,
    max_fetches: u32,
    fetches_this_turn: u32,
    tick_every: u64,
    import_calls: u64,
}

impl ScriptHost {
    fn imported(&mut self) {
        self.import_calls += 1;
        if self.tick_every != 0 && self.import_calls % self.tick_every == 0 {
            self.engine.increment_epoch();
        }
    }
}

impl mere::script::log::Host for ScriptHost {
    fn log(&mut self, message: String) {
        self.imported();
        self.logs.push(message);
    }
}

impl mere::script::caps::Host for ScriptHost {
    fn granted(&mut self) -> Vec<String> {
        self.imported();
        vec![
            "mere:script/log".into(),
            "mere:script/document-host".into(),
            "mere:script/net".into(),
        ]
    }
}

impl mere::script::net::Host for ScriptHost {}

impl<T: Send + 'static> mere::script::net::HostWithStore<T> for HasSelf<ScriptHost> {
    async fn fetch(
        accessor: &wasmtime::component::Accessor<T, Self>,
        req: mere::script::net::Request,
    ) -> Result<mere::script::net::Response, String> {
        // Exercise a pending import, including a wake, without granting network I/O.
        let result = accessor.with(|mut host| host.get().fetch(req));
        let mut yielded = false;
        std::future::poll_fn(|cx| {
            if std::mem::replace(&mut yielded, true) {
                std::task::Poll::Ready(())
            } else {
                cx.waker().wake_by_ref();
                std::task::Poll::Pending
            }
        })
        .await;
        result
    }
}

impl ScriptHost {
    fn fetch(
        &mut self,
        req: mere::script::net::Request,
    ) -> Result<mere::script::net::Response, String> {
        self.imported();
        if self.fetches_this_turn >= self.max_fetches {
            return Err(format!(
                "net.fetch: per-turn request limit reached ({})",
                self.max_fetches
            ));
        }
        self.fetches_this_turn += 1;
        if !host_in_origins(&req.url, &self.origins) {
            return Err(format!(
                "net.fetch: {} is outside this script's net origins",
                req.url
            ));
        }
        Ok(mere::script::net::Response {
            status: 200,
            content_type: Some("text/plain".into()),
            body: format!("fetched:{}", req.url),
        })
    }
}

impl mere::script::document_host::Host for ScriptHost {
    fn inspect(&mut self, query: DocumentQuery) -> DocumentView {
        self.imported();
        self.doc.view(&query)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Applied(u64),
    Rejected(Applied),
    Refused(String),
    Trapped(String),
}

pub struct Turn {
    pub outcome: Outcome,
    pub fuel_left: Option<u64>,
    pub memory_peak_bytes: usize,
    pub growths_denied: u32,
    pub text: String,
    pub revision: u64,
}

pub fn linker(engine: &Engine) -> wasmtime::Result<(Linker<ScriptHost>, crate::stubs::StubOutput)> {
    let mut linker = Linker::new(engine);
    let output = crate::stubs::add_wasi_stubs(&mut linker)?;
    mere::script::log::add_to_linker::<ScriptHost, HasSelf<ScriptHost>>(&mut linker, |s| s)?;
    mere::script::caps::add_to_linker::<ScriptHost, HasSelf<ScriptHost>>(&mut linker, |s| s)?;
    mere::script::net::add_to_linker::<ScriptHost, HasSelf<ScriptHost>>(&mut linker, |s| s)?;
    mere::script::document_host::add_to_linker::<ScriptHost, HasSelf<ScriptHost>>(
        &mut linker,
        |s| s,
    )?;
    Ok((linker, output))
}

pub struct Script {
    store: Store<ScriptHost>,
    guest: DocumentCore,
    limits: Limits,
    ended: bool,
}

const UNLIMITED_FUEL: u64 = i64::MAX as u64;
const UNLIMITED_EPOCHS: u64 = u64::MAX / 2;

fn trapped(error: &wasmtime::Error) -> Outcome {
    Outcome::Trapped(match error.downcast_ref::<wasmtime::Trap>() {
        Some(trap) => trap.to_string(),
        None => format!("{error:#}"),
    })
}

impl Script {
    pub fn attach(
        engine: &Engine,
        linker: &Linker<ScriptHost>,
        component: &Component,
        limits: &Limits,
    ) -> wasmtime::Result<Script> {
        let mut builder = StoreLimitsBuilder::new();
        if let Some(cap) = limits.memory_cap {
            builder = builder.memory_size(cap);
        }
        let watched = Watched {
            inner: builder.build(),
            peak_bytes: 0,
            denied: 0,
        };
        let host = ScriptHost {
            doc: Document::page(),
            logs: Vec::new(),
            limits: watched,
            engine: engine.clone(),
            origins: limits.origins.clone(),
            max_fetches: limits.max_fetches_per_turn,
            fetches_this_turn: 0,
            tick_every: limits.tick_every_imports,
            import_calls: 0,
        };
        let mut store = Store::new(engine, host);
        store.limiter(|h| &mut h.limits);
        store.set_fuel(limits.fuel.unwrap_or(UNLIMITED_FUEL))?;
        store.set_epoch_deadline(UNLIMITED_EPOCHS);
        let guest = crate::config::drive(DocumentCore::instantiate_async(
            &mut store, component, linker,
        ))?;
        crate::config::drive(guest.call_activate(&mut store))?;
        Ok(Script {
            store,
            guest,
            limits: limits.clone(),
            ended: false,
        })
    }

    pub fn fuel_limit(&self) -> Option<u64> {
        self.limits.fuel
    }

    pub fn deliver(&mut self, kind: &str, payload: &str) -> Turn {
        let fuel = self.limits.fuel.unwrap_or(UNLIMITED_FUEL);
        let outcome = if self.ended {
            Outcome::Trapped("the script was ended by an earlier trap".into())
        } else {
            self.store.data_mut().fetches_this_turn = 0;
            self.store.set_fuel(fuel).expect("fuel is on");
            self.store
                .set_epoch_deadline(self.limits.epoch_deadline.unwrap_or(UNLIMITED_EPOCHS));
            let event = mere::script::document::Event {
                kind: kind.into(),
                payload: payload.into(),
            };
            let turn = crate::config::drive(self.store.run_concurrent(async |accessor| {
                self.guest.call_handle_event(accessor, event).await
            }));
            match turn.and_then(std::convert::identity) {
                Err(error) => {
                    self.ended = true;
                    trapped(&error)
                },
                Ok(Err(turn_error)) => Outcome::Refused(match turn_error {
                    mere::script::document::TurnError::Refused(why) => why,
                    other => format!("{other:?}"),
                }),
                Ok(Ok(batch)) => {
                    let doc = &mut self.store.data_mut().doc;
                    match doc.apply(batch.expected_revision, &batch.changes) {
                        Applied::Applied(revision) => Outcome::Applied(revision),
                        other => Outcome::Rejected(other),
                    }
                },
            }
        };
        let host = self.store.data();
        Turn {
            outcome,
            fuel_left: self
                .store
                .get_fuel()
                .ok()
                .filter(|_| self.limits.fuel.is_some()),
            memory_peak_bytes: host.limits.peak_bytes,
            growths_denied: host.limits.denied,
            text: host.doc.texts(),
            revision: host.doc.revision,
        }
    }
}

pub fn run_turn(
    engine: &Engine,
    linker: &Linker<ScriptHost>,
    component: &Component,
    kind: &str,
    payload: &str,
    limits: &Limits,
) -> Turn {
    match Script::attach(engine, linker, component, limits) {
        Ok(mut script) => script.deliver(kind, payload),
        Err(error) => Turn {
            outcome: trapped(&error),
            fuel_left: None,
            memory_peak_bytes: 0,
            growths_denied: 0,
            text: Document::page().texts(),
            revision: 0,
        },
    }
}
