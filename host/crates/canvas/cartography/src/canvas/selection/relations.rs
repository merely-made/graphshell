use super::*;

impl Canvas {
    pub fn assert_selected_relation(&mut self, predicate: &str) -> bool {
        if self.selected.len() != 2 {
            return false;
        }
        let mut pair: Vec<NodeKey> = self.selected.iter().copied().collect();
        pair.sort_by_key(|k| self.graph.get_node(*k).map(|n| n.id));
        let asserter_iri = self.graph.write_author().asserter_iri();
        let _ = apply_graph_delta(
            &mut self.graph,
            GraphDelta::AssertRelation {
                asserter_iri,
                from: pair[0],
                to: pair[1],
                relation: RelationClaim::new(predicate, None),
            },
        );
        self.reconcile_derived();
        true
    }

    pub fn assert_relation_between_members(
        &mut self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        predicate: &str,
    ) -> bool {
        let Some(from) = self.graph.get_node_key_by_id(from_id) else {
            return false;
        };
        let Some(to) = self.graph.get_node_key_by_id(to_id) else {
            return false;
        };
        let asserter_iri = self.graph.write_author().asserter_iri();
        let _ = apply_graph_delta(
            &mut self.graph,
            GraphDelta::AssertRelation {
                asserter_iri,
                from,
                to,
                relation: RelationClaim::new(predicate, None),
            },
        );
        self.reconcile_derived();
        true
    }

    pub fn retract_selected_relation(&mut self) -> usize {
        let Some(policy) = self.withdraw_policy.take() else {
            return self
                .withdraw_selected_relation(Self::default_withdraw_policy)
                .withdrawn;
        };
        let done = self.withdraw_selected_relation(&*policy);
        self.withdraw_policy = Some(policy);
        done.withdrawn
    }

    pub fn set_withdraw_policy(&mut self, policy: Option<WithdrawPolicy>) {
        self.withdraw_policy = policy;
    }

    pub fn default_withdraw_policy(statement: &SemanticStatement) -> bool {
        matches!(
            statement.graph_scope,
            GraphScope::Default | GraphScope::User
        ) && statement.basis.method.is_none()
    }

    pub fn withdraw_selected_relation(
        &mut self,
        allow: impl Fn(&SemanticStatement) -> bool,
    ) -> Retraction {
        let mut done = Retraction::default();
        if self.selected.len() == 2 {
            let mut pair: Vec<NodeKey> = self.selected.iter().copied().collect();
            pair.sort_by_key(|k| self.graph.get_node(*k).map(|n| n.id));
            let semantic = RelationSelector::family(mere::profile::core::ids::FAMILY_SEMANTIC);
            for (from, to) in [(pair[0], pair[1]), (pair[1], pair[0])] {
                let part = self
                    .graph
                    .retract_relations_where(from, to, semantic.clone(), &allow);
                done.withdrawn += part.withdrawn;
                done.refused += part.refused;
            }
        }
        if done.withdrawn > 0 {
            self.reconcile_derived();
        }
        done
    }

    pub fn retract_relation_between_members(
        &mut self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        selector: RelationSelector,
    ) -> usize {
        let Some(from) = self.graph.get_node_key_by_id(from_id) else {
            return 0;
        };
        let Some(to) = self.graph.get_node_key_by_id(to_id) else {
            return 0;
        };
        let removed = retract_via_delta(&mut self.graph, from, to, selector);
        if removed > 0 {
            self.reconcile_derived();
        }
        removed
    }

    pub fn has_selected_edges(&self) -> bool {
        !self.selected_links.is_empty()
    }

    pub fn selected_link_pairs(&self) -> Vec<(uuid::Uuid, uuid::Uuid)> {
        self.selected_links
            .iter()
            .filter(|key| key.stratum == scenograph::link::LinkStratum::Surface)
            .filter_map(|key| {
                let a = key.first.parse::<uuid::Uuid>().ok()?;
                let b = key.second.parse::<uuid::Uuid>().ok()?;
                Some((a.min(b), a.max(b)))
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn visible_link_appearances(&self) -> Vec<crate::canvas::LinkAppearance> {
        crate::canvas::edge_cells::visible_link_appearances_with_assertion_hides(
            &self.graph,
            &self.view,
            &self.hidden_links,
            &self.hidden_edges,
            &self.hidden_assertions,
            |key| self.node_size(key),
        )
        .into_iter()
        .map(|segment| segment.appearance)
        .collect()
    }

    pub fn selected_link_keys(&self) -> Vec<scenograph::link::LinkKey> {
        let mut keys: Vec<_> = self.selected_links.iter().cloned().collect();
        keys.sort();
        keys
    }

    pub fn link_appearance_pair(
        &self,
        key: &scenograph::link::LinkKey,
    ) -> Option<(uuid::Uuid, uuid::Uuid)> {
        let pair = self
            .selected_link_appearances
            .get(key)
            .copied()
            .or_else(|| {
                crate::canvas::edge_cells::visible_link_appearances_with_assertion_hides(
                    &self.graph,
                    &self.view,
                    &self.hidden_links,
                    &self.hidden_edges,
                    &self.hidden_assertions,
                    |key| self.node_size(key),
                )
                .into_iter()
                .find(|segment| &segment.appearance.key == key)
                .map(|segment| {
                    (
                        segment.appearance.display_from,
                        segment.appearance.display_to,
                    )
                })
            })?;
        Some((
            self.graph.get_node(pair.0)?.id,
            self.graph.get_node(pair.1)?.id,
        ))
    }
}
