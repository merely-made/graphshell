use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use document_host::mod_loader::{
    Descriptor, EMPTY_CONFIG, OCI_MANIFEST_TYPE, OciManifest, PackContent,
};
use proofs::Hash;
use serde::{Deserialize, Serialize};

const REF_NAME: &str = "org.opencontainers.image.ref.name";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    schema_version: u32,
    media_type: String,
    manifests: Vec<Descriptor>,
}

/// The packs that have run, kept as an OCI image layout so other tools can read it.
pub(crate) struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn blob(&self, digest: &Hash) -> PathBuf {
        let text = digest.to_oci();
        let (func, hex) = text.split_once(':').unwrap_or(("", &text));
        self.root.join("blobs").join(func).join(hex)
    }

    fn index(&self) -> Index {
        std::fs::read(self.root.join("index.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| Index {
                schema_version: 2,
                media_type: "application/vnd.oci.image.index.v1+json".into(),
                manifests: Vec::new(),
            })
    }

    fn save_index(&self, index: &Index) -> io::Result<()> {
        write_whole(&self.root.join("index.json"), &serde_json::to_vec_pretty(index)?)
    }

    fn put(&self, bytes: &[u8]) -> io::Result<()> {
        let path = self.blob(&Hash::sha256(bytes));
        if path.is_file() {
            return Ok(());
        }
        write_whole(&path, bytes)
    }

    pub fn keep(&self, pack: &str, content: &PackContent) -> io::Result<()> {
        let digest = content.digest().to_oci();
        let mut index = self.index();
        if index.manifests.iter().any(|held| held.digest == digest) {
            return Ok(());
        }
        let layout = self.root.join("oci-layout");
        if !layout.is_file() {
            write_whole(&layout, br#"{"imageLayoutVersion":"1.0.0"}"#)?;
        }
        self.put(EMPTY_CONFIG)?;
        for bytes in content.files().values() {
            self.put(bytes)?;
        }
        self.put(content.manifest())?;
        index.manifests.push(Descriptor {
            media_type: OCI_MANIFEST_TYPE.into(),
            digest,
            size: content.manifest().len() as u64,
            annotations: [(REF_NAME.to_string(), pack.to_string())].into(),
        });
        self.save_index(&index)
    }

    fn read(&self, digest: &str) -> Result<Vec<u8>, String> {
        let hash = Hash::parse(digest).map_err(|error| error.to_string())?;
        let bytes = std::fs::read(self.blob(&hash)).map_err(|error| format!("{digest}: {error}"))?;
        hash.matches(&bytes)
            .then_some(bytes)
            .ok_or_else(|| format!("{digest}: the stored copy does not match"))
    }

    fn manifest(&self, digest: &str) -> Result<OciManifest, String> {
        serde_json::from_slice(&self.read(digest)?).map_err(|error| format!("{digest}: {error}"))
    }

    /// The pack a digest names, each file checked against its own digest.
    pub fn open(&self, digest: &str) -> Result<PackContent, String> {
        let files = self
            .manifest(digest)?
            .layers
            .iter()
            .map(|layer| {
                let path = layer.title().ok_or_else(|| format!("{}: unnamed", layer.digest))?;
                Ok((path.to_string(), self.read(&layer.digest)?))
            })
            .collect::<Result<_, String>>()?;
        Ok(PackContent::new(files))
    }

    /// Drop every pack the run log no longer names.
    pub fn prune(&self, wanted: &BTreeSet<String>) -> io::Result<()> {
        let mut index = self.index();
        let before = index.manifests.len();
        index.manifests.retain(|held| wanted.contains(&held.digest));
        if index.manifests.len() == before {
            return Ok(());
        }
        let mut blobs = BTreeSet::from([Hash::sha256(EMPTY_CONFIG).to_oci()]);
        for held in &index.manifests {
            blobs.insert(held.digest.clone());
            // Unreadable here means the files it needs are unknown: remove nothing.
            let manifest = self.manifest(&held.digest).map_err(io::Error::other)?;
            blobs.extend(manifest.layers.into_iter().map(|layer| layer.digest));
        }
        self.save_index(&index)?;
        for entry in std::fs::read_dir(self.root.join("blobs").join("sha256"))?.flatten() {
            let digest = format!("sha256:{}", entry.file_name().to_string_lossy());
            if !blobs.contains(&digest) {
                std::fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}

/// Write beside the target and rename, so a crash leaves the old file or the new one.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let partial = path.with_file_name(name);
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)
}
