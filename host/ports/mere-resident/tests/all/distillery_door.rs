// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The resident's personal mesh admits the owner's own persona and no other.
//! The resident opens its Distillery lane as Djinn does; two plain Distillery
//! hosts know its mesh id: a listed device of the owner's persona, admitted,
//! and an attested device of another persona, refused.

#[path = "../common/mod.rs"]
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{lane, lending, profile, write_device_settings};
use distillery::mesh_custody::{CustodyError, MeshCustody, MeshDocuments};
use distillery::mesh_host::{HostConfig, ManualClock, TransportBlobSpace};
use distillery::{Distillery, InstalledAuthority, ResidentAuthority, ResidentSettings};
use mere_resident::resident_distillery::ResidentDistillery;
use mesh::persona_fixtures::{CREATED, ListedDevice, Seeds, key, persona, public};
use mesh::spec::{DeterminismClass, JobSpec};
use mesh::{
    Accepted, AvailabilityPolicy, BlobRef, ErasurePolicy, JobId, KeepBound, LeasePolicy,
    MeshAuthor, MeshEvent, MeshRetentionPolicy, MeshStore, PayloadRule, PolicyRevision,
    ResourceId,
};
use muniment::RedbBackend;
use murm_sync::IrohOverlay;
use transport::Transport;
use personae::{
    DeviceAgreement, DeviceKeyProvider, DeviceKeypair, Ed25519Keypair, Ed25519PublicKey,
    Ed25519Signature, IdentityError, InMemoryProvider, PersonaId, ProfileId,
};

/// The owner's persona, and a stranger's.
const OWNER: u8 = 70;
const STRANGER: u8 = 90;
const SOON: Duration = Duration::from_secs(30);
const QUIET: Duration = Duration::from_secs(4);

/// A carrier key handed over as custody releases one.
struct Released(Ed25519Keypair);

impl DeviceKeyProvider for Released {
    fn carrier_keypair(&self, _: PersonaId, _: &[u8]) -> Result<Ed25519Keypair, IdentityError> {
        Ok(self.0.clone())
    }
    fn agreement_key(&self, _: PersonaId, _: &[u8]) -> Result<DeviceAgreement, IdentityError> {
        Err(IdentityError::Locked)
    }
    fn author_public_key(&self, _: PersonaId, _: &[u8]) -> Result<Ed25519PublicKey, IdentityError> {
        Err(IdentityError::Locked)
    }
    fn author_sign(&self, _: PersonaId, _: &[u8], _: &[u8]) -> Result<Ed25519Signature, IdentityError> {
        Err(IdentityError::Locked)
    }
}

/// A listed device's custody, in process.
struct Listed {
    master: [u8; 32],
    author: Ed25519Keypair,
    carrier: Ed25519Keypair,
    documents: Mutex<MeshDocuments>,
}

impl MeshCustody for Listed {
    fn master_public_key(&self) -> [u8; 32] {
        self.master
    }
    fn carrier_keypair(&self) -> Result<DeviceKeypair, CustodyError> {
        Released(self.carrier.clone())
            .device_carrier(PersonaId::for_master(&self.master), b"mesh")
            .map_err(|e| CustodyError::Refused(e.to_string()))
    }
    fn author_public_key(&self) -> Result<[u8; 32], CustodyError> {
        Ok(self.author.public_key().to_bytes())
    }
    fn author_sign(&self, bytes: &[u8]) -> Result<[u8; 64], CustodyError> {
        Ok(self.author.sign(bytes).to_bytes())
    }
    fn documents(&self) -> Result<MeshDocuments, CustodyError> {
        Ok(self.documents.lock().unwrap().clone())
    }
}

fn listed_custody(seeds: Seeds, device: &ListedDevice) -> Arc<Listed> {
    Arc::new(Listed {
        master: public(OWNER),
        author: key(seeds.author),
        carrier: key(seeds.carrier),
        documents: Mutex::new(MeshDocuments {
            persona: device.persona_document.clone(),
            device: device.device_document.clone(),
        }),
    })
}

/// Bind a plain Distillery host on loopback on `mesh_id`, accepting its own
/// persona and `accepted`.
async fn host(
    authority: InstalledAuthority,
    mesh_id: [u8; 32],
    accepted: Accepted,
) -> ResidentAuthority<RedbBackend> {
    let author = authority.mesh_author().unwrap().public_key();
    let paths = authority.paths(mesh_id);
    paths.prepare().unwrap();
    let retention = MeshRetentionPolicy {
        revision: PolicyRevision(mesh_id),
        checkpoint_authority: author,
        retired_authorities: Vec::new(),
        availability: AvailabilityPolicy {
            promised_floor: KeepBound::Forever,
        },
        erasure: ErasurePolicy {
            privacy_ceiling: KeepBound::UntilCheckpoint,
            terminal_job_payload: PayloadRule::EraseTerminalAtCheckpoint,
        },
        lease: LeasePolicy { max_skew_ms: 0 },
    };
    let store = MeshStore::at_path_with_retention(paths.mesh_store_path(), retention).unwrap();
    let settings = ResidentSettings {
        tick_every: Duration::from_millis(20),
        maintenance_every: Some(Duration::from_millis(100)),
        blob_gc_every: Duration::from_secs(3600),
        retention: distillery::RetentionSettings::default(),
        bind: transport::BindIps::LOOPBACK,
        redial_ceiling: murm_sync::REDIAL_CEILING,
    };
    authority
        .bind_resident(mesh_id, store, settings, accepted, move |space: Arc<TransportBlobSpace>| {
            let mut config = HostConfig::supervised(space);
            config.clock = Arc::new(ManualClock::at(1_000));
            config
        })
        .await
        .unwrap_or_else(|e| panic!("bind: {e}"))
}

fn configured(root: &std::path::Path) {
    InstalledAuthority::configure(root, ProfileId("mesh".into())).unwrap();
}

async fn introduce(a: &Arc<IrohOverlay>, b: &Arc<IrohOverlay>, mesh_id: [u8; 32]) {
    let overlay = murm_sync::sync_overlay_topic(mesh_id);
    for (from, to) in [(a, b), (b, a)] {
        let peer = to.carrier().local_peer_id();
        from.add_peer(to.endpoint_addr().await.unwrap()).await.unwrap();
        from.set_topics(peer, &[overlay]).await.unwrap();
    }
}

/// Post a job nobody here can run, by an author of its own.
async fn post(authority: &Distillery<RedbBackend>, nonce: u64) -> JobId {
    let spec = JobSpec::simple(
        ResourceId::parse("test.unrun/v1").unwrap(),
        "in",
        BlobRef::blake3(b"in"),
        "out",
        64,
        DeterminismClass::Exact,
    );
    let event = MeshEvent::JobPostedV2 {
        spec: Box::new(spec),
        nonce,
        at_ms: 1_000,
    };
    let poster = MeshAuthor::in_process(&key(nonce as u8 + 100));
    let op = authority.host().synced().author(&poster, &event).await.unwrap();
    JobId(*op.hash.as_bytes())
}

async fn sees(authority: &Distillery<RedbBackend>, job: JobId, wait: Duration) -> bool {
    tokio::time::timeout(wait, async {
        while authority.board().await.unwrap().job(job).is_none() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .is_ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_personal_mesh_admits_the_owners_persona_and_refuses_another() {
    let root = tempfile::tempdir().unwrap();
    let data_root = root.path().join("data");
    write_device_settings(&data_root, Some(lending()));
    let mesh_id = mesh::persona_mesh_id(distillery::DISTILLERY_MESH_CONTEXT, &public(OWNER));
    let resident = ResidentDistillery::open_mesh(
        &data_root,
        &profile(),
        mere_resident::resident_distillery::LaneKeys::Attested(Arc::new(
            InMemoryProvider::from_seed([OWNER; 32]),
        )),
        "seed in process".into(),
        lane(),
        Some(mesh_id),
        transport::BindIps::LOOPBACK,
    )
    .await
    .expect("open the resident's Distillery lane");

    // A listed device of the owner's persona.
    let own_root = tempfile::tempdir().unwrap();
    configured(own_root.path());
    let seeds = Seeds {
        tag: "aaaaaaaaaaaaaaaa",
        document: 71,
        author: 72,
        carrier: 73,
    };
    let device = &persona(OWNER, CREATED, &[seeds])[0];
    let own = host(
        InstalledAuthority::open_custody(own_root.path(), listed_custody(seeds, device), "held in process")
            .unwrap(),
        mesh_id,
        Accepted::default(),
    )
    .await;

    // An attested device of another persona that knows the mesh id and
    // accepts the owner's: only the resident's door stands between them.
    let stranger_root = tempfile::tempdir().unwrap();
    configured(stranger_root.path());
    let stranger = host(
        InstalledAuthority::open(
            stranger_root.path(),
            Arc::new(InMemoryProvider::from_seed([STRANGER; 32])),
            "seed in process",
        )
        .unwrap(),
        mesh_id,
        Accepted::new([public(OWNER)]),
    )
    .await;

    introduce(resident.transport(), own.transport(), mesh_id).await;
    introduce(resident.transport(), stranger.transport(), mesh_id).await;
    let mine = post(resident.authority(), 1).await;
    let theirs = post(stranger.authority(), 2).await;
    let owned = post(own.authority(), 3).await;

    // Positive control: the owner's own device and the resident meet.
    assert!(sees(own.authority(), mine, SOON).await, "the owner's device gets the resident's job");
    assert!(sees(resident.authority(), owned, SOON).await, "the resident gets the owner's device's job");
    // The other persona gets nothing either way.
    assert!(!sees(stranger.authority(), mine, QUIET).await, "nothing reaches the stranger");
    assert!(!sees(resident.authority(), theirs, QUIET).await, "nothing reaches the resident from the stranger");
    assert!(
        resident.authority().host().synced().sync_status().refused_at_door >= 1,
        "the resident refused the stranger at its door"
    );

    resident.close().await.unwrap();
    own.shutdown().await.unwrap();
    stranger.shutdown().await.unwrap();
}
