use mere::profile::intern::TermId;
use rkyv::{Archive, Deserialize, Serialize};
use uuid::Uuid;

use crate::workspace::{self, ids};

use super::UuidAsBytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Archive, Serialize, Deserialize)]
#[rkyv(derive(Debug, PartialEq))]
pub enum NavigationTrigger {
    Unknown,
    LinkClick,
    Back,
    Forward,
    AddressBarEntry,
    PanePromotion,
    Programmatic,
    Redirect,
    ReopenSession,
    JumpAnchor,
    InPageSearchJump,
    ImportedHistory,
}

impl NavigationTrigger {
    pub fn contributes_to_forward_count(self) -> bool {
        !matches!(self, Self::Back)
    }

    pub fn class(self) -> TermId {
        match self {
            Self::Unknown => ids::TRIGGER_UNKNOWN,
            Self::LinkClick => ids::TRIGGER_LINK_CLICK,
            Self::Back => ids::TRIGGER_BACK,
            Self::Forward => ids::TRIGGER_FORWARD,
            Self::AddressBarEntry => ids::TRIGGER_ADDRESS_BAR_ENTRY,
            Self::PanePromotion => ids::TRIGGER_PANE_PROMOTION,
            Self::Programmatic => ids::TRIGGER_PROGRAMMATIC,
            Self::Redirect => ids::TRIGGER_REDIRECT,
            Self::ReopenSession => ids::TRIGGER_REOPEN_SESSION,
            Self::JumpAnchor => ids::TRIGGER_JUMP_ANCHOR,
            Self::InPageSearchJump => ids::TRIGGER_IN_PAGE_SEARCH_JUMP,
            Self::ImportedHistory => ids::TRIGGER_IMPORTED_HISTORY,
        }
    }

    pub fn iri(self) -> &'static str {
        workspace::iri(self.class())
    }

    pub fn from_iri(iri: &str) -> Option<Self> {
        let id = workspace::id(iri)?;
        Self::ALL.into_iter().find(|trigger| trigger.class() == id)
    }

    pub const ALL: [Self; 12] = [
        Self::Unknown,
        Self::LinkClick,
        Self::Back,
        Self::Forward,
        Self::AddressBarEntry,
        Self::PanePromotion,
        Self::Programmatic,
        Self::Redirect,
        Self::ReopenSession,
        Self::JumpAnchor,
        Self::InPageSearchJump,
        Self::ImportedHistory,
    ];
}

impl serde::Serialize for NavigationTrigger {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.iri())
    }
}

impl<'de> serde::Deserialize<'de> for NavigationTrigger {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stored = <std::borrow::Cow<'de, str> as serde::Deserialize>::deserialize(deserializer)?;
        if let Some(trigger) = Self::from_iri(&stored) {
            return Ok(trigger);
        }
        if !stored.contains(':') {
            return Err(crate::old_form::refuse(crate::old_form::TRIGGER_NAME));
        }
        Err(serde::de::Error::custom(format!(
            "unknown navigation trigger {stored}"
        )))
    }
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct Traversal {
    pub timestamp_ms: u64,
    pub trigger: NavigationTrigger,
    #[rkyv(with = UuidAsBytes)]
    pub id: Uuid,
    pub recorded_by: String,
    #[rkyv(with = UuidAsBytes)]
    pub browsing_session: Uuid,
}

impl Traversal {
    pub fn at(
        timestamp_ms: u64,
        trigger: NavigationTrigger,
        recorded_by: impl Into<String>,
        browsing_session: Uuid,
    ) -> Self {
        Self {
            timestamp_ms,
            trigger,
            id: fresh_id(),
            recorded_by: recorded_by.into(),
            browsing_session,
        }
    }
}

fn fresh_id() -> Uuid {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Uuid::new_v4()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let minted = mere::model::mint_local_statement_id();
        Uuid::new_v5(&Uuid::NAMESPACE_OID, minted.as_bytes())
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct EdgeMetrics {
    pub total_navigations: u64,
    pub forward_navigations: u64,
    pub backward_navigations: u64,
    pub last_navigated_at: Option<u64>,
}

impl EdgeMetrics {
    fn record(&mut self, traversal: &Traversal) {
        self.total_navigations = self.total_navigations.saturating_add(1);
        if traversal.trigger.contributes_to_forward_count() {
            self.forward_navigations = self.forward_navigations.saturating_add(1);
        } else {
            self.backward_navigations = self.backward_navigations.saturating_add(1);
        }
        self.last_navigated_at = Some(traversal.timestamp_ms);
    }
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct TraversalData {
    #[serde(default)]
    pub traversals: Vec<Traversal>,
    #[serde(default)]
    pub metrics: EdgeMetrics,
}

impl TraversalData {
    pub fn push(&mut self, traversal: Traversal) {
        self.metrics.record(&traversal);
        self.traversals.push(traversal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trigger_writes_its_class_iri_and_an_old_name_is_refused() {
        for trigger in NavigationTrigger::ALL {
            let wire = serde_json::to_value(trigger).unwrap();
            assert_eq!(wire, serde_json::json!(trigger.iri()));
            assert!(
                trigger
                    .iri()
                    .starts_with("https://mere.computer/ns/trigger#")
            );
            assert_eq!(
                serde_json::from_value::<NavigationTrigger>(wire).unwrap(),
                trigger
            );
            let bytes = postcard::to_allocvec(&trigger).unwrap();
            assert_eq!(
                postcard::from_bytes::<NavigationTrigger>(&bytes).unwrap(),
                trigger
            );
        }
        let link = NavigationTrigger::LinkClick;
        assert_eq!(link.iri(), "https://mere.computer/ns/trigger#link-click");
        let old = serde_json::from_str::<NavigationTrigger>("\"LinkClick\"").unwrap_err();
        assert!(
            old.to_string().contains(crate::old_form::TRIGGER_NAME),
            "{old}"
        );
        assert!(serde_json::from_str::<NavigationTrigger>("\"Teleport\"").is_err());
        let stranger = "\"https://mere.computer/ns/trigger#teleport\"";
        assert!(serde_json::from_str::<NavigationTrigger>(stranger).is_err());
    }
}
