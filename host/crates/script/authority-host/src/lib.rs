mod changes;

use std::time::{Duration, Instant};

pub use guest_sandbox::{MAX_COMPONENT_BYTES, engine_config, wasmtime};
use guest_sandbox::{Floor, Guest, GuestStore};
use wasmtime::Engine;
use wasmtime::component::Linker;

wasmtime::component::bindgen!({
    path: "../wit",
    world: "authority-guest",
    exports: { default: async },
    with: { "mere:script/log": guest_sandbox::log },
});

use exports::mere::script::domain_authority::Claim as WitClaim;

pub use changes::{Answer, CALL_BYTES, Changed, Facet, Found, MOST_ROUNDS, Shown, Statement, Wanted};

pub const GRAPH_SNAPSHOT_AND_FACETS: &str = "mere.graph-snapshot-and-facets/json";

pub fn encode_graph_feed(graph: &kernel::graph::Graph) -> Result<Vec<u8>, String> {
    #[derive(serde::Serialize)]
    struct Feed<'a, S: serde::Serialize> {
        snapshot: &'a S,
        facets: &'a kernel::graph::NodeFacetStore,
    }
    let snapshot = graph.to_snapshot_at(0);
    serde_json::to_vec(&Feed { snapshot: &snapshot, facets: graph.facets() })
        .map_err(|error| format!("candidate encoding: {error}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub fuel: u64,
    pub memory_bytes: usize,
    pub candidate_bytes: usize,
}

impl Budget {
    pub const MIN_FUEL: u64 = 100_000_000;
    pub const MAX_FUEL: u64 = 200_000_000_000;

    pub fn with_fuel(fuel: u64) -> Result<Self, String> {
        if !(Self::MIN_FUEL..=Self::MAX_FUEL).contains(&fuel) {
            return Err(format!(
                "fuel per call runs from {} to {}, not {fuel}",
                Self::MIN_FUEL,
                Self::MAX_FUEL
            ));
        }
        Ok(Self { fuel, ..Self::default() })
    }
}

impl Budget {
    fn sandbox(self) -> guest_sandbox::Budget {
        guest_sandbox::Budget {
            mem_bytes: self.memory_bytes,
            fuel: self.fuel,
            epoch_deadline_ticks: 1 << 40,
            log_lines: 64,
            ..guest_sandbox::Budget::pure()
        }
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            fuel: 20_000_000_000,
            memory_bytes: 128 * 1024 * 1024,
            candidate_bytes: 16 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub domain: String,
    pub version: String,
    pub graph_format: String,
    pub admission: bool,
    pub causal_history: bool,
}

impl From<WitClaim> for Claim {
    fn from(claim: WitClaim) -> Self {
        Self {
            domain: claim.domain,
            version: claim.version,
            graph_format: claim.graph_format,
            admission: claim.admission,
            causal_history: false,
        }
    }
}

#[derive(Debug)]
pub enum LoadError {
    TooLarge(usize),
    Invalid(String),
    Describe(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(bytes) => write!(f, "component is {bytes} bytes, over {MAX_COMPONENT_BYTES}"),
            Self::Invalid(message) => write!(f, "not an authority-guest component: {message}"),
            Self::Describe(message) => write!(f, "describe failed: {message}"),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Admitted,
    Refused(String),
    Trapped(String),
}

impl Verdict {
    pub fn into_result(self) -> Result<(), String> {
        match self {
            Self::Admitted => Ok(()),
            Self::Refused(message) => Err(message),
            Self::Trapped(message) => Err(format!("authority guest trapped: {message}")),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub fuel: u64,
    pub peak_memory: usize,
    pub elapsed: Duration,
}

pub struct AuthorityComponent {
    engine: Engine,
    pre: AuthorityGuestPre<Guest<()>>,
    changes: Option<changes::Check>,
    claim: Claim,
    budget: Budget,
    component_bytes: usize,
}

impl AuthorityComponent {
    pub fn engine() -> wasmtime::Result<Engine> {
        let mut config = engine_config();
        config.consume_fuel(true);
        Engine::new(&config)
    }

    pub fn load(engine: &Engine, bytes: &[u8], budget: Budget) -> Result<Self, LoadError> {
        if bytes.len() > MAX_COMPONENT_BYTES {
            return Err(LoadError::TooLarge(bytes.len()));
        }
        let invalid = |error: wasmtime::Error| LoadError::Invalid(format!("{error:#}"));
        let component = guest_sandbox::compile(engine, bytes).map_err(invalid)?;
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Pure).map_err(invalid)?;
        guest_sandbox::link_log(&mut linker).map_err(invalid)?;
        let linked = linker.instantiate_pre(&component).map_err(invalid)?;
        let changes = changes::Check::of(&component, &linked).map_err(invalid)?;
        let pre = AuthorityGuestPre::new(linked).map_err(invalid)?;
        let mut loaded = Self {
            engine: engine.clone(),
            pre,
            changes,
            claim: Claim {
                domain: String::new(),
                version: String::new(),
                graph_format: String::new(),
                admission: false,
                causal_history: false,
            },
            budget,
            component_bytes: bytes.len(),
        };
        let (claim, _) = loaded
            .call(|guest, store| {
                let authority = guest.mere_script_domain_authority();
                store.run_on(|store| authority.call_describe(store))
            })
            .map_err(|error| LoadError::Describe(error.to_string()))?;
        loaded.claim = claim.into();
        loaded.claim.causal_history = component.get_export_index(None, "causal-history").is_some();
        Ok(loaded)
    }

    pub fn claim(&self) -> &Claim {
        &self.claim
    }

    pub fn budget(&self) -> Budget {
        self.budget
    }

    pub fn component_bytes(&self) -> usize {
        self.component_bytes
    }

    fn call<T>(
        &self,
        run: impl FnOnce(&AuthorityGuest, &mut GuestStore<()>) -> wasmtime::Result<T>,
    ) -> Result<(T, Metrics), wasmtime::Error> {
        let mut store =
            GuestStore::new(&self.engine, Floor::Pure, self.budget.sandbox(), Vec::new(), ())?;
        let started = Instant::now();
        let guest = store.run(|store| self.pre.instantiate_async(store))?;
        let outcome = run(&guest, &mut store);
        let metrics = Metrics {
            fuel: store.fuel_used(),
            peak_memory: store.peak_memory(),
            elapsed: started.elapsed(),
        };
        outcome.map(|value| (value, metrics))
    }

    fn verdict(&self, result: Result<(Result<(), String>, Metrics), wasmtime::Error>) -> (Verdict, Metrics) {
        match result {
            Ok((Ok(()), metrics)) => (Verdict::Admitted, metrics),
            Ok((Err(message), metrics)) => (Verdict::Refused(message), metrics),
            Err(trap) => (Verdict::Trapped(format!("{trap:#}")), Metrics::default()),
        }
    }

    pub fn validate_measured(&self, candidate: &[u8]) -> (Verdict, Metrics) {
        if candidate.len() > self.budget.candidate_bytes {
            return (
                Verdict::Trapped(format!(
                    "candidate is {} bytes, over the {} byte budget",
                    candidate.len(),
                    self.budget.candidate_bytes
                )),
                Metrics::default(),
            );
        }
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            store.run_on(|store| authority.call_validate(store, candidate))
        });
        self.verdict(result)
    }

    pub fn validate(&self, candidate: &[u8]) -> Verdict {
        self.validate_measured(candidate).0
    }

    pub fn admit_measured(&self, before: &[u8], after: &[u8]) -> (Verdict, Metrics) {
        if !self.claim.admission {
            return (Verdict::Admitted, Metrics::default());
        }
        if before.len().saturating_add(after.len()) > self.budget.candidate_bytes {
            return (
                Verdict::Trapped("transition is over the candidate budget".into()),
                Metrics::default(),
            );
        }
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            store.run_on(|store| authority.call_admit(store, before, after))
        });
        self.verdict(result)
    }

    pub fn admit(&self, before: &[u8], after: &[u8]) -> Verdict {
        self.admit_measured(before, after).0
    }

    pub fn validate_logged(&self, candidate: &[u8]) -> (Verdict, Vec<String>) {
        let mut logs = Vec::new();
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            let verdict = store.run_on(|store| authority.call_validate(store, candidate));
            logs = store.logs().to_vec();
            verdict
        });
        (self.verdict(result).0, logs)
    }
}
