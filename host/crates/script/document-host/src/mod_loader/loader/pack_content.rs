use std::collections::BTreeMap;
use std::path::Path;

use proofs::Hash;
use serde::{Deserialize, Serialize};

use super::lua_pack::LUA_PACK_MANIFEST;

pub const OCI_MANIFEST_TYPE: &str = "application/vnd.oci.image.manifest.v1+json";
pub const PACK_ARTIFACT_TYPE: &str = "application/vnd.graphshell.command-pack.v1";
/// OCI's fixed empty config, for content that is no container image.
pub const EMPTY_CONFIG: &[u8] = b"{}";
const EMPTY_CONFIG_TYPE: &str = "application/vnd.oci.empty.v1+json";
const TITLE: &str = "org.opencontainers.image.title";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Descriptor {
    pub media_type: String,
    pub digest: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: BTreeMap<String, String>,
}

impl Descriptor {
    fn of(media_type: &str, bytes: &[u8]) -> Self {
        Self {
            media_type: media_type.into(),
            digest: Hash::sha256(bytes).to_oci(),
            size: bytes.len() as u64,
            annotations: BTreeMap::new(),
        }
    }

    pub fn title(&self) -> Option<&str> {
        self.annotations.get(TITLE).map(String::as_str)
    }
}

/// An OCI image manifest. Its digest covers every file, so it names the whole pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OciManifest {
    pub schema_version: u32,
    pub media_type: String,
    pub artifact_type: String,
    pub config: Descriptor,
    pub layers: Vec<Descriptor>,
}

/// The exact bytes of a pack: `mod.toml` and the files it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackContent {
    files: BTreeMap<String, Vec<u8>>,
    manifest: Vec<u8>,
    digest: Hash,
}

impl PackContent {
    pub fn new(files: BTreeMap<String, Vec<u8>>) -> Self {
        let layers = files
            .iter()
            .map(|(path, bytes)| {
                let mut layer = Descriptor::of(media_type(path), bytes);
                layer.annotations.insert(TITLE.into(), path.clone());
                layer
            })
            .collect();
        let manifest = serde_json::to_vec(&OciManifest {
            schema_version: 2,
            media_type: OCI_MANIFEST_TYPE.into(),
            artifact_type: PACK_ARTIFACT_TYPE.into(),
            config: Descriptor::of(EMPTY_CONFIG_TYPE, EMPTY_CONFIG),
            layers,
        })
        .expect("a manifest of strings and sizes encodes");
        let digest = Hash::sha256(&manifest);
        Self {
            files,
            manifest,
            digest,
        }
    }

    pub fn digest(&self) -> Hash {
        self.digest
    }

    pub fn manifest(&self) -> &[u8] {
        &self.manifest
    }

    pub fn files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.files
    }

    /// The files as they are on disk now, under the `mod.toml` that was loaded:
    /// its grants are the ones in force. A file that cannot be read is left out.
    pub fn reread(&self, root: &Path) -> Self {
        let files = self
            .files
            .iter()
            .filter_map(|(path, loaded)| {
                let bytes = if path == LUA_PACK_MANIFEST {
                    loaded.clone()
                } else {
                    std::fs::read(root.join(path)).ok()?
                };
                Some((path.clone(), bytes))
            })
            .collect();
        Self::new(files)
    }
}

fn media_type(path: &str) -> &'static str {
    match Path::new(path).extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("lua") => "text/x-lua",
        Some(ext) if ext.eq_ignore_ascii_case("toml") => "application/toml",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(lua: &str) -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            ("mod.toml".into(), b"abi = 1\n".to_vec()),
            ("lib/fit.lua".into(), lua.as_bytes().to_vec()),
        ])
    }

    #[test]
    fn the_manifest_is_oci_and_lists_every_file_by_its_own_digest() {
        let content = PackContent::new(files("return 1"));
        let read: OciManifest = serde_json::from_slice(content.manifest()).unwrap();
        assert_eq!((read.schema_version, read.media_type.as_str()), (2, OCI_MANIFEST_TYPE));
        // The digest OCI publishes for its empty config.
        assert_eq!(
            read.config.digest,
            "sha256:44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
        let titles: Vec<_> = read.layers.iter().filter_map(Descriptor::title).collect();
        assert_eq!(titles, ["lib/fit.lua", "mod.toml"]);
        for layer in &read.layers {
            let bytes = &content.files()[layer.title().unwrap()];
            assert_eq!(layer.digest, Hash::sha256(bytes).to_oci());
            assert_eq!(layer.size, bytes.len() as u64);
        }
        assert_eq!(content.digest(), Hash::sha256(content.manifest()));
    }

    #[test]
    fn any_changed_byte_or_name_changes_the_digest() {
        let digest = PackContent::new(files("return 1")).digest();
        assert_eq!(digest, PackContent::new(files("return 1")).digest());
        assert_ne!(digest, PackContent::new(files("return 2")).digest());
        let mut renamed = files("return 1");
        let body = renamed.remove("lib/fit.lua").unwrap();
        renamed.insert("lib/fit2.lua".into(), body);
        assert_ne!(digest, PackContent::new(renamed).digest());
    }
}
