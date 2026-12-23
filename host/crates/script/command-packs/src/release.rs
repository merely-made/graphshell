//! A signed release: who made some code, what they call it and which version it is.
//! It is one of Eidetic's signed pack files, kept beside the code it covers.

use std::path::{Path, PathBuf};

use document_host::mod_loader::{AdmissionLevel, OCI_MANIFEST_TYPE, admit_lua_pack};
use eidetic::pack::{Multihash, PackHeader, Part, SignedPack};
use identity::{Ed25519Keypair, Ed25519PublicKey};
use insigne::document::did_key::did_key;
use proofs::Hash;
use semver::Version;
use serde::{Deserialize, Serialize};

/// Beside a pack's `mod.toml`. A single file's release is `<file>.signed`.
pub const PACK_RELEASE_FILE: &str = "pack.signed";
const COVERED: &str = "release";

/// The author, name and version a person let in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The signing key as a `did:key`.
    pub author: String,
    pub name: String,
    pub version: Version,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdatePolicy {
    /// Apply an update by the same author that asks for nothing new.
    #[default]
    Apply,
    Ask,
    Never,
}

impl UpdatePolicy {
    pub const ALL: [Self; 3] = [Self::Apply, Self::Ask, Self::Never];

    pub fn label(self) -> &'static str {
        match self {
            Self::Apply => "Apply",
            Self::Ask => "Ask",
            Self::Never => "Never",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judgement {
    Apply,
    Ask(String),
    Never,
}

pub fn release_beside(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".signed");
    file.with_file_name(name)
}

/// Sign the pack in `folder` as it is now, and write its release beside `mod.toml`.
pub fn sign_pack(
    folder: &Path,
    version: Version,
    licence: &str,
    author: &Ed25519Keypair,
) -> Result<PathBuf, String> {
    let pack = admit_lua_pack(folder, AdmissionLevel::Conformant).map_err(|e| e.words())?;
    let signed = Release::sign(
        pack.content.manifest(),
        OCI_MANIFEST_TYPE,
        &pack.manifest.mod_id,
        version,
        licence,
        author,
    )?;
    let path = folder.join(PACK_RELEASE_FILE);
    std::fs::write(&path, signed).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

impl Release {
    /// Sign `code` as this version of `name`. `licence` is an SPDX expression.
    pub fn sign(
        code: &[u8],
        media: &str,
        name: &str,
        version: Version,
        licence: &str,
        author: &Ed25519Keypair,
    ) -> Result<Vec<u8>, String> {
        let id = identifier(&author.public_key(), name);
        let mut header = PackHeader::participant(&id, &version.to_string(), licence, name);
        let mut part = Part::of(name, COVERED, media, code);
        part.digest = Multihash(Hash::sha256(code));
        header.parts.push(part);
        SignedPack::seal(&header, author).map_err(|error| error.to_string())
    }

    /// Read a release and check that it covers exactly this code.
    pub fn open(signed: &[u8], code: &[u8]) -> Result<Self, String> {
        let pack = SignedPack::open(signed).map_err(|error| error.to_string())?;
        let [part] = pack.header.parts.as_slice() else {
            return Err("the signature does not cover exactly one item".into());
        };
        if part.role != COVERED || !part.holds(code) {
            return Err("the signature is for different files".into());
        }
        let name = part.name.clone();
        if pack.header.id != identifier(&pack.signer, &name) {
            return Err("the signature names another author".into());
        }
        Ok(Self {
            author: did_key(&pack.signer.to_bytes()),
            name,
            version: Version::parse(&pack.header.version).map_err(|error| error.to_string())?,
        })
    }

    /// The release in `file`, or `None` when there is no such file.
    pub fn read(file: &Path, code: &[u8]) -> Result<Option<Self>, String> {
        match std::fs::read(file) {
            Ok(signed) => Self::open(&signed, code).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn same_line(&self, other: &Self) -> bool {
        self.author == other.author && self.name == other.name
    }

    /// What to do with `next`, a release in the same line that asks for `added`.
    pub fn judge(&self, next: &Self, added: &[String], policy: UpdatePolicy) -> Judgement {
        if policy == UpdatePolicy::Never {
            Judgement::Never
        } else if !self.same_line(next) {
            Judgement::Ask("it is signed by a different author or has another name".into())
        } else if !added.is_empty() {
            Judgement::Ask(format!("it asks for more: {}", added.join(", ")))
        } else if next.version <= self.version {
            Judgement::Ask(format!("it is not newer than {}", self.version))
        } else if policy == UpdatePolicy::Ask {
            Judgement::Ask("updates are set to ask first".into())
        } else {
            Judgement::Apply
        }
    }
}

fn identifier(author: &Ed25519PublicKey, name: &str) -> String {
    format!("{}#{name}", did_key(&author.to_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(seed: u8) -> Ed25519Keypair {
        Ed25519Keypair::from_seed([seed; 32])
    }

    fn signed(code: &[u8], version: &str, seed: u8) -> Vec<u8> {
        let version = Version::parse(version).unwrap();
        Release::sign(code, "text/x-lua", "tidy", version, "MIT", &key(seed)).unwrap()
    }

    #[test]
    fn a_release_names_its_author_and_covers_only_its_own_code() {
        let bytes = signed(b"return 1", "1.2.0", 1);
        let release = Release::open(&bytes, b"return 1").unwrap();
        assert_eq!((release.name.as_str(), release.version.to_string()), ("tidy", "1.2.0".into()));
        assert_eq!(release.author, did_key(&key(1).public_key().to_bytes()));
        assert!(Release::open(&bytes, b"return 2").is_err());
        for at in 0..bytes.len() {
            let mut bent = bytes.clone();
            bent[at] ^= 1;
            assert!(Release::open(&bent, b"return 1").is_err(), "byte {at}");
        }
    }

    #[test]
    fn a_key_cannot_sign_under_another_authors_id() {
        let mut header = PackHeader::participant(
            &identifier(&key(1).public_key(), "tidy"),
            "2.0.0",
            "MIT",
            "tidy",
        );
        header.parts.push(Part::of("tidy", COVERED, "text/x-lua", b"x"));
        let bytes = SignedPack::seal(&header, &key(2)).unwrap();
        assert!(Release::open(&bytes, b"x").unwrap_err().contains("another author"));
    }

    #[test]
    fn only_a_newer_release_by_the_same_author_asking_nothing_new_applies() {
        let at = |version, seed| Release::open(&signed(b"x", version, seed), b"x").unwrap();
        let now = at("1.2.0", 1);
        let judge = |next: &Release, added: &[String], policy| now.judge(next, added, policy);
        assert_eq!(judge(&at("1.10.0", 1), &[], UpdatePolicy::Apply), Judgement::Apply);
        let more = ["nav:reload".to_string()];
        for (next, added, policy) in [
            (at("1.10.0", 2), &[][..], UpdatePolicy::Apply),
            (at("1.10.0", 1), &more[..], UpdatePolicy::Apply),
            (at("1.2.0", 1), &[][..], UpdatePolicy::Apply),
            (at("1.1.0", 1), &[][..], UpdatePolicy::Apply),
            (at("1.10.0", 1), &[][..], UpdatePolicy::Ask),
        ] {
            assert!(matches!(judge(&next, added, policy), Judgement::Ask(_)));
        }
        assert_eq!(judge(&at("1.10.0", 1), &[], UpdatePolicy::Never), Judgement::Never);
    }
}
