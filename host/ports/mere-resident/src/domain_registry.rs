use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use ostiary::app_admission::AppId;
use personae::{PersonaId, ProfileId};

pub type ProfileLookup = Arc<dyn Fn(&ProfileId) -> Result<bool, String> + Send + Sync>;

pub type AdmissionBuilder =
    Arc<dyn Fn(Option<ProfileLookup>) -> crate::GraphAdmissionValidator + Send + Sync>;

pub const PENDING: &str = "pending: no authority installed";

#[derive(Clone)]
#[non_exhaustive]
pub struct GuestAuthority {
    pub component: [u8; 32],
    runtime: Option<Arc<crate::authority_guest::GuestRuntime>>,
    reason: Option<String>,
}

impl fmt::Debug for GuestAuthority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GuestAuthority")
            .field("component", &self.component)
            .field("installed", &self.runtime.is_some())
            .field("reason", &self.reason)
            .finish()
    }
}

impl PartialEq for GuestAuthority {
    fn eq(&self, other: &Self) -> bool {
        self.component == other.component
            && self.runtime.is_some() == other.runtime.is_some()
            && self.reason == other.reason
    }
}

impl Eq for GuestAuthority {}

impl GuestAuthority {
    pub fn new(component: [u8; 32]) -> Self {
        Self {
            component,
            runtime: None,
            reason: None,
        }
    }

    pub fn absent(component: [u8; 32], reason: impl Into<String>) -> Self {
        Self {
            component,
            runtime: None,
            reason: Some(reason.into()),
        }
    }

    pub fn installed(component: [u8; 32], runtime: Arc<crate::authority_guest::GuestRuntime>) -> Self {
        Self {
            component,
            runtime: Some(runtime),
            reason: None,
        }
    }

    pub fn runtime(&self) -> Option<&Arc<crate::authority_guest::GuestRuntime>> {
        self.runtime.as_ref()
    }
}

impl DeclaredAuthority {
    pub fn new(policy: impl Into<String>) -> Self {
        Self { policy: policy.into() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeclaredAuthority {
    pub policy: String,
}

#[derive(Clone)]
pub enum Authority {
    Graph {
        complete: crate::GraphValidator,
        admission: Option<AdmissionBuilder>,
    },
    Guest(GuestAuthority),
    Declared(DeclaredAuthority),
    KeptLog,
}

impl Authority {
    pub fn graph(complete: crate::GraphValidator) -> Self {
        Self::Graph {
            complete,
            admission: None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Graph { .. } => "graph",
            Self::Guest(_) => "guest",
            Self::Declared(_) => "declared",
            Self::KeptLog => "kept-log",
        }
    }

    pub(crate) fn validator(&self, domain: &str) -> crate::GraphValidator {
        match self {
            Self::Graph { complete, .. } => complete.clone(),
            Self::Guest(guest) => match &guest.runtime {
                Some(runtime) => runtime.validator(),
                None => pending(domain, guest.reason.as_deref()),
            },
            Self::Declared(_) => pending(domain, None),
            Self::KeptLog => {
                let message = format!("{domain} keeps a history, not a graph");
                Arc::new(move |_, _| Err(message.clone()))
            },
        }
    }

    pub(crate) fn judge(&self) -> Option<[u8; 32]> {
        match self {
            Self::Guest(guest) => guest.runtime.as_ref().map(|runtime| runtime.hash()),
            _ => None,
        }
    }

    pub(crate) fn admission(&self) -> Option<AdmissionBuilder> {
        match self {
            Self::Graph { admission, .. } => admission.clone(),
            Self::Guest(guest) => guest.runtime.as_ref().and_then(|runtime| runtime.admission()),
            Self::Declared(_) | Self::KeptLog => None,
        }
    }
}

fn pending(domain: &str, reason: Option<&str>) -> crate::GraphValidator {
    let message = match reason {
        Some(reason) => format!("{PENDING} for {domain} ({reason})"),
        None => format!("{PENDING} for {domain}"),
    };
    Arc::new(move |_, _| Err(message.clone()))
}

#[derive(Clone)]
pub struct DomainRegistration {
    pub domain: String,
    pub owner: AppId,
    pub version: &'static str,
    pub authority: Authority,
    vault: Option<uuid::Uuid>,
    causal_history: bool,
}

impl DomainRegistration {
    pub fn new(
        domain: impl Into<String>,
        owner: AppId,
        version: &'static str,
        authority: Authority,
    ) -> Self {
        Self {
            domain: domain.into(),
            owner,
            version,
            authority,
            vault: None,
            causal_history: false,
        }
    }
}

impl DomainRegistration {
    pub fn with_causal_history(mut self) -> Self {
        self.causal_history = true;
        self
    }

    pub fn causal_history(&self) -> bool { self.causal_history }

    pub fn with_vault(mut self, id: uuid::Uuid) -> Self {
        self.vault = Some(id);
        self
    }

    pub fn vault(&self) -> Option<uuid::Uuid> {
        self.vault
    }

    pub fn validate(&self, graph: &kernel::graph::Graph) -> Result<(), String> {
        (self.authority.validator(&self.domain))(None, graph)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unregistered {
    #[default]
    ServeGeneric,
    Refuse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    InvalidDomain(String),
    Duplicate(String),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDomain(domain) => write!(f, "invalid domain id {domain:?}"),
            Self::Duplicate(domain) => write!(f, "domain {domain} is registered twice"),
        }
    }
}

impl std::error::Error for RegistryError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainNotRegistered {
    pub domain: String,
    pub registered: Vec<String>,
}

pub const DOMAIN_NOT_REGISTERED: &str = "domain-not-registered";

impl fmt::Display for DomainNotRegistered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{DOMAIN_NOT_REGISTERED}: {} (registered: {})",
            self.domain,
            self.registered.join(", ")
        )
    }
}

impl std::error::Error for DomainNotRegistered {}

#[derive(Clone, Default)]
pub struct DomainRegistry {
    entries: BTreeMap<String, DomainRegistration>,
    reserved: BTreeSet<String>,
    unregistered: Unregistered,
}

impl DomainRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mere_defaults(persona: PersonaId) -> Self {
        Self::new()
            .reserve("divination")
            .reserve("music")
            .register(personal_facts_registration(persona))
            .and_then(|registry| registry.register(projects_registration()))
            .and_then(|registry| registry.register(notes_registration()))
            .expect("a fresh registry takes Mere's own domains")
    }

    pub fn resident_defaults(persona: PersonaId, store: &crate::authority_guest::GuestStore) -> Result<Self, RegistryError> {
        store
            .registrations()
            .into_iter()
            .try_fold(Self::mere_defaults(persona), |registry, registration| registry.register(registration))
    }

    pub fn register(mut self, registration: DomainRegistration) -> Result<Self, RegistryError> {
        if pandect::DomainId::new(registration.domain.as_str()).is_err() {
            return Err(RegistryError::InvalidDomain(registration.domain));
        }
        if self.entries.contains_key(&registration.domain) {
            return Err(RegistryError::Duplicate(registration.domain));
        }
        self.entries
            .insert(registration.domain.clone(), registration);
        Ok(self)
    }

    pub fn reserve(mut self, domain: impl Into<String>) -> Self {
        self.reserved.insert(domain.into());
        self
    }

    pub fn unregistered(mut self, policy: Unregistered) -> Self {
        self.unregistered = policy;
        self
    }

    pub fn get(&self, domain: &str) -> Option<&DomainRegistration> {
        self.entries.get(domain)
    }

    pub fn domains(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &DomainRegistration> {
        self.entries.values()
    }

    pub(crate) fn reserved(&self) -> &BTreeSet<String> {
        &self.reserved
    }

    pub(crate) fn policy(&self) -> Unregistered {
        self.unregistered
    }
}

#[derive(Clone)]
pub(crate) struct Installed {
    pub causal_history: bool,
    pub kept_log: bool,
    pub vault: Option<uuid::Uuid>,
    pub owner: Option<AppId>,
    pub version: &'static str,
    pub kind: &'static str,
    pub validator: crate::GraphValidator,
    pub judge: Option<[u8; 32]>,
    pub admission: Option<AdmissionBuilder>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisteredDomain {
    pub domain: String,
    pub owner: Option<String>,
    pub version: String,
    pub authority: String,
}

pub fn notes_registration() -> DomainRegistration {
    DomainRegistration::new("notes", AppId::new("knot-editor"), "1", Authority::KeptLog)
}

pub fn personal_facts_registration(persona: PersonaId) -> DomainRegistration {
    let persona = persona.as_uuid().to_string();
    let admission: AdmissionBuilder = Arc::new(|lookup| {
        Arc::new(move |before, after| {
            personal_facts::validate_new_profile_subjects(before, after, |id| match &lookup {
                Some(resolve) => resolve(id),
                None => Err("profile subjects require the resident vault authority".into()),
            })
        })
    });
    DomainRegistration::new(
        personal_facts::DOMAIN,
        AppId::new("mere"),
        "v1",
        Authority::Graph {
            complete: Arc::new(move |_, graph| personal_facts::validate_for_persona(graph, &persona)),
            admission: Some(admission),
        },
    )
}

pub fn projects_registration() -> DomainRegistration {
    DomainRegistration::new(
        mere_projects::DOMAIN,
        AppId::new("mere"),
        "v1",
        Authority::graph(Arc::new(|_, graph| mere_projects::validate(graph))),
    )
    .with_causal_history()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_and_declared_validators_refuse_every_candidate_as_pending() {
        let graph = kernel::graph::Graph::new();
        for authority in [
            Authority::Guest(GuestAuthority::new([1; 32])),
            Authority::Declared(DeclaredAuthority::new("p")),
        ] {
            let refusal = authority.validator("fixture")(None, &graph).unwrap_err();
            assert_eq!(refusal, format!("{PENDING} for fixture"));
            assert!(authority.admission().is_none());
        }
    }

    #[test]
    fn a_graph_authority_runs_its_own_check() {
        let authority = Authority::graph(Arc::new(|_, _| Err("no".into())));
        assert_eq!(authority.validator("d")(None, &kernel::graph::Graph::new()).unwrap_err(), "no");
    }
}
