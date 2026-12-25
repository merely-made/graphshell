use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use esp::embed::{
    EmbedError, EmbeddingProvider, LexicalEmbeddingProvider, SparseVector, VectorIndex,
};
use kernel::graph::NodeKey;

use super::Canvas;
pub(crate) use super::meaning_job::{MeaningJob, MeaningRequest, compute_meaning};
use super::meaning_lane::MeaningActor;
use super::physics_catalog::PhysicsKindSource;
use crate::signals::ClusterSet;

pub const LEXICAL_DIMENSIONS: usize = 512;

pub const DEFAULT_MEANING_SLICE: usize = 40_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeaningBackend {
    Lexical,
    ModelCpu,
    ModelGpu,
}

impl MeaningBackend {
    pub fn id(self) -> &'static str {
        match self {
            MeaningBackend::Lexical => "lexical",
            MeaningBackend::ModelCpu => "model-cpu",
            MeaningBackend::ModelGpu => "model-gpu",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeaningParams {
    pub top_k: usize,
    pub min_similarity: f32,
    pub resolution: f32,
}

impl MeaningParams {
    pub const LEXICAL: MeaningParams = MeaningParams {
        top_k: 4,
        min_similarity: 0.1,
        resolution: 1.0,
    };
    pub const MODEL: MeaningParams = MeaningParams {
        top_k: 16,
        min_similarity: 0.15,
        resolution: 1.0,
    };
}

#[derive(Clone, Debug)]
pub enum Embedded {
    Dense(Vec<Vec<f32>>),
    Sparse(Vec<SparseVector>),
}

impl Embedded {
    pub(crate) fn len(&self) -> usize {
        match self {
            Embedded::Dense(vectors) => vectors.len(),
            Embedded::Sparse(vectors) => vectors.len(),
        }
    }

    pub(crate) fn extend(&mut self, more: Embedded) -> Result<(), EmbedError> {
        match (self, more) {
            (Embedded::Dense(a), Embedded::Dense(b)) => a.extend(b),
            (Embedded::Sparse(a), Embedded::Sparse(b)) => a.extend(b),
            _ => {
                return Err(EmbedError::Backend(
                    "an engine returned dense and sparse vectors in one run".to_string(),
                ));
            },
        }
        Ok(())
    }
}

pub trait MeaningEngine: Send + Sync {
    fn backend(&self) -> MeaningBackend;

    fn params(&self) -> MeaningParams;

    fn embed(&self, texts: &[&str]) -> Result<Embedded, EmbedError>;

    fn index_pairs(
        &self,
        _index: &VectorIndex<NodeKey>,
        _params: MeaningParams,
    ) -> Option<Vec<(NodeKey, NodeKey, f32)>> {
        None
    }
}

pub struct LexicalMeaning {
    provider: LexicalEmbeddingProvider,
    params: MeaningParams,
}

impl LexicalMeaning {
    pub fn new() -> Self {
        Self {
            provider: LexicalEmbeddingProvider::new(LEXICAL_DIMENSIONS)
                .expect("a positive lexical dimension"),
            params: MeaningParams::LEXICAL,
        }
    }

    pub fn with_params(mut self, params: MeaningParams) -> Self {
        self.params = params;
        self
    }
}

impl Default for LexicalMeaning {
    fn default() -> Self {
        Self::new()
    }
}

impl MeaningEngine for LexicalMeaning {
    fn backend(&self) -> MeaningBackend {
        MeaningBackend::Lexical
    }

    fn params(&self) -> MeaningParams {
        self.params
    }

    fn embed(&self, texts: &[&str]) -> Result<Embedded, EmbedError> {
        Ok(Embedded::Sparse(
            texts
                .iter()
                .map(|text| self.provider.embed_sparse_one(text))
                .collect(),
        ))
    }
}

pub(crate) fn embed_prefixed(
    provider: &dyn EmbeddingProvider,
    prefix: &str,
    texts: &[&str],
) -> Result<Vec<Vec<f32>>, EmbedError> {
    if prefix.is_empty() {
        return provider.embed(texts);
    }
    let owned: Vec<String> = texts.iter().map(|text| format!("{prefix}{text}")).collect();
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    provider.embed(&refs)
}

pub struct ProviderMeaning {
    provider: Box<dyn EmbeddingProvider>,
    backend: MeaningBackend,
    params: MeaningParams,
    prefix: String,
}

impl ProviderMeaning {
    pub fn new(provider: Box<dyn EmbeddingProvider>, backend: MeaningBackend) -> Self {
        let params = match backend {
            MeaningBackend::Lexical => MeaningParams::LEXICAL,
            MeaningBackend::ModelCpu | MeaningBackend::ModelGpu => MeaningParams::MODEL,
        };
        Self {
            provider,
            backend,
            params,
            prefix: String::new(),
        }
    }

    pub fn with_params(mut self, params: MeaningParams) -> Self {
        self.params = params;
        self
    }

    pub fn with_prefix(mut self, prefix: &str) -> Self {
        self.prefix = prefix.to_string();
        self
    }
}

impl MeaningEngine for ProviderMeaning {
    fn backend(&self) -> MeaningBackend {
        self.backend
    }

    fn params(&self) -> MeaningParams {
        self.params
    }

    fn embed(&self, texts: &[&str]) -> Result<Embedded, EmbedError> {
        embed_prefixed(self.provider.as_ref(), &self.prefix, texts).map(Embedded::Dense)
    }
}

#[derive(Clone, Debug)]
pub struct MeaningSnapshot {
    pub content_revision: u64,
    pub generation: u64,
    pub backend: MeaningBackend,
    pub run: u64,
    pub steps: u32,
    pub pairs: Vec<(NodeKey, NodeKey, f32)>,
    pub clusters: ClusterSet,
    pub groups: Vec<(NodeKey, u32)>,
}

pub(crate) fn meaning_text(node: &kernel::graph::Node) -> &str {
    if node.title.is_empty() {
        node.url()
    } else {
        node.title.as_str()
    }
}

pub(crate) struct MeaningState {
    source_key: Option<kernel::graph::GraphInputKey>,
    pub(crate) engine: Arc<dyn MeaningEngine>,
    pub(crate) generation: u64,
    snapshot: Option<MeaningSnapshot>,
    pub(crate) runs: Arc<AtomicU64>,
    actor: Option<MeaningActor>,
    pending: Option<MeaningJob>,
    slice: Option<usize>,
    feeds_affinity: bool,
    failed: Option<(u64, u64, String)>,
    #[cfg(test)]
    pub(crate) built_from: Option<u64>,
}

impl Default for MeaningState {
    fn default() -> Self {
        Self {
            engine: Arc::new(LexicalMeaning::new()),
            source_key: None,
            generation: 0,
            snapshot: None,
            runs: Arc::new(AtomicU64::new(0)),
            actor: None,
            pending: None,
            slice: cfg!(target_arch = "wasm32").then_some(DEFAULT_MEANING_SLICE),
            feeds_affinity: false,
            failed: None,
            #[cfg(test)]
            built_from: None,
        }
    }
}

impl MeaningState {
    fn observe_content(&mut self, key: kernel::graph::GraphInputKey) {
        if self.source_key.is_some_and(|previous| previous != key) {
            self.forget_graph();
        }
        self.source_key = Some(key);
    }

    pub(crate) fn snapshot(&self) -> Option<&MeaningSnapshot> {
        self.snapshot.as_ref()
    }

    fn is_fresh(&self, tag: (u64, u64)) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| (s.content_revision, s.generation) == tag)
            || self
                .failed
                .as_ref()
                .is_some_and(|(revision, generation, _)| (*revision, *generation) == tag)
    }

    pub(crate) fn forget_graph(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("Meaning generation exhausted");
        self.source_key = None;
        self.snapshot = None;
        self.pending = None;
        self.failed = None;
    }
}

impl Canvas {
    pub fn set_meaning_engine(&mut self, engine: Arc<dyn MeaningEngine>) {
        self.meaning.engine = engine;
        self.meaning.generation += 1;
        self.meaning.pending = None;
        self.meaning.failed = None;
    }

    pub fn meaning_backend(&self) -> MeaningBackend {
        self.meaning.engine.backend()
    }

    pub fn meaning(&self) -> Option<&MeaningSnapshot> {
        self.meaning.snapshot.as_ref()
    }

    pub fn meaning_runs(&self) -> u64 {
        self.meaning.runs.load(Ordering::SeqCst)
    }

    pub fn meaning_error(&self) -> Option<&str> {
        self.meaning
            .failed
            .as_ref()
            .map(|(_, _, error)| error.as_str())
    }

    pub fn set_meaning_slice(&mut self, scores: Option<usize>) {
        self.meaning.slice = scores.map(|scores| scores.max(1));
    }

    pub fn meaning_slice(&self) -> Option<usize> {
        self.meaning.slice
    }

    pub fn meaning_pending(&self) -> bool {
        self.meaning.pending.is_some()
    }

    pub fn set_meaning_affinity(&mut self, on: bool) {
        if self.meaning.feeds_affinity == on {
            return;
        }
        self.meaning.feeds_affinity = on;
        if on {
            if let Some(pairs) = self.meaning.snapshot.as_ref().map(|s| s.pairs.clone()) {
                self.set_content_affinity(Some(pairs));
            }
        } else {
            self.set_content_affinity(None);
        }
    }

    pub fn meaning_affinity(&self) -> bool {
        self.meaning.feeds_affinity
    }

    pub(crate) fn wants_meaning(&self) -> bool {
        self.physics_reads(PhysicsKindSource::Meaning)
            || (self.meaning.feeds_affinity && self.cluster_by_affinity())
    }

    pub(crate) fn refresh_meaning(&mut self) -> bool {
        self.meaning.observe_content(self.graph.content_input_key());
        let tag = (self.graph.content_revision(), self.meaning.generation);
        if self.meaning.is_fresh(tag) {
            self.meaning.pending = None;
            return false;
        }
        if let Some(wake) = self.offthread_wake.clone() {
            if self
                .meaning
                .actor
                .as_ref()
                .is_some_and(|actor| actor.inflight() == Some(tag))
            {
                return false;
            }
            let request = MeaningRequest::from_graph(&self.graph, &self.meaning);
            self.meaning
                .actor
                .get_or_insert_with(|| MeaningActor::spawn(wake))
                .request(request);
            return false;
        }
        let Some(budget) = self.meaning.slice else {
            let request = MeaningRequest::from_graph(&self.graph, &self.meaning);
            return self.accept_meaning(tag, compute_meaning(request));
        };
        if self
            .meaning
            .pending
            .as_ref()
            .is_none_or(|job| job.tag() != tag)
        {
            let request = MeaningRequest::from_graph(&self.graph, &self.meaning);
            self.meaning.pending = Some(MeaningJob::start(request));
        }
        let finished = self
            .meaning
            .pending
            .as_mut()
            .and_then(|job| job.advance(Some(budget)));
        match finished {
            Some(result) => {
                self.meaning.pending = None;
                self.accept_meaning(tag, result)
            },
            None => false,
        }
    }

    pub(crate) fn sync_meaning(&mut self) {
        self.meaning.observe_content(self.graph.content_input_key());
        let mut landed = false;
        if let Some(update) = self.meaning.actor.as_mut().and_then(MeaningActor::drain) {
            let tag = (self.graph.content_revision(), self.meaning.generation);
            if (update.content_revision, update.generation) == tag {
                landed = self.accept_meaning(tag, update.result);
            }
        }
        if self.wants_meaning() {
            landed |= self.refresh_meaning();
        }
        if landed {
            self.apply_meaning();
        }
    }

    fn accept_meaning(
        &mut self,
        (revision, generation): (u64, u64),
        result: Result<MeaningSnapshot, EmbedError>,
    ) -> bool {
        match result {
            Ok(snapshot) => {
                let pairs = self.meaning.feeds_affinity.then(|| snapshot.pairs.clone());
                self.meaning.snapshot = Some(snapshot);
                self.meaning.failed = None;
                if let Some(pairs) = pairs {
                    self.set_content_affinity(Some(pairs));
                }
                true
            },
            Err(error) => {
                self.meaning.failed = Some((revision, generation, error.to_string()));
                false
            },
        }
    }

    fn apply_meaning(&mut self) {
        if self.physics_reads(PhysicsKindSource::Meaning) {
            self.rebuild_law_forces();
            self.settle_for_law();
        }
    }
}
