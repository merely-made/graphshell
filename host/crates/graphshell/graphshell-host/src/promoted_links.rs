#[cfg(feature = "mere-host")]
use crate::mere_host::SelectedPersonaRef;
use kernel::graph::Graph;
use mere::model::PersistedSemanticStatement;
#[cfg(feature = "mere-host")]
use mere::model::author::Author;
use mere::model::frozen::{FrozenLink, FrozenLinkSource};
use mere::model::{GraphScope, NodeProperty};
use mere::model::{GraphStratum, SemanticStatement};
use scenograph::link::{LinkKey, LinkSource, LinkStratum};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const REVIEW_COMMENT: &str = "https://mere.computer/ns/rel#reviewComment";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteCorrelation {
    pub scope: (Uuid, String),
    pub operation: Uuid,
    pub attempt: u32,
}

impl WriteCorrelation {
    pub fn same_attempt(&self, other: &Self) -> bool {
        self.scope == other.scope
            && self.operation == other.operation
            && self.attempt == other.attempt
    }

    pub fn next_attempt(&self) -> Option<Self> {
        Some(Self {
            scope: self.scope.clone(),
            operation: self.operation,
            attempt: self.attempt.checked_add(1)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkDrift {
    pub status: String,
    pub added: Vec<String>,
    pub withdrawn: Vec<String>,
    pub changed: Vec<String>,
    pub missing: Vec<String>,
    pub reason: Option<String>,
}

impl LinkDrift {
    fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            status: "unavailable".into(),
            added: vec![],
            withdrawn: vec![],
            changed: vec![],
            missing: vec![],
            reason: Some(reason.into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromotedLinkInspection {
    pub owner: Uuid,
    pub frozen: FrozenLink,
    pub coverage: mere::model::coverage::CoverageNote,
    pub drift: LinkDrift,
    pub comments: Vec<NodeProperty>,
}

pub fn source(source: &LinkSource) -> Result<FrozenLinkSource, String> {
    serde_json::from_value(serde_json::to_value(source).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

pub fn resolve(graph: &Graph, key: &LinkKey) -> Result<(GraphStratum, Uuid, Uuid), String> {
    if *key != LinkKey::new(key.stratum, key.first.clone(), key.second.clone()) {
        return Err("Reopen the canonical source link before freezing".into());
    }
    let endpoint = |value: &str| -> Result<Uuid, String> {
        match key.stratum {
            LinkStratum::Surface => {
                let id = value
                    .parse::<Uuid>()
                    .map_err(|_| "Invalid Surface endpoint")?;
                if id.to_string() != value || graph.get_node_by_id(id).is_none() {
                    return Err("Surface endpoint is unavailable".into());
                }
                Ok(id)
            },
            LinkStratum::Resource => graph
                .resource_nodes()
                .find(|resource| resource.canonical_iri() == value)
                .map(|resource| resource.id())
                .ok_or_else(|| "Resource endpoint is unavailable".into()),
        }
    };
    Ok((
        match key.stratum {
            LinkStratum::Surface => GraphStratum::Surface,
            LinkStratum::Resource => GraphStratum::Resource,
        },
        endpoint(&key.first)?,
        endpoint(&key.second)?,
    ))
}

pub fn list(graph: &Graph) -> Vec<Uuid> {
    let mut owners: Vec<_> = graph
        .resource_nodes()
        .filter(|resource| graph.open_frozen_link(resource.id()).is_ok())
        .map(|resource| resource.id())
        .collect();
    owners.sort();
    owners
}

type Copies = BTreeMap<String, (String, String, PersistedSemanticStatement)>;
fn copies(frozen: &FrozenLink) -> Result<Copies, String> {
    let mut copies = BTreeMap::new();
    for edge in frozen.statements() {
        for claim in edge.retained_assertions() {
            if copies
                .insert(
                    claim.statement_id.clone(),
                    (
                        edge.from_node_id.clone(),
                        edge.to_node_id.clone(),
                        claim.clone(),
                    ),
                )
                .is_some()
            {
                return Err("The source repeats an assertion ID; comparison is unavailable".into());
            }
        }
    }
    Ok(copies)
}

pub fn inspect(
    graph: &Graph,
    owner: Uuid,
    current_source: &LinkSource,
) -> Result<PromotedLinkInspection, String> {
    let opened = graph.open_frozen_link(owner)?;
    let frozen = opened.link.clone();
    let coverage = opened.coverage;
    let source_now = source(current_source)?;
    let drift = if !coverage.limits.is_empty() || !frozen.coverage().limits.is_empty() {
        LinkDrift::unavailable("The referenced source material has incomplete coverage")
    } else if !same_owner(frozen.source(), &source_now) {
        LinkDrift::unavailable(
            "The current graph is a different source; load the original source to compare",
        )
    } else {
        match graph.read_link_snapshot(
            frozen.stratum(),
            frozen.first().id,
            frozen.second().id,
            source_now,
        ) {
            Ok(current) => compare(&frozen, &current),
            Err(_) => LinkDrift::unavailable(
                "The current source link is unavailable; its absence is not an empty reading",
            ),
        }
    };
    let comments = graph
        .resource_properties(owner)
        .into_iter()
        .filter(|property| property.predicate == REVIEW_COMMENT)
        .collect();
    Ok(PromotedLinkInspection {
        owner,
        frozen,
        coverage,
        drift,
        comments,
    })
}

fn same_owner(left: &FrozenLinkSource, right: &FrozenLinkSource) -> bool {
    match (left, right) {
        (
            FrozenLinkSource::Available { binding: left, .. },
            FrozenLinkSource::Available { binding: right, .. },
        ) => left == right,
        _ => false,
    }
}

pub fn compare(frozen: &FrozenLink, current: &FrozenLink) -> LinkDrift {
    let (before, after) = match (copies(frozen), copies(current)) {
        (Ok(before), Ok(after)) => (before, after),
        _ => {
            return LinkDrift::unavailable(
                "The source repeats an assertion ID; comparison is unavailable",
            );
        },
    };
    let mut drift = LinkDrift {
        status: "unchanged".into(),
        added: vec![],
        withdrawn: vec![],
        changed: vec![],
        missing: vec![],
        reason: None,
    };
    for (id, original) in &before {
        match after.get(id) {
            None => drift.missing.push(id.clone()),
            Some(now) => {
                let newly_withdrawn = original.2.withdrawn.is_none() && now.2.withdrawn.is_some();
                if newly_withdrawn {
                    drift.withdrawn.push(id.clone());
                }
                let mut metadata = now.clone();
                if newly_withdrawn {
                    metadata.2.withdrawn = original.2.withdrawn.clone();
                }
                if &metadata != original {
                    drift.changed.push(id.clone());
                }
            },
        }
    }
    drift.added = after
        .keys()
        .filter(|id| !before.contains_key(*id))
        .cloned()
        .collect();
    if !drift.added.is_empty()
        || !drift.withdrawn.is_empty()
        || !drift.changed.is_empty()
        || !drift.missing.is_empty()
    {
        drift.status = "changed".into();
    }
    drift
}

pub fn own_statement(actor: &str, claim: &SemanticStatement) -> bool {
    claim.provenance_iri.as_deref() == Some(actor)
        && matches!(claim.graph_scope, GraphScope::Default | GraphScope::User)
        && claim.basis.method.is_none()
}

#[cfg(feature = "mere-host")]
pub fn withdraw_policy(persona: &SelectedPersonaRef) -> cartography::canvas::WithdrawPolicy {
    let actor = Author::person(persona.persona.clone()).asserter_iri();
    Box::new(move |claim| own_statement(&actor, claim))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promoted_write_retry_keeps_source_and_operation_but_rejects_the_old_attempt() {
        let accepted = WriteCorrelation {
            scope: (Uuid::new_v4(), "mere://persona/fixture".into()),
            operation: Uuid::new_v4(),
            attempt: 0,
        };
        let retry = accepted.next_attempt().unwrap();
        assert_eq!(retry.scope, accepted.scope);
        assert_eq!(retry.operation, accepted.operation);
        assert_eq!(retry.attempt, accepted.attempt + 1);
        assert!(!accepted.same_attempt(&retry));

        let mut wrong_scope = retry.clone();
        wrong_scope.scope.1.push_str("/other");
        assert!(!retry.same_attempt(&wrong_scope));
        let mut wrong_operation = retry.clone();
        wrong_operation.operation = Uuid::new_v4();
        assert!(!retry.same_attempt(&wrong_operation));
        assert!(retry.same_attempt(&retry));
    }
}
