use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use esp::embed::EmbedError;
use esp::embed::bert::Pooling;
use serde::Deserialize;

use super::meaning::{MeaningBackend, ProviderMeaning};

const MANIFEST: &str = esp::embed::MEANING_MODEL_MANIFEST;

#[derive(Debug, Deserialize)]
struct Manifest {
    schema: String,
    model: MeaningModel,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelArtifact {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub git_blob: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ModelArtifacts {
    pub config: ModelArtifact,
    pub tokenizer: ModelArtifact,
    pub weights: ModelArtifact,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MeaningModel {
    pub model_id: String,
    pub revision: String,
    pub card: String,
    pub license: String,
    pub directory: String,
    pub architecture: String,
    pub pooling: String,
    pub prefix: String,
    pub dimensions: usize,
    pub artifacts: ModelArtifacts,
}

impl MeaningModel {
    pub fn pinned() -> &'static MeaningModel {
        static PINNED: OnceLock<MeaningModel> = OnceLock::new();
        PINNED.get_or_init(|| {
            let manifest: Manifest =
                serde_json::from_str(MANIFEST).expect("ESP's meaning_model.json parses");
            assert_eq!(manifest.schema, "esp.meaning-model/v1");
            manifest.model
        })
    }

    pub fn artifacts(&self) -> [&ModelArtifact; 3] {
        [
            &self.artifacts.config,
            &self.artifacts.tokenizer,
            &self.artifacts.weights,
        ]
    }

    pub fn pooling(&self) -> Result<Pooling, EmbedError> {
        match self.pooling.as_str() {
            "mean" => Ok(Pooling::Mean),
            "cls" => Ok(Pooling::Cls),
            other => Err(EmbedError::InvalidConfig(format!(
                "{}: unknown pooling {other:?}",
                self.model_id
            ))),
        }
    }

    pub fn check(&self, models: impl AsRef<Path>) -> Result<PathBuf, EmbedError> {
        let dir = models.as_ref().join(&self.directory);
        for artifact in self.artifacts() {
            let path = dir.join(&artifact.file);
            let bytes = std::fs::metadata(&path)
                .map_err(|error| {
                    EmbedError::InvalidConfig(format!(
                        "{} at {}: {error}",
                        self.model_id,
                        path.display()
                    ))
                })?
                .len();
            if bytes != artifact.bytes {
                return Err(EmbedError::InvalidConfig(format!(
                    "{}: {} is {bytes} bytes, pinned at {} (revision {})",
                    self.model_id,
                    path.display(),
                    artifact.bytes,
                    self.revision
                )));
            }
        }
        Ok(dir)
    }

    pub fn load_cpu(&self, models: impl AsRef<Path>) -> Result<ProviderMeaning, EmbedError> {
        let dir = self.check(models)?;
        let provider = esp::embed::bert::BertEmbeddingProvider::load(
            dir,
            esp::embed::bert::Device::flex(),
        )?
        .with_pooling(self.pooling()?);
        Ok(
            ProviderMeaning::new(Box::new(provider), MeaningBackend::ModelCpu)
                .with_prefix(&self.prefix),
        )
    }
}
