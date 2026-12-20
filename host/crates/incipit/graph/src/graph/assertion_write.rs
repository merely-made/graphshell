use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use uuid::Uuid;

use super::{
    EdgePayload, Graph, GraphStratum, NodeKey, PredicateDeclarationError, RelationKey,
    ResourceEdgeKey, ResourceNode, SemanticStatement, SemanticStatementSpec, StatementAssert,
};
use crate::time::unix_epoch_millis;
use crate::types::AssertionWithdrawal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementWriteError {
    MissingEndpoint,
    SurfaceContextRequired,
    Declaration(PredicateDeclarationError),
    HandleCollision(String),
    AmbiguousAssertion {
        predicate: String,
        statement_ids: Vec<String>,
    },
}

#[cfg(test)]
#[path = "assertion_write/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "assertion_write/migrated_handle_tests.rs"]
mod migrated_handle_tests;

impl std::fmt::Display for StatementWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingEndpoint => f.write_str("assertion endpoint is absent"),
            Self::SurfaceContextRequired => f.write_str("the predicate requires Surface endpoints"),
            Self::Declaration(error) => error.fmt(f),
            Self::HandleCollision(id) => {
                write!(f, "assertion handle {id:?} belongs to another claim")
            },
            Self::AmbiguousAssertion {
                predicate,
                statement_ids,
            } => write!(
                f,
                "predicate {predicate:?} requires an exact assertion handle among {statement_ids:?}"
            ),
        }
    }
}

impl std::error::Error for StatementWriteError {}

fn matches_spec(statement: &SemanticStatement, spec: &SemanticStatementSpec) -> bool {
    statement.withdrawn.is_none()
        && statement.predicate == spec.predicate
        && statement.graph_scope == spec.graph_scope
        && statement.provenance_iri == spec.provenance_iri
        && statement.basis.same_reason_as(&spec.basis)
}

impl Graph {
    pub(crate) fn held_statement_by_resource_ids(
        &self,
        from: Uuid,
        to: Uuid,
        spec: &SemanticStatementSpec,
    ) -> Result<Option<(RelationKey, String)>, StatementWriteError> {
        let mut matches = std::collections::BTreeMap::new();
        for (key, payload) in self
            .resource_relations_on_pair(from, to)
            .into_iter()
            .map(|(key, payload)| (RelationKey::Resource(key), payload))
            .chain(
                self.surface_edges_showing_pair(from, to)
                    .into_iter()
                    .map(|(key, payload)| (RelationKey::Surface(key), payload)),
            )
        {
            for statement in payload
                .assertions()
                .iter()
                .filter(|statement| matches_spec(statement, spec))
            {
                matches.insert(statement.statement_id.clone(), key);
            }
        }
        if matches.len() > 1 {
            return Err(StatementWriteError::AmbiguousAssertion {
                predicate: spec.predicate.clone(),
                statement_ids: matches.into_keys().collect(),
            });
        }
        Ok(matches.into_iter().next().map(|(id, key)| (key, id)))
    }

    pub fn try_assert_semantic_statement_by_resource_ids(
        &mut self,
        from: Uuid,
        to: Uuid,
        spec: SemanticStatementSpec,
    ) -> Result<(RelationKey, StatementAssert), StatementWriteError> {
        let mut spec = spec.normalized();
        if self.resource(from).is_none() || self.resource(to).is_none() {
            return Err(StatementWriteError::MissingEndpoint);
        }
        if spec.provenance_iri.is_none() {
            spec.provenance_iri = Some(self.write_author().asserter_iri());
        }
        if let Some((key, id)) = self.held_statement_by_resource_ids(from, to, &spec)? {
            let changed = self.update_assertion_metadata_if_requested(
                &id,
                spec.label,
                spec.asserted_at_ms,
                Some(spec.basis),
            );
            return Ok((
                key,
                StatementAssert {
                    statement_id: id,
                    changed,
                },
            ));
        }
        if self
            .effective_predicate_stratum(&spec.predicate)
            .map_err(StatementWriteError::Declaration)?
            != GraphStratum::Resource
        {
            return Err(StatementWriteError::SurfaceContextRequired);
        }
        let key = match self.find_resource_edge_key(from, to) {
            Some(key) => key,
            None => ResourceEdgeKey::from_raw(self.connect_resource(
                self.resources.key_of(&from).expect("held source"),
                self.resources.key_of(&to).expect("held target"),
                EdgePayload::new(),
            )),
        };
        let key = RelationKey::Resource(key);
        spec.asserted_at_ms.get_or_insert_with(unix_epoch_millis);
        let asserted = self
            .get_relation_mut(key)
            .expect("resource bucket")
            .assert_semantic_statement(spec);
        if asserted.changed {
            self.bump_revision();
            self.capture_statement_bucket(key);
        }
        Ok((key, asserted))
    }

    pub(crate) fn literal_statement_exists(&self, statement_id: &str) -> bool {
        self.resource_nodes().any(|resource| {
            self.resource_properties(resource.id())
                .iter()
                .any(|property| property.statement_id == statement_id)
        }) || self.nodes().any(|(key, _)| {
            self.legacy_node_properties(key)
                .into_iter()
                .flatten()
                .any(|property| property.statement_id == statement_id)
        })
    }

    fn prospective_resource_pair(&self, from: NodeKey, to: NodeKey) -> Option<(Uuid, Uuid)> {
        let identity = |key| {
            self.shown_resource_id(key).or_else(|| {
                self.get_node(key)
                    .map(|node| ResourceNode::new(node.url()).id())
            })
        };
        Some((identity(from)?, identity(to)?))
    }

    fn semantic_owner_matches_pair(&self, owner: RelationKey, from: NodeKey, to: NodeKey) -> bool {
        match owner {
            RelationKey::Surface(key) => self.inner.inner().edge_endpoints(key) == Some((from, to)),
            RelationKey::Resource(key) => {
                let actual = self
                    .resources
                    .inner()
                    .edge_endpoints(key.raw())
                    .map(|(a, b)| {
                        (
                            self.resources.node(a).unwrap().id(),
                            self.resources.node(b).unwrap().id(),
                        )
                    });
                actual == self.prospective_resource_pair(from, to)
            },
        }
    }

    fn new_statement_bucket(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        predicate: &str,
    ) -> Result<RelationKey, StatementWriteError> {
        if self.get_node(from).is_none() || self.get_node(to).is_none() {
            return Err(StatementWriteError::MissingEndpoint);
        }
        let stratum = self
            .effective_predicate_stratum(predicate)
            .map_err(StatementWriteError::Declaration)?;
        self.relation_bucket(from, to, stratum)
    }

    pub(crate) fn relation_bucket(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        stratum: GraphStratum,
    ) -> Result<RelationKey, StatementWriteError> {
        if self.get_node(from).is_none() || self.get_node(to).is_none() {
            return Err(StatementWriteError::MissingEndpoint);
        }
        match stratum {
            GraphStratum::Surface => Ok(RelationKey::Surface(
                self.find_edge_key(from, to)
                    .unwrap_or_else(|| self.connect_surface(from, to, EdgePayload::new())),
            )),
            GraphStratum::Resource => {
                let source_id = self
                    .ensure_surface_resource(from)
                    .ok_or(StatementWriteError::MissingEndpoint)?;
                let target_id = self
                    .ensure_surface_resource(to)
                    .ok_or(StatementWriteError::MissingEndpoint)?;
                let key = match self.find_resource_edge_key(source_id, target_id) {
                    Some(key) => key,
                    None => {
                        let source = self.resources.key_of(&source_id).expect("bound resource");
                        let target = self.resources.key_of(&target_id).expect("bound resource");
                        ResourceEdgeKey::from_raw(self.connect_resource(
                            source,
                            target,
                            EdgePayload::new(),
                        ))
                    },
                };
                Ok(RelationKey::Resource(key))
            },
        }
    }

    pub fn try_assert_semantic_statement(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        spec: SemanticStatementSpec,
    ) -> Result<(RelationKey, StatementAssert), StatementWriteError> {
        let spec = spec.normalized();
        self.try_assert_semantic_statement_with_clock(from, to, spec, true)
    }

    pub fn try_import_semantic_statement(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        spec: SemanticStatementSpec,
    ) -> Result<(RelationKey, StatementAssert), StatementWriteError> {
        let spec = spec.normalized();
        self.try_assert_semantic_statement_with_clock(from, to, spec, false)
    }

    fn try_assert_semantic_statement_with_clock(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        mut spec: SemanticStatementSpec,
        stamp_new: bool,
    ) -> Result<(RelationKey, StatementAssert), StatementWriteError> {
        if self.get_node(from).is_none() || self.get_node(to).is_none() {
            return Err(StatementWriteError::MissingEndpoint);
        }
        if spec.provenance_iri.is_none() {
            spec.provenance_iri = Some(self.write_author().asserter_iri());
        }
        if let Some(key) = self.held_statement_on_pair(from, to, &spec)? {
            let statement_id = self
                .get_relation(key)
                .expect("held bucket")
                .assertions()
                .iter()
                .find(|statement| matches_spec(statement, &spec))
                .expect("held statement")
                .statement_id
                .clone();
            let changed = self.update_assertion_metadata_if_requested(
                &statement_id,
                spec.label,
                spec.asserted_at_ms,
                Some(spec.basis),
            );
            return Ok((
                key,
                StatementAssert {
                    statement_id,
                    changed,
                },
            ));
        }
        if stamp_new {
            spec.asserted_at_ms.get_or_insert_with(unix_epoch_millis);
        }
        let key = self.new_statement_bucket(from, to, &spec.predicate)?;
        let outcome = self
            .get_relation_mut(key)
            .expect("assertion bucket")
            .assert_semantic_statement(spec);
        if outcome.changed {
            self.bump_revision();
            self.capture_statement_bucket(key);
        }
        Ok((key, outcome))
    }

    pub fn try_assert_persisted_semantic_statement(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        mut statement: SemanticStatement,
    ) -> Result<RelationKey, StatementWriteError> {
        statement.normalize_basis_compat();
        if self.get_node(from).is_none() || self.get_node(to).is_none() {
            return Err(StatementWriteError::MissingEndpoint);
        }
        if self.literal_statement_exists(&statement.statement_id) {
            return Err(StatementWriteError::HandleCollision(statement.statement_id));
        }
        if statement.provenance_iri.is_none() {
            statement.provenance_iri = Some(self.write_author().asserter_iri());
        }
        if let Some((owner, existing)) = self.find_semantic_statement(&statement.statement_id) {
            let pair_matches = match owner {
                RelationKey::Surface(key) => {
                    self.inner.inner().edge_endpoints(key) == Some((from, to))
                },
                RelationKey::Resource(key) => {
                    let actual = self
                        .resources
                        .inner()
                        .edge_endpoints(key.raw())
                        .map(|(a, b)| {
                            (
                                self.resources.node(a).unwrap().id(),
                                self.resources.node(b).unwrap().id(),
                            )
                        });
                    actual == self.prospective_resource_pair(from, to)
                },
            };
            if !pair_matches || !existing.same_claim_as(&statement) {
                return Err(StatementWriteError::HandleCollision(statement.statement_id));
            }
            if existing.withdrawn.is_some() {
                return Ok(owner);
            }
            let statement_id = statement.statement_id.clone();
            let existing_first = existing.first_asserted_ms;
            let existing_last = existing.asserted_at_ms;
            self.update_assertion_record(
                &statement_id,
                statement.label,
                statement.asserted_at_ms.or(existing_last),
                existing_first,
                statement.withdrawn.clone(),
                statement.basis,
            );
            return Ok(owner);
        }
        let key = self.new_statement_bucket(from, to, &statement.predicate)?;
        if self
            .get_relation_mut(key)
            .expect("assertion bucket")
            .push_persisted_semantic_statement(statement)
        {
            self.bump_revision();
            self.capture_statement_bucket(key);
        }
        Ok(key)
    }

    pub fn withdraw_semantic_assertion(
        &mut self,
        statement_id: &str,
        at_ms: Option<u64>,
        by: Option<String>,
    ) -> bool {
        let actor = by.or_else(|| Some(self.write_author().asserter_iri()));
        self.withdraw_semantic_assertion_record(
            statement_id,
            AssertionWithdrawal {
                at_ms: Some(at_ms.unwrap_or_else(unix_epoch_millis)),
                by: actor,
            },
        )
    }

    pub fn apply_imported_semantic_withdrawal(
        &mut self,
        statement_id: &str,
        at_ms: Option<u64>,
        by: Option<String>,
    ) -> bool {
        self.withdraw_semantic_assertion_record(statement_id, AssertionWithdrawal { at_ms, by })
    }

    pub fn apply_imported_semantic_withdrawal_for_pair(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        statement_id: &str,
        at_ms: Option<u64>,
        by: Option<String>,
    ) -> bool {
        let Some((owner, _)) = self.find_semantic_statement(statement_id) else {
            return false;
        };
        self.semantic_owner_matches_pair(owner, from, to)
            && self.apply_imported_semantic_withdrawal(statement_id, at_ms, by)
    }

    pub fn withdraw_semantic_assertion_for_pair(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        statement_id: &str,
    ) -> bool {
        let Some((owner, _)) = self.find_semantic_statement(statement_id) else {
            return false;
        };
        self.semantic_owner_matches_pair(owner, from, to)
            && self.withdraw_semantic_assertion(statement_id, None, None)
    }

    fn withdraw_semantic_assertion_record(
        &mut self,
        statement_id: &str,
        withdrawal: AssertionWithdrawal,
    ) -> bool {
        let owners = self.semantic_statement_owner_keys(statement_id);
        let mut changed_owners = Vec::new();
        for owner in owners {
            let Some(data) = self
                .get_relation_mut(owner)
                .map(|payload| &mut payload.assertions)
            else {
                continue;
            };
            let mut changed = false;
            for statement in data.statements.iter_mut().filter(|statement| {
                statement.statement_id == statement_id && statement.withdrawn.is_none()
            }) {
                statement.withdrawn = Some(withdrawal.clone());
                changed = true;
            }
            if changed {
                data.rebuild_compat();
                changed_owners.push(owner);
            }
        }
        if changed_owners.is_empty() {
            return false;
        }
        self.bump_revision();
        for owner in changed_owners {
            self.capture_statement_bucket(owner);
        }
        true
    }

    pub(crate) fn capture_statement_bucket(&self, key: RelationKey) {
        match key {
            RelationKey::Surface(key) => {
                if let Some((from, to)) = self.inner.inner().edge_endpoints(key) {
                    self.capture_semantic_pair(from, to);
                }
            },
            RelationKey::Resource(key) => {
                if let Some((from, to)) = self.resources.inner().edge_endpoints(key.raw()) {
                    self.capture_resource_pair(
                        self.resources.node(from).expect("resource endpoint").id(),
                        self.resources.node(to).expect("resource endpoint").id(),
                    );
                }
            },
        }
    }

    pub(crate) fn capture_resource_pair(&self, from: Uuid, to: Uuid) {
        self.record_delta(&self.resources.pair_delta(from, to).into());
    }

    pub fn find_assertion(&self, id: &str) -> Option<(RelationKey, &SemanticStatement)> {
        self.find_semantic_statement(id)
    }
    pub fn find_held_assertion(&self, id: &str) -> Option<(RelationKey, &SemanticStatement)> {
        self.find_held_semantic_statement(id)
    }
    pub fn try_assert_relation_statement(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        spec: SemanticStatementSpec,
    ) -> Result<(RelationKey, StatementAssert), StatementWriteError> {
        self.try_assert_semantic_statement(from, to, spec)
    }
    pub fn try_assert_persisted_relation_statement(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        statement: SemanticStatement,
    ) -> Result<RelationKey, StatementWriteError> {
        self.try_assert_persisted_semantic_statement(from, to, statement)
    }

    pub fn retract_assertion(&mut self, statement_id: &str) -> bool {
        self.withdraw_semantic_assertion(statement_id, None, None)
    }
}

#[path = "assertion_write/metadata.rs"]
mod metadata;

#[path = "assertion_write/lookup.rs"]
mod lookup;
