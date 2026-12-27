use std::path::Path;

use esp::embed::bert::Device;
use esp::embed::index_burn::{AFFINITY_GPU_MIN_ENTRIES, affinity_pairs_over_index};
use esp::embed::{EmbedError, EmbeddingProvider, VectorIndex};
use kernel::graph::NodeKey;

use super::PhysicsDevice;
use super::meaning::{Embedded, MeaningBackend, MeaningEngine, MeaningParams, embed_prefixed};
use super::meaning_model::MeaningModel;

pub fn check_meaning_device(device: &PhysicsDevice) -> Result<(), EmbedError> {
    let Some(features) = device.features() else {
        return Ok(());
    };
    if features.lacks_adapter_timestamps() {
        return Err(EmbedError::InvalidConfig(
            "the host's device lacks TIMESTAMP_QUERY, which its adapter offers; CubeCL times \
             kernels on the device whenever the adapter has it, so the model's first launch \
             would fail validation and never land. Boot the host device greedy \
             (netrender::TenantNeeds { greedy: true }; dynamics grammar plan, F31)"
                .to_string(),
        ));
    }
    Ok(())
}

pub fn host_meaning_device(device: &PhysicsDevice) -> Device {
    Device::new(device.client().device().clone())
}

pub struct DeviceMeaning {
    provider: Box<dyn EmbeddingProvider>,
    device: Device,
    params: MeaningParams,
    pair_threshold: usize,
    prefix: String,
}

impl DeviceMeaning {
    pub fn load(model_dir: impl AsRef<Path>, device: &PhysicsDevice) -> Result<Self, EmbedError> {
        check_meaning_device(device)?;
        Self::load_on(model_dir, host_meaning_device(device))
    }

    pub fn load_on(model_dir: impl AsRef<Path>, device: Device) -> Result<Self, EmbedError> {
        let provider = esp::embed::bert::load_wgpu(model_dir, device.clone())?;
        Ok(Self {
            provider,
            device,
            params: MeaningParams::MODEL,
            pair_threshold: AFFINITY_GPU_MIN_ENTRIES,
            prefix: String::new(),
        })
    }

    pub fn load_pinned(
        models: impl AsRef<Path>,
        device: &PhysicsDevice,
    ) -> Result<Self, EmbedError> {
        check_meaning_device(device)?;
        Self::load_model_on(MeaningModel::pinned(), models, host_meaning_device(device))
    }

    pub fn load_model_on(
        model: &MeaningModel,
        models: impl AsRef<Path>,
        device: Device,
    ) -> Result<Self, EmbedError> {
        let dir = model.check(models)?;
        let provider = esp::embed::bert::BertEmbeddingProvider::load(dir, device.clone())?
            .with_pooling(model.pooling()?);
        Ok(Self {
            provider: Box::new(provider),
            device,
            params: MeaningParams::MODEL,
            pair_threshold: AFFINITY_GPU_MIN_ENTRIES,
            prefix: model.prefix.clone(),
        })
    }

    pub fn with_pair_threshold(mut self, threshold: usize) -> Self {
        self.pair_threshold = threshold;
        self
    }

    pub fn with_params(mut self, params: MeaningParams) -> Self {
        self.params = params;
        self
    }

    pub fn device(&self) -> &Device {
        &self.device
    }
}

impl MeaningEngine for DeviceMeaning {
    fn backend(&self) -> MeaningBackend {
        MeaningBackend::ModelGpu
    }

    fn params(&self) -> MeaningParams {
        self.params
    }

    fn embed(&self, texts: &[&str]) -> Result<Embedded, EmbedError> {
        embed_prefixed(self.provider.as_ref(), &self.prefix, texts).map(Embedded::Dense)
    }

    fn index_pairs(
        &self,
        index: &VectorIndex<NodeKey>,
        params: MeaningParams,
    ) -> Option<Vec<(NodeKey, NodeKey, f32)>> {
        (index.len() >= self.pair_threshold).then(|| {
            affinity_pairs_over_index(index, params.top_k, params.min_similarity, &self.device)
        })
    }
}
