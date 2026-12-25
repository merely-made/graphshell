use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use authority_host::{
    AuthorityComponent, Budget, Changed, Facet, Shown, Statement, Verdict, Wanted,
};
use eidetic::pack::{SignedPack, WASM_COMPONENT};
use kernel::graph::Graph;
use mere_records::changes::{changes, find};
use ostiary::app_admission::AppId;
use personae::PersonaId;
use serde::{Deserialize, Serialize};

use crate::domain_registry::{AdmissionBuilder, Authority, DomainRegistration, GuestAuthority};

pub const POWER: &str = "power:domain-authority";
pub const STORE_DIR: &str = "authority-guests";
pub const MAX_PACK_BYTES: usize = 1024 * 1024;

pub fn component_hash(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn encode_candidate(graph: &Graph) -> Result<Vec<u8>, String> {
    authority_host::encode_graph_feed(graph)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuestStats {
    pub calls: u64,
    pub refused: u64,
    pub trapped: u64,
    pub encode: Duration,
    pub guest: Duration,
    pub max_encode: Duration,
    pub max_guest: Duration,
    pub max_fuel: u64,
    pub max_memory: usize,
    pub max_candidate: usize,
}

pub struct GuestRuntime {
    component: AuthorityComponent,
    domain: String,
    hash: [u8; 32],
    stats: Mutex<GuestStats>,
}

impl GuestRuntime {
    pub fn load(domain: &str, bytes: &[u8], expected: &[u8; 32], budget: Budget) -> Result<Self, ReviewError> {
        let hash = component_hash(bytes);
        if &hash != expected {
            return Err(ReviewError::Component("component does not match the pinned hash".into()));
        }
        let engine = shared_engine().map_err(|error| ReviewError::Component(error.to_string()))?;
        let component = AuthorityComponent::load(&engine, bytes, budget)
            .map_err(|error| ReviewError::Component(error.to_string()))?;
        let claim = component.claim();
        if claim.domain != domain {
            return Err(ReviewError::Claim(format!(
                "the guest claims domain {:?}, not {domain:?}",
                claim.domain
            )));
        }
        if claim.graph_format != authority_host::GRAPH_SNAPSHOT_AND_FACETS {
            return Err(ReviewError::Claim(format!(
                "the guest reads format {:?}; this resident encodes {}",
                claim.graph_format,
                authority_host::GRAPH_SNAPSHOT_AND_FACETS
            )));
        }
        Ok(Self {
            component,
            domain: domain.to_owned(),
            hash,
            stats: Mutex::new(GuestStats::default()),
        })
    }

    pub fn domain(&self) -> &str {
        &self.domain
    }

    pub fn hash(&self) -> [u8; 32] {
        self.hash
    }

    pub fn budget(&self) -> Budget {
        self.component.budget()
    }

    pub fn claim(&self) -> &authority_host::Claim {
        self.component.claim()
    }

    pub fn component_bytes(&self) -> usize {
        self.component.component_bytes()
    }

    pub fn stats(&self) -> GuestStats {
        *self.stats.lock().expect("guest stats")
    }

    fn record(&self, encode: Duration, candidate: usize, verdict: &Verdict, metrics: authority_host::Metrics) {
        let mut stats = self.stats.lock().expect("guest stats");
        stats.calls += 1;
        match verdict {
            Verdict::Admitted => {},
            Verdict::Refused(_) => stats.refused += 1,
            Verdict::Trapped(_) => stats.trapped += 1,
        }
        stats.encode += encode;
        stats.guest += metrics.elapsed;
        stats.max_encode = stats.max_encode.max(encode);
        stats.max_guest = stats.max_guest.max(metrics.elapsed);
        stats.max_fuel = stats.max_fuel.max(metrics.fuel);
        stats.max_memory = stats.max_memory.max(metrics.peak_memory);
        stats.max_candidate = stats.max_candidate.max(candidate);
    }

    /// Judges a graph made from another that was accepted. A guest that can
    /// is asked about what differs, unless the graph has more in it than
    /// resources: a page is in no change that it is shown.
    pub fn validate_from(&self, from: Option<&Graph>, graph: &Graph) -> Result<(), String> {
        if !self.component.checks_changes() || !only_resources(graph) {
            return self.validate(graph);
        }
        let started = Instant::now();
        let changed: Vec<_> = changes(from, graph).into_iter().map(changed_of).collect();
        let encode = started.elapsed();
        let find = |asked: &[Wanted]| {
            let asked: Vec<_> = asked.iter().map(wanted_of).collect();
            Ok(find(graph, &asked).into_iter().map(shown_of).collect())
        };
        let checked = self.component.check_changes(&changed, find);
        let (verdict, metrics) = checked.expect("a guest that checks changes");
        self.record(encode, 0, &verdict, metrics);
        verdict.into_result()
    }

    pub fn validate(&self, graph: &Graph) -> Result<(), String> {
        let started = Instant::now();
        let bytes = encode_candidate(graph)?;
        let encode = started.elapsed();
        let (verdict, metrics) = self.component.validate_measured(&bytes);
        self.record(encode, bytes.len(), &verdict, metrics);
        verdict.into_result()
    }

    pub fn admit(&self, before: &Graph, after: &Graph) -> Result<(), String> {
        if !self.component.claim().admission {
            return Ok(());
        }
        let started = Instant::now();
        let (before, after) = (encode_candidate(before)?, encode_candidate(after)?);
        let encode = started.elapsed();
        let (verdict, metrics) = self.component.admit_measured(&before, &after);
        self.record(encode, before.len() + after.len(), &verdict, metrics);
        verdict.into_result()
    }

    pub(crate) fn validator(self: &Arc<Self>) -> crate::GraphValidator {
        let runtime = self.clone();
        Arc::new(move |from, graph| runtime.validate_from(from, graph))
    }

    pub(crate) fn admission(self: &Arc<Self>) -> Option<AdmissionBuilder> {
        if !self.component.claim().admission {
            return None;
        }
        let runtime = self.clone();
        Some(Arc::new(move |_profiles| {
            let runtime = runtime.clone();
            Arc::new(move |before, after| runtime.admit(before, after))
        }))
    }
}

fn only_resources(graph: &Graph) -> bool {
    graph.node_count() == 0
        && graph.fields().next().is_none()
        && graph.couplings().next().is_none()
        && graph.import_records().is_empty()
}

fn shown_of(shown: mere_records::changes::Shown) -> Shown {
    let facets = shown.record.facets.into_iter();
    let statements = shown.statements.into_iter();
    Shown {
        iri: shown.record.canonical_iri,
        facets: facets
            .map(|facet| Facet { name: facet.facet, value_json: facet.value_json })
            .collect(),
        statements: statements
            .map(|one| Statement { id: one.id, predicate: one.predicate, to: one.to })
            .collect(),
    }
}

fn changed_of(changed: mere_records::changes::Changed) -> Changed {
    Changed {
        iri: changed.iri,
        was: changed.was.map(shown_of),
        is: changed.is.map(shown_of),
    }
}

fn wanted_of(wanted: &Wanted) -> mere_records::changes::Wanted {
    match wanted {
        Wanted::One(iri) => mere_records::changes::Wanted::One(iri.clone()),
        Wanted::Under(iri) => mere_records::changes::Wanted::Under(iri.clone()),
    }
}

fn shared_engine() -> authority_host::wasmtime::Result<authority_host::wasmtime::Engine> {
    static ENGINE: OnceLock<authority_host::wasmtime::Engine> = OnceLock::new();
    if let Some(engine) = ENGINE.get() {
        return Ok(engine.clone());
    }
    let engine = AuthorityComponent::engine()?;
    Ok(ENGINE.get_or_init(|| engine).clone())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewError {
    Pack(String),
    Scope(String),
    Component(String),
    Claim(String),
    AuthorMismatch { domain: String, bound: String, offered: String },
    Store(String),
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pack(message) => write!(f, "authority pack: {message}"),
            Self::Scope(message) => write!(f, "authority pack asks for more than {POWER}: {message}"),
            Self::Component(message) => write!(f, "authority component: {message}"),
            Self::Claim(message) => write!(f, "authority claim: {message}"),
            Self::AuthorMismatch { domain, bound, offered } => write!(
                f,
                "domain {domain} is bound to author {bound}; the pack is signed by {offered}"
            ),
            Self::Store(message) => write!(f, "authority store: {message}"),
        }
    }
}

impl std::error::Error for ReviewError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub domain: String,
    pub author: String,
    pub component: String,
    pub version: String,
    pub owner: String,
    #[serde(default)]
    pub revoked: bool,
    #[serde(default)]
    pub causal_history: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinAgreement {
    Agree,
    ComponentDiffers,
    AuthorDiffers,
}

impl Pin {
    pub fn budget(&self) -> Result<Budget, ReviewError> {
        self.fuel.map_or(Ok(Budget::default()), |fuel| Budget::with_fuel(fuel).map_err(ReviewError::Store))
    }

    pub fn compare(&self, other: &Pin) -> PinAgreement {
        if self.author != other.author {
            PinAgreement::AuthorDiffers
        } else if self.component != other.component {
            PinAgreement::ComponentDiffers
        } else {
            PinAgreement::Agree
        }
    }
}

pub struct AuthorityReview {
    pub domain: String,
    pub version: String,
    pub graph_format: String,
    pub admission: bool,
    pub causal_history: bool,
    pub author: String,
    pub pack_name: String,
    pub pack_hash: String,
    pub component: [u8; 32],
    pub component_bytes: usize,
    pack_bytes: Vec<u8>,
    component_data: Vec<u8>,
}

fn open_pack(pack_bytes: &[u8]) -> Result<SignedPack, ReviewError> {
    if pack_bytes.len() > MAX_PACK_BYTES {
        return Err(ReviewError::Pack("size limit exceeded".into()));
    }
    SignedPack::open(pack_bytes).map_err(|error| ReviewError::Pack(error.to_string()))
}

fn verify_inventory(pack: &SignedPack, component: &[u8]) -> Result<(), ReviewError> {
    let scopes = &pack.header.scopes;
    if scopes.len() != 1 || scopes[0] != POWER {
        return Err(ReviewError::Scope(format!("asked for {scopes:?}")));
    }
    let parts = &pack.header.parts;
    if component.len() > authority_host::MAX_COMPONENT_BYTES
        || parts.len() != 1
        || parts[0].role != WASM_COMPONENT
        || !parts[0].holds(component)
    {
        return Err(ReviewError::Pack("component inventory, address or size mismatch".into()));
    }
    Ok(())
}

impl AuthorityReview {
    pub fn prepare(pack_bytes: &[u8], pack_hash: &str, component: &[u8]) -> Result<Self, ReviewError> {
        let pack = open_pack(pack_bytes)?;
        if pack.address.to_hex() != pack_hash {
            return Err(ReviewError::Pack("address mismatch".into()));
        }
        verify_inventory(&pack, component)?;
        let hash = component_hash(component);
        let claim = {
            let engine = shared_engine().map_err(|error| ReviewError::Component(error.to_string()))?;
            AuthorityComponent::load(&engine, component, Budget::default())
                .map_err(|error| ReviewError::Component(error.to_string()))?
                .claim()
                .clone()
        };
        if pandect::DomainId::new(claim.domain.as_str()).is_err() {
            return Err(ReviewError::Claim(format!("{:?} is not a domain id", claim.domain)));
        }
        GuestRuntime::load(&claim.domain, component, &hash, Budget::default())?;
        Ok(Self {
            domain: claim.domain,
            version: claim.version,
            graph_format: claim.graph_format,
            admission: claim.admission,
            causal_history: claim.causal_history,
            author: pack.signer_hex(),
            pack_name: pack.label().to_owned(),
            pack_hash: pack_hash.to_owned(),
            component: hash,
            component_bytes: component.len(),
            pack_bytes: pack_bytes.to_vec(),
            component_data: component.to_vec(),
        })
    }

    pub fn approve(self, store: &GuestStore, owner: AppId, rebind: bool) -> Result<Pin, ReviewError> {
        if let Some(bound) = store.pin(&self.domain) {
            if bound.author != self.author && !rebind {
                return Err(ReviewError::AuthorMismatch {
                    domain: self.domain,
                    bound: bound.author,
                    offered: self.author,
                });
            }
        }
        let pin = Pin {
            domain: self.domain.clone(),
            author: self.author.clone(),
            component: hex(&self.component),
            version: self.version.clone(),
            owner: owner.as_str().to_owned(),
            revoked: false,
            causal_history: self.causal_history,
            fuel: store.pin(&self.domain).and_then(|bound| bound.fuel),
        };
        let dir = store.domain_dir(&self.domain);
        let io = |error: std::io::Error| ReviewError::Store(error.to_string());
        std::fs::create_dir_all(&dir).map_err(io)?;
        write_atomic(&dir.join("component.wasm"), &self.component_data).map_err(io)?;
        write_atomic(&dir.join("pack.cbor"), &self.pack_bytes).map_err(io)?;
        write_atomic(&dir.join("pin.json"), &serde_json::to_vec_pretty(&pin).expect("pin encodes")).map_err(io)?;
        Ok(pin)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let staged = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&staged, bytes)?;
    std::fs::rename(&staged, path)
}

#[derive(Clone, Debug)]
pub struct GuestStore {
    dir: PathBuf,
}

fn intern(text: &str) -> &'static str {
    static SET: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let mut set = SET.get_or_init(Default::default).lock().expect("interner");
    if let Some(existing) = set.get(text) {
        return *existing;
    }
    let leaked: &'static str = Box::leak(text.to_owned().into_boxed_str());
    set.insert(leaked);
    leaked
}

impl GuestStore {
    pub fn at(shared_root: &Path, persona: PersonaId) -> Self {
        Self {
            dir: shared_root.join(STORE_DIR).join(persona.as_uuid().to_string()),
        }
    }

    fn domain_dir(&self, domain: &str) -> PathBuf {
        self.dir.join(domain)
    }

    pub fn pin(&self, domain: &str) -> Option<Pin> {
        let bytes = std::fs::read(self.domain_dir(domain).join("pin.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn pins(&self) -> Vec<Pin> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut pins: Vec<Pin> = entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| self.pin(&entry.file_name().to_string_lossy()))
            .collect();
        pins.sort_by(|a, b| a.domain.cmp(&b.domain));
        pins
    }

    pub fn revoke(&self, domain: &str) -> Result<(), ReviewError> {
        let mut pin = self
            .pin(domain)
            .ok_or_else(|| ReviewError::Store(format!("no guest is approved for {domain}")))?;
        pin.revoked = true;
        let dir = self.domain_dir(domain);
        let io = |error: std::io::Error| ReviewError::Store(error.to_string());
        write_atomic(&dir.join("pin.json"), &serde_json::to_vec_pretty(&pin).expect("pin encodes")).map_err(io)?;
        for file in ["component.wasm", "pack.cbor"] {
            match std::fs::remove_file(dir.join(file)) {
                Ok(()) => {},
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
                Err(error) => return Err(io(error)),
            }
        }
        Ok(())
    }

    pub fn set_fuel(&self, domain: &str, fuel: Option<u64>) -> Result<Pin, ReviewError> {
        let mut pin = self
            .pin(domain)
            .ok_or_else(|| ReviewError::Store(format!("no guest is approved for {domain}")))?;
        pin.fuel = fuel;
        pin.budget()?;
        let path = self.domain_dir(domain).join("pin.json");
        write_atomic(&path, &serde_json::to_vec_pretty(&pin).expect("pin encodes"))
            .map_err(|error| ReviewError::Store(error.to_string()))?;
        Ok(pin)
    }

    fn load(&self, pin: &Pin) -> Result<Arc<GuestRuntime>, ReviewError> {
        if pin.revoked {
            return Err(ReviewError::Component("revoked by the owner".into()));
        }
        let dir = self.domain_dir(&pin.domain);
        let read = |name: &str| {
            std::fs::read(dir.join(name)).map_err(|error| ReviewError::Component(format!("{name}: {error}")))
        };
        let (pack_bytes, component) = (read("pack.cbor")?, read("component.wasm")?);
        let pack = open_pack(&pack_bytes)?;
        if pack.signer_hex() != pin.author {
            return Err(ReviewError::AuthorMismatch {
                domain: pin.domain.clone(),
                bound: pin.author.clone(),
                offered: pack.signer_hex(),
            });
        }
        verify_inventory(&pack, &component)?;
        let mut expected = [0u8; 32];
        for (index, byte) in expected.iter_mut().enumerate() {
            let digits = pin.component.get(2 * index..2 * index + 2).unwrap_or("zz");
            *byte = u8::from_str_radix(digits, 16)
                .map_err(|_| ReviewError::Component("the pinned hash is not 32 bytes of hex".into()))?;
        }
        let runtime = GuestRuntime::load(&pin.domain, &component, &expected, pin.budget()?)?;
        if runtime.claim().causal_history != pin.causal_history {
            return Err(ReviewError::Claim("storage claim differs from the reviewed pin".into()));
        }
        Ok(Arc::new(runtime))
    }

    pub fn registrations(&self) -> Vec<DomainRegistration> {
        self.pins()
            .into_iter()
            .map(|pin| {
                let mut pinned = [0u8; 32];
                for (index, byte) in pinned.iter_mut().enumerate() {
                    *byte = pin
                        .component
                        .get(2 * index..2 * index + 2)
                        .and_then(|digits| u8::from_str_radix(digits, 16).ok())
                        .unwrap_or_default();
                }
                let authority = match self.load(&pin) {
                    Ok(runtime) => GuestAuthority::installed(pinned, runtime),
                    Err(error) => GuestAuthority::absent(pinned, error.to_string()),
                };
                let registration = DomainRegistration::new(
                    pin.domain.clone(),
                    AppId::new(pin.owner.as_str()),
                    intern(&pin.version),
                    Authority::Guest(authority),
                );
                if pin.causal_history { registration.with_causal_history() } else { registration }
            })
            .collect()
    }
}
