use std::collections::HashMap;
use std::hash::Hash;

use fieldbook::field::FieldId;
use numen::FieldProjection;

use crate::canvas::field_bridge::register_similarity_field_from_scores;
use esp::embed::VectorIndex;
use esp::embed::provider::EmbeddingProvider;
use esp::embed::search::{SearchError, SemanticSearch};

pub struct CanvasSearchSurface<K: Hash + Eq + Clone, P: EmbeddingProvider> {
    search: SemanticSearch<K, P>,
    positions: HashMap<K, (f32, f32)>,
    focus_query: Option<Vec<f32>>,
    sigma: f32,
}

impl<K: Hash + Eq + Clone, P: EmbeddingProvider> CanvasSearchSurface<K, P> {
    pub fn new(provider: P, sigma: f32) -> Self {
        Self {
            search: SemanticSearch::new(provider),
            positions: HashMap::new(),
            focus_query: None,
            sigma,
        }
    }

    pub fn from_search(search: SemanticSearch<K, P>, sigma: f32) -> Self {
        Self {
            search,
            positions: HashMap::new(),
            focus_query: None,
            sigma,
        }
    }

    pub fn ingest(&mut self, key: K, text: &str, position: (f32, f32)) -> Result<(), SearchError> {
        self.search.ingest(key.clone(), text)?;
        self.positions.insert(key, position);
        Ok(())
    }

    pub fn forget(&mut self, key: &K) {
        self.search.forget(key);
        self.positions.remove(key);
    }

    pub fn move_node(&mut self, key: K, position: (f32, f32)) {
        self.positions.insert(key, position);
    }

    pub fn set_focus_query(&mut self, query: &str) -> Result<(), SearchError> {
        let q = self.search.provider().embed_one(query)?;
        self.focus_query = Some(q);
        Ok(())
    }

    pub fn clear_focus(&mut self) {
        self.focus_query = None;
    }

    pub fn has_focus(&self) -> bool {
        self.focus_query.is_some()
    }

    pub fn search(&self, query: &str, k: usize) -> Result<Vec<(K, f32)>, SearchError>
    where
        K: Ord,
    {
        self.search.search(query, k)
    }

    pub fn search_focus(&self, k: usize) -> Result<Option<Vec<(K, f32)>>, SearchError>
    where
        K: Ord,
    {
        let Some(q) = &self.focus_query else {
            return Ok(None);
        };
        Ok(Some(self.search.nearest(q, k)?))
    }

    pub fn register_focus_field(
        &self,
        projection: &mut FieldProjection,
        name: &str,
    ) -> Option<FieldId> {
        let q = self.focus_query.as_deref()?;
        if self.positions.is_empty() {
            return None;
        }
        Some(register_similarity_field_from_scores(
            projection,
            name,
            self.search.scores(q),
            self.search.metric(),
            &self.positions,
            self.sigma,
        ))
    }

    pub fn len(&self) -> usize {
        self.search.len()
    }

    pub fn is_empty(&self) -> bool {
        self.search.is_empty()
    }

    pub fn focus_query(&self) -> Option<&[f32]> {
        self.focus_query.as_deref()
    }

    pub fn positions(&self) -> &HashMap<K, (f32, f32)> {
        &self.positions
    }

    pub fn set_sigma(&mut self, sigma: f32) {
        self.sigma = sigma;
    }

    pub fn index(&self) -> &VectorIndex<K> {
        self.search.index()
    }

    pub fn is_sparse(&self) -> bool {
        self.search.is_sparse()
    }

    pub fn sparse_index(&self) -> Option<&esp::embed::SparseIndex<K>> {
        self.search.sparse_index()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp::embed::{LexicalEmbeddingProvider, StubEmbeddingProvider};
    use numen::{FieldDef, FieldRegistry, eval_scalar};

    fn provider() -> StubEmbeddingProvider {
        StubEmbeddingProvider::new(64).unwrap()
    }

    #[test]
    fn new_surface_is_empty_no_focus() {
        let s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        assert!(s.is_empty());
        assert!(!s.has_focus());
        assert_eq!(s.len(), 0);
    }

    #[test]
    fn ingest_tracks_both_index_and_position() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "rust async", (100.0, 100.0)).unwrap();
        s.ingest(2, "python typing", (200.0, 200.0)).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s.positions().len(), 2);
        assert_eq!(s.positions().get(&1), Some(&(100.0, 100.0)));
    }

    #[test]
    fn forget_removes_from_both_index_and_positions() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        s.ingest(2, "beta", (10.0, 10.0)).unwrap();
        s.forget(&1);
        assert_eq!(s.len(), 1);
        assert!(!s.positions().contains_key(&1));
        assert!(s.positions().contains_key(&2));
    }

    #[test]
    fn move_node_updates_position_only() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        s.move_node(1, (500.0, 500.0));
        assert_eq!(s.positions().get(&1), Some(&(500.0, 500.0)));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn set_and_clear_focus_query() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        assert!(!s.has_focus());
        s.set_focus_query("alpha").unwrap();
        assert!(s.has_focus());
        assert!(s.focus_query().is_some());
        s.clear_focus();
        assert!(!s.has_focus());
        assert!(s.focus_query().is_none());
    }

    #[test]
    fn register_focus_field_without_query_returns_none() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        let mut projection = FieldProjection::new();
        let id = s.register_focus_field(&mut projection, "focus");
        assert!(id.is_none());
    }

    #[test]
    fn register_focus_field_without_nodes_returns_none() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.set_focus_query("alpha").unwrap();
        let mut projection = FieldProjection::new();
        let id = s.register_focus_field(&mut projection, "focus");
        assert!(id.is_none());
    }

    #[test]
    fn register_focus_field_emits_field_when_query_and_nodes_present() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (100.0, 100.0)).unwrap();
        s.ingest(2, "beta", (200.0, 200.0)).unwrap();
        s.set_focus_query("alpha").unwrap();

        let mut projection = FieldProjection::new();
        let id = s
            .register_focus_field(&mut projection, "focus_similarity")
            .expect("field registered");

        let registry = FieldRegistry::new();
        let field = match projection.registry.get(id) {
            Some(FieldDef::Scalar(f)) => f,
            _ => panic!("expected scalar field"),
        };
        let at_one = eval_scalar(field, &registry, 100.0, 100.0, 0.0);
        let at_two = eval_scalar(field, &registry, 200.0, 200.0, 0.0);
        assert!(at_one > at_two);
    }

    #[test]
    fn search_independent_of_focus_query() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        s.ingest(2, "beta", (10.0, 0.0)).unwrap();
        s.set_focus_query("gamma").unwrap();
        let result = s.search("alpha", 1).unwrap();
        assert_eq!(result[0].0, 1);
    }

    #[test]
    fn search_focus_returns_none_without_focus_set() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        let result = s.search_focus(5).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn search_focus_returns_top_k_when_focus_set() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 50.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        s.ingest(2, "beta", (10.0, 0.0)).unwrap();
        s.ingest(3, "gamma", (20.0, 0.0)).unwrap();
        s.set_focus_query("alpha").unwrap();
        let result = s.search_focus(2).unwrap().expect("focus set");
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].0, 1, "self-match top-1");
    }

    #[test]
    fn set_sigma_takes_effect_on_subsequent_field_registration() {
        let mut s = CanvasSearchSurface::<u32, _>::new(provider(), 10.0);
        s.ingest(1, "alpha", (0.0, 0.0)).unwrap();
        s.set_focus_query("alpha").unwrap();

        let mut tight = FieldProjection::new();
        s.register_focus_field(&mut tight, "f").unwrap();

        s.set_sigma(200.0);
        let mut wide = FieldProjection::new();
        s.register_focus_field(&mut wide, "f").unwrap();

        let registry = FieldRegistry::new();
        let tight_id = tight.registry.lookup("f").unwrap();
        let wide_id = wide.registry.lookup("f").unwrap();
        let FieldDef::Scalar(tight_f) = tight.registry.get(tight_id).unwrap() else {
            panic!()
        };
        let FieldDef::Scalar(wide_f) = wide.registry.get(wide_id).unwrap() else {
            panic!()
        };
        let tight_at_far = eval_scalar(tight_f, &registry, 100.0, 0.0, 0.0).abs();
        let wide_at_far = eval_scalar(wide_f, &registry, 100.0, 0.0, 0.0).abs();
        assert!(wide_at_far > tight_at_far);
    }

    #[test]
    fn sparse_provider_selects_the_sparse_store_and_index_stays_empty() {
        let mut s =
            CanvasSearchSurface::<u32, _>::new(LexicalEmbeddingProvider::new(64).unwrap(), 50.0);
        s.ingest(1, "rust async runtime", (0.0, 0.0)).unwrap();
        s.ingest(2, "italian dinner recipes", (100.0, 0.0)).unwrap();
        assert!(s.is_sparse());
        assert_eq!(s.sparse_index().unwrap().len(), 2);
        assert!(s.index().is_empty());
    }

    #[test]
    fn search_focus_works_with_a_sparse_provider() {
        let mut s =
            CanvasSearchSurface::<u32, _>::new(LexicalEmbeddingProvider::new(64).unwrap(), 50.0);
        s.ingest(1, "rust async runtime", (0.0, 0.0)).unwrap();
        s.ingest(2, "italian dinner recipes", (100.0, 0.0)).unwrap();
        s.set_focus_query("rust async").unwrap();
        let result = s.search_focus(1).unwrap().expect("focus set");
        assert_eq!(result[0].0, 1);
    }

    #[test]
    fn register_focus_field_works_with_a_sparse_provider() {
        let mut s =
            CanvasSearchSurface::<u32, _>::new(LexicalEmbeddingProvider::new(64).unwrap(), 50.0);
        s.ingest(1, "rust async runtime", (100.0, 100.0)).unwrap();
        s.ingest(2, "italian dinner recipes", (500.0, 500.0))
            .unwrap();
        s.set_focus_query("rust async runtime").unwrap();

        let mut projection = FieldProjection::new();
        let id = s
            .register_focus_field(&mut projection, "focus_similarity")
            .expect("field registered");
        let registry = FieldRegistry::new();
        let field = match projection.registry.get(id) {
            Some(FieldDef::Scalar(f)) => f,
            _ => panic!("expected scalar field"),
        };
        let at_one = eval_scalar(field, &registry, 100.0, 100.0, 0.0);
        let at_two = eval_scalar(field, &registry, 500.0, 500.0, 0.0);
        assert!(at_one > at_two);
        assert!(at_one > 0.5);
    }
}
