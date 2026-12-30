use super::changes::{Change, ChangeLog};
use super::*;

impl Graph {
    pub fn new() -> Self {
        Self {
            runtime_input_keys: std::array::from_fn(|_| GraphInputKey::new_source()),
            change_logs: std::array::from_fn(|_| ChangeLog::default().into()),
            inner: periplus::Graph::new(),
            surface_node_lifetimes: HashMap::new(),
            resources: mere::model::ResourceStore::new(),
            shown_resources: BTreeMap::new().into(),
            resource_surfaces: Default::default(),
            facets: periplus::FacetStore::new(),
            url_to_nodes: Default::default(),
            import_records: Vec::new().into(),
            fields: BTreeMap::new(),
            couplings: BTreeMap::new(),
            nav: SharedNavigationMemory::empty().into(),
            revision: 0,
            url_grouping_revision: 0,
            content_revision: 0,
            visit_revision: 0,
            current_session: 0,
            browsing_session: Default::default(),
            write_author: Author::user(),
            recorder: capture::Recorder::default(),
            pending_link_state: PendingLinkState::default(),
            pending_derivation_suppressed: pending_links::Suppression::default(),
            semantic_observation_revision: 0,
            appearance_admission_revision: 0,
            known_coverage: CoverageNote::default(),
            handle_index: Default::default(),
        }
    }

    pub fn set_recorder(&mut self, recorder: Option<DeltaRecorder>) {
        self.recorder.0 = recorder;
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.0.is_some()
    }

    pub fn write_author(&self) -> &Author {
        &self.write_author
    }

    pub fn write_as<R>(&mut self, author: Author, write: impl FnOnce(&mut Self) -> R) -> R {
        let previous = std::mem::replace(&mut self.write_author, author);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write(self)));
        self.write_author = previous;
        match result {
            Ok(value) => value,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    }

    pub fn set_current_session(&mut self, session: u64) {
        self.current_session = session;
    }

    pub fn current_session(&self) -> u64 {
        self.current_session
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn url_grouping_revision(&self) -> u64 {
        self.url_grouping_revision
    }

    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    pub fn visit_revision(&self) -> u64 {
        self.visit_revision
    }

    pub fn url_grouping_key(url: &str) -> &str {
        let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
        after_scheme
            .split(['/', '?', '#'])
            .next()
            .unwrap_or(after_scheme)
    }

    pub(super) fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.change_logs[0].forget();
        self.runtime_input_keys[0].advance();
    }

    pub(super) fn structure_changed(&mut self, changes: impl IntoIterator<Item = Change>) {
        self.revision = self.revision.wrapping_add(1);
        self.input_changed(0, changes);
    }

    fn input_changed(&mut self, input: usize, changes: impl IntoIterator<Item = Change>) {
        let before = self.runtime_input_keys[input].parts().1;
        self.change_logs[input].record(before, changes);
        self.runtime_input_keys[input].advance();
    }

    fn page_input_changed(&mut self, input: usize, page: Option<NodeKey>) {
        match page {
            Some(page) => self.input_changed(input, [Change::Page(page)]),
            None => {
                self.change_logs[input].forget();
                self.runtime_input_keys[input].advance();
            },
        }
    }

    pub(super) fn bump_url_grouping_revision(&mut self, page: NodeKey) {
        self.url_grouping_revision = self.url_grouping_revision.wrapping_add(1);
        self.page_input_changed(2, Some(page));
    }

    pub(crate) fn bump_content_revision(&mut self, page: NodeKey) {
        self.content_revision = self.content_revision.wrapping_add(1);
        self.page_input_changed(1, Some(page));
    }

    pub(crate) fn bump_visit_revision(&mut self, page: Option<NodeKey>) {
        self.visit_revision = self.visit_revision.wrapping_add(1);
        self.page_input_changed(3, page);
    }

    pub(super) fn visits_changed(&mut self, pages: Vec<NodeKey>) {
        self.visit_revision = self.visit_revision.wrapping_add(1);
        self.input_changed(3, pages.into_iter().map(Change::Page));
    }

    pub(super) fn note_description_change(&mut self, page: Option<NodeKey>) {
        self.page_input_changed(4, page);
    }

    pub(super) fn descriptions_changed(&mut self, pages: Vec<NodeKey>) {
        self.input_changed(4, pages.into_iter().map(Change::Page));
    }

    const NODE_NAMESPACE: Uuid = Uuid::from_u128(0x6D65_7265_4E4F_4445_6E61_6D65_7370_6163);

    pub fn node_namespace_id(url: &str) -> Uuid {
        Uuid::new_v5(&Self::NODE_NAMESPACE, url.as_bytes())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn add_node(&mut self, url: String, position: Point2D<f32>) -> NodeKey {
        self.add_node_with_id(Uuid::new_v4(), url, position)
    }

    pub(crate) fn add_node_with_id(
        &mut self,
        id: Uuid,
        url: String,
        position: Point2D<f32>,
    ) -> NodeKey {
        self.insert_node_if_missing(id, url, position).0
    }

    pub(crate) fn insert_node_if_missing(
        &mut self,
        id: Uuid,
        url: String,
        _position: Point2D<f32>,
    ) -> (NodeKey, bool) {
        let primary_address = address_from_url(&url);
        let mut container = periplus::Container::with_identity(id)
            .with_address_record(primary_address)
            .with_title(url.clone());
        container.media_type = detect_mime(&url, None);
        let (key, inserted) = self.insert_surface_node(Node {
            container,
            images: std::collections::BTreeMap::new(),
        });
        if inserted {
            self.set_node_last_visited_at_ms(key, Self::epoch_ms());
            self.add_url_mapping(&url, key);
            self.structure_changed([Change::Page(key)]);
            self.bump_content_revision(key);
        }
        (key, inserted)
    }

    pub(crate) fn remove_node(&mut self, key: NodeKey) -> bool {
        let pairs = self.pairs_of(key);
        if let Some(node) = self.inner.remove(key) {
            for address in &node.addresses {
                self.remove_url_mapping(address.as_url_str(), key);
            }
            let node_id = node.id;
            self.surface_node_lifetimes.remove(&node_id);
            if let Some(resource) = self.shown_resources.remove(&node_id) {
                self.unlink_shown_surface(resource, node_id);
            }
            self.remove_facets_for_node(node_id);
            let removed_id = node_id.to_string();
            let changes = |record: &ImportRecord| {
                record.memberships.is_empty()
                    || record.memberships.iter().any(|m| m.node_id == removed_id)
            };
            if self.import_records.iter().any(changes) {
                let records = &mut *self.import_records;
                for record in records.iter_mut() {
                    record
                        .memberships
                        .retain(|membership| membership.node_id != removed_id);
                }
                records.retain(|record| !record.memberships.is_empty());
            }
            let gone = pairs.into_iter().map(|(a, b)| Change::Pair(a, b));
            self.structure_changed(gone.chain([Change::Page(key), Change::Gone(node_id)]));
            self.bump_content_revision(key);
            true
        } else {
            false
        }
    }

    pub(crate) fn update_node_url(&mut self, key: NodeKey, new_url: String) -> Option<String> {
        let node = self.inner.node_mut(key)?;
        let old_url = node.primary_address().as_url_str().to_string();
        let host_changed = cached_host_from_url(&old_url) != cached_host_from_url(&new_url);
        let site_group_changed =
            Self::url_grouping_key(&old_url) != Self::url_grouping_key(&new_url);
        if host_changed {
            node.clear_image(crate::types::ImageRole::Favicon);
        }
        let new_primary_address = address_from_url(&new_url);
        if let Some(primary) = node.addresses.first_mut() {
            *primary = new_primary_address;
        }
        let url_changed = old_url != new_url;
        self.remove_url_mapping(&old_url, key);
        self.add_url_mapping(&new_url, key);
        if site_group_changed {
            self.bump_url_grouping_revision(key);
        }
        if url_changed {
            self.bump_content_revision(key);
        }
        Some(old_url)
    }

    pub(crate) fn ensure_surface_resource(&mut self, key: NodeKey) -> Option<Uuid> {
        self.shown_resource_id(key)
            .or_else(|| self.refresh_surface_resource(key))
    }

    pub(crate) fn refresh_surface_resource(&mut self, key: NodeKey) -> Option<Uuid> {
        let node = self.get_node(key)?;
        let surface_id = node.id;
        let resource = ResourceNode::new(node.primary_address().as_url_str());
        let resource_id = resource.id();
        if self.resource(resource_id).is_none() {
            let record = crate::persistence::PersistedResourceRecord {
                canonical_iri: resource.canonical_iri().to_string(),
                facets: Vec::new(),
            };
            if !self.set_resource_record(resource_id, Some(record.clone())) {
                return None;
            }
            self.record_delta(&CapturedDelta::ReplaySetResourceRecordById {
                resource_id: resource_id.to_string(),
                record: Some(record),
            });
        }
        if self.set_shown_resource(surface_id, Some(resource_id)) {
            self.record_delta(&CapturedDelta::ReplaySetShownResourceById {
                surface_id: surface_id.to_string(),
                resource_id: Some(resource_id.to_string()),
            });
        }
        Some(resource_id)
    }

    pub(crate) fn navigate_node(
        &mut self,
        key: NodeKey,
        url: &str,
        transition: NodeHistoryTransitionKind,
        at_ms: u64,
        last_session_visited: u64,
    ) -> Option<Uuid> {
        let id = self.inner.node(key)?.id;
        self.nav.record_visit(id, url, transition, at_ms);
        self.set_node_last_session_visited(key, last_session_visited);
        self.update_node_url(key, url.to_string());
        self.set_node_last_visited_at_ms(key, at_ms);
        Some(id)
    }

    pub(crate) fn branch_history(
        &mut self,
        child: NodeKey,
        parent: NodeKey,
    ) -> Option<(Uuid, Uuid)> {
        let child_id = self.inner.node(child)?.id;
        let parent_id = self.inner.node(parent)?.id;
        self.nav.spawn(child_id, parent_id);
        Some((child_id, parent_id))
    }

    pub(crate) fn node_history_back(&mut self, key: NodeKey, at_ms: u64) -> Option<String> {
        let id = self.inner.node(key)?.id;
        let url = self.nav.back(id, at_ms)?;
        self.land_history_step(key, &url, at_ms);
        Some(url)
    }

    pub(crate) fn node_history_forward(&mut self, key: NodeKey, at_ms: u64) -> Option<String> {
        let id = self.inner.node(key)?.id;
        let url = self.nav.forward(id, at_ms)?;
        self.land_history_step(key, &url, at_ms);
        Some(url)
    }

    pub(super) fn land_history_step(&mut self, key: NodeKey, url: &str, at_ms: u64) {
        self.update_node_url(key, url.to_string());
        self.set_node_last_visited_at_ms(key, at_ms);
    }

    pub fn node_can_back(&self, key: NodeKey) -> bool {
        self.inner
            .node(key)
            .is_some_and(|n| self.nav.can_back(n.id))
    }

    pub fn node_can_forward(&self, key: NodeKey) -> bool {
        self.inner
            .node(key)
            .is_some_and(|n| self.nav.can_forward(n.id))
    }

    pub fn node_history_projection(&self, key: NodeKey) -> NodeHistoryProjection {
        match self.inner.node(key) {
            Some(node) => self.nav.projection(node.id),
            None => NodeHistoryProjection {
                entries: Vec::new(),
                current_index: 0,
            },
        }
    }

    pub fn node_history_branch_projection(&self, key: NodeKey) -> NodeHistoryBranchProjection {
        self.inner
            .node(key)
            .map(|node| self.nav.branch_projection(node.id))
            .unwrap_or_default()
    }

    pub fn node_history_semantic_summary(&self, key: NodeKey) -> NodeHistorySemanticSummary {
        self.inner
            .node(key)
            .map(|node| self.nav.semantic_summary(node.id))
            .unwrap_or_default()
    }

    pub fn navigation(&self) -> &SharedNavigationMemory {
        &self.nav
    }

    pub(super) fn epoch_ms() -> u64 {
        crate::time::unix_epoch_millis()
    }
}
