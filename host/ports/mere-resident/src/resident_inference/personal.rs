use std::{path::Path, sync::Arc};

use crate::sync::{personal_seals::PersonalGraphSeals, personal_sync_host::PersonalSyncHost};
use distillery::inference::{
    RunJournal,
    durable::{PersonaRunJournal, RunExt, RunGroupProtection},
};
use muniment::RedbBackend;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

pub fn inference_space(graph: [u8; 32]) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(b"mere.djinn/personal-inference/v1");
    hash.update(&graph);
    *hash.finalize().as_bytes()
}

#[cfg(feature = "inference-stages")]
pub fn stage_readers(host: &PersonalSyncHost) -> Arc<distillery::inference_stage::StageReaders> {
    let seals = host.seals();
    Arc::new(move |root| seals.current_reader(&root))
}

#[cfg(feature = "inference-stages")]
pub fn stage_peer_readers(
    host: &PersonalSyncHost,
    directory: Arc<std::sync::RwLock<mesh::DeviceDirectory>>,
) -> Arc<dyn Fn(transport::PeerID) -> bool + Send + Sync> {
    let seals = host.seals();
    Arc::new(move |peer| {
        directory
            .read()
            .unwrap()
            .master_of(&peer.to_bytes())
            .is_some_and(|root| seals.current_reader(&root))
    })
}

fn writer_salt(graph: [u8; 32]) -> Vec<u8> {
    let mut salt = b"mere.djinn/personal-inference/writer/v1/".to_vec();
    salt.extend_from_slice(&graph);
    salt
}

pub fn writer_authority(proof: &insigne::DerivedKeyAttestation) -> Result<Vec<u8>, String> {
    if proof.signature().len() != 64 {
        return Err("inference writer requires an Ed25519 attestation".into());
    }
    let mut bytes = Vec::with_capacity(129);
    bytes.push(1);
    bytes.extend_from_slice(proof.master());
    bytes.extend_from_slice(proof.derived());
    bytes.extend_from_slice(proof.signature());
    Ok(bytes)
}

pub const LISTED_AUTHORITY: u8 = 2;

fn writer_proof(bytes: &[u8]) -> Result<insigne::DerivedKeyAttestation, String> {
    if bytes.len() != 129 || bytes[0] != 1 {
        return Err("inference writer has no valid root attestation".into());
    }
    Ok(insigne::DerivedKeyAttestation::from_parts(
        bytes[1..33].try_into().unwrap(),
        bytes[33..65].try_into().unwrap(),
        bytes[65..].to_vec(),
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Protected {
    domain: String,
    address: RunExt,
    payload: Vec<u8>,
}

impl Drop for Protected {
    fn drop(&mut self) {
        self.payload.zeroize();
    }
}

struct Protection {
    graph: [u8; 32],
    seals: PersonalGraphSeals,
}

impl Protection {
    fn writer_root(&self, writer: [u8; 32], address: &RunExt) -> Result<[u8; 32], String> {
        if address.authority == [LISTED_AUTHORITY] {
            let root = self
                .seals
                .listed_root(&writer)
                .ok_or("inference writer is not listed in the personal graph's documents")?;
            if address.persona.is_some_and(|named| named != root) {
                return Err("inference writer names another persona than its documents".into());
            }
            return Ok(root);
        }
        let proof = writer_proof(&address.authority)?;
        stickleback::stable_writer_subject(writer, Some(&proof), &writer_salt(self.graph))
            .map_err(|error| error.to_string())
    }
}

impl RunGroupProtection for Protection {
    fn can_write(&self) -> bool {
        self.seals.can_write()
    }
    fn revision(&self) -> u64 {
        self.seals.revision()
    }

    fn seal(&self, address: &RunExt, clear: &[u8]) -> Result<Vec<u8>, String> {
        let protected = Protected {
            domain: "mere.djinn/personal-inference/v1".into(),
            address: address.clone(),
            payload: clear.to_vec(),
        };
        let encoded =
            Zeroizing::new(serde_json::to_vec(&protected).map_err(|error| error.to_string())?);
        let sealed = self.seals.seal(&encoded)?;
        serde_json::to_vec(&sealed).map_err(|error| error.to_string())
    }

    fn admit(&self, writer: [u8; 32], address: &RunExt, sealed: &[u8]) -> Result<Vec<u8>, String> {
        let root = self.writer_root(writer, address)?;
        let envelope = serde_json::from_slice(sealed).map_err(|error| error.to_string())?;
        if !self.seals.admits(&root, &envelope) {
            return Err(
                "inference writer is outside the personal graph key group for this epoch".into(),
            );
        }
        self.open(writer, address, sealed)
    }

    fn open(&self, writer: [u8; 32], address: &RunExt, sealed: &[u8]) -> Result<Vec<u8>, String> {
        if address.space != inference_space(self.graph) {
            return Err("inference checkpoint belongs to another personal graph".into());
        }
        self.writer_root(writer, address)?;
        let sealed = serde_json::from_slice(sealed).map_err(|error| error.to_string())?;
        let clear = Zeroizing::new(self.seals.open(&sealed)?);
        let mut protected: Protected =
            serde_json::from_slice(&clear).map_err(|error| error.to_string())?;
        if protected.domain != "mere.djinn/personal-inference/v1" || &protected.address != address {
            return Err(
                "inference checkpoint authentication addresses another domain or log".into(),
            );
        }
        Ok(std::mem::take(&mut protected.payload))
    }
}

pub fn open(
    root: &Path,
    host: &PersonalSyncHost,
    local: Arc<PersonaRunJournal<RedbBackend>>,
    local_key: [u8; 32],
) -> Result<Arc<PersonaRunJournal<RedbBackend>>, String> {
    let graph = host.graph();
    let writer = host
        .listed_writer()
        .ok_or("this graph has no listed writer to sign its journal")?;
    let persona = writer
        .persona()
        .ok_or("a listed writer names its persona")?;
    let signer = writer.clone();
    let sign = move |bytes: &[u8]| signer.sign(bytes).map_err(|error| error.to_string());
    let (author, authority) = (
        mesh::MeshAuthor::elsewhere(writer.public_key(), persona, sign),
        vec![LISTED_AUTHORITY],
    );
    let backend = RedbBackend::open(root.join(format!(
        "inference-personal-{}.redb",
        crate::settings::hex32(&graph)
    )))
    .map_err(|error| error.to_string())?;
    Ok(Arc::new(PersonaRunJournal::for_group(
        backend,
        inference_space(graph),
        author,
        local.device().to_string(),
        local_key,
        authority,
        Arc::new(Protection {
            graph,
            seals: host.seals(),
        }),
        Some(local),
    )))
}

pub async fn join(
    host: &PersonalSyncHost,
    journal: &Arc<PersonaRunJournal<RedbBackend>>,
) -> Result<(), String> {
    let (endpoint, gossip) = host
        .space_parts()
        .ok_or("personal graph gossip is unavailable")?;
    journal.join(&endpoint, &gossip, host.gate()).await?;
    host.follow(journal.follower());
    if let Err(error) = host
        .register_sibling_topic(murm_sync::sync_overlay_topic(inference_space(host.graph())))
        .await
    {
        journal.shutdown().await?;
        return Err(error.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use personae::IdentityProvider;
    use super::*;
    #[test]
    fn compact_attestation_round_trips_through_the_real_header_codec() {
        let identity = personae::InMemoryProvider::from_seed([0x72; 32]);
        let salt = writer_salt([0x73; 32]);
        let proof = identity.attest_derived_key(&salt).unwrap();
        let bytes = writer_authority(&proof).unwrap();
        assert_eq!(bytes.len(), 129);
        assert_eq!(
            writer_proof(&bytes).unwrap().check(&salt).unwrap().master(),
            proof.master()
        );
        let key = p2panda_core::SigningKey::from_bytes(
            &identity.derive_keypair(&salt).unwrap().to_seed(),
        );
        let header = p2panda_core::Header::builder()
            .body(b"sealed fixture")
            .build(
                &key,
                RunExt {
                    space: [0x74; 32],
                    device: [0x75; 32],
                    run: [0x76; 32],
                    authority: bytes.clone(),
                    persona: None,
                },
            );
        let decoded = p2panda_core::Header::<RunExt>::decode(&header.encode()).unwrap();
        assert_eq!(decoded.hash(), header.hash());
        assert_eq!(decoded.extensions.authority, bytes);
        assert!(writer_proof(&bytes[..128]).is_err());
        let mut future = bytes;
        future[0] = 2;
        assert!(writer_proof(&future).is_err());
    }

    #[tokio::test]
    async fn a_listed_writer_stands_for_the_persona_its_documents_name() {
        use crate::sync::graph_seats::tests::{GRAPH, listed, presented};
        use crate::sync::personal_seals::SealingState;
        let (writer, persona_document, device_document) = listed(0x77, 0x78);
        let persona = writer.persona().unwrap();
        let roster = incipit_session::personal_sync::SyncRoster::new([persona]);
        let writers = presented(writer.clone(), persona_document, device_document, roster).await;
        let state = SealingState {
            keys: None,
            current_roots: Default::default(),
            historical_roots: Default::default(),
            can_write: false,
            revision: 0,
            writers,
            lists: Default::default(),
        };
        let protection = Protection {
            graph: GRAPH,
            seals: PersonalGraphSeals(Arc::new(std::sync::RwLock::new(state))),
        };
        let address = |persona| RunExt {
            space: inference_space(GRAPH),
            device: [0x79; 32],
            run: [0x7a; 32],
            authority: vec![LISTED_AUTHORITY],
            persona,
        };
        let author = writer.public_key();
        assert_eq!(
            protection.writer_root(author, &address(Some(persona))),
            Ok(persona)
        );
        assert_eq!(protection.writer_root(author, &address(None)), Ok(persona));
        assert!(
            protection
                .writer_root(author, &address(Some([0x7b; 32])))
                .is_err()
        );
        assert!(
            protection
                .writer_root([0x7c; 32], &address(Some(persona)))
                .is_err(),
            "a key the documents do not list stands for no one"
        );
    }
}
