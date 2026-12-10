// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Drive idle endpoint counts from stdin. Each reply marks a settled bind or close
//! boundary for an external process sampler.

use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, Profile, SealedProfileStorage};
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use mere_resident::sync::listed_device::ListedDevice;
use mere_resident::sync::personal_sync_host::{PersonalSyncHost, PersonalSyncHostConfig};
use murm_sync::overlay::HostPolicy;
use murm_sync::{IrohOverlay, OverlayHost, sync_overlay_topic};
use personae::{Ed25519Keypair, IdentityProvider, ProfileId, UnassociatedKeypair};
use transport::{BlobReadAuthorizer, BlobScope, BlobStore, IrohTransport, PeerID};

type ProbeResult<T> = Result<T, Box<dyn std::error::Error>>;

enum Endpoint {
    Carrier(OverlayHost),
    Sync(Box<PersonalSyncHost>),
}

impl Endpoint {
    fn id(&self) -> PeerID {
        match self {
            Self::Carrier(host) => host.local_peer_id(),
            Self::Sync(host) => PeerID::from_bytes(&host.node_id()).expect("resident endpoint id"),
        }
    }

    async fn close(self) -> ProbeResult<()> {
        match self {
            Self::Carrier(host) => host.close().await?,
            Self::Sync(host) => host.close().await?,
        }
        Ok(())
    }
}

/// In-process custody for one persona under `root`, where each graph opens
/// listed (dramatis persona document D58).
fn custody(root: &Path) -> ProbeResult<(Arc<dyn ResidentCustody>, PathBuf)> {
    let master = Ed25519Keypair::from_seed([0x61; 32]);
    let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
    let wallet = root.join("wallet");
    castellan::custody::os_kek::install_memory_os_kek(&wallet);
    castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "endpoint cost")?;
    let profile = Profile::new(ProfileId("endpoint-cost".into()), "Endpoint cost", master);
    let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0xa4; 32]);
    storage.save_profile(&profile)?;
    let host = PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        dramatis::view::VaultProtectionView::OsProtected,
    );
    // Custody mints this machine's device identity, publishing nothing.
    let persona = personae::PersonaId::for_master(&host.master_public_key().to_bytes());
    host.device_carrier_key(&wallet, persona, Some("endpoint cost"), b"mint")
        .map_err(|refusal| io::Error::other(refusal.to_string()))?;
    Ok((Arc::new(host), wallet))
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> ProbeResult<()> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "sync".into());
    if !matches!(mode.as_str(), "carrier" | "carrier-no-mdns" | "sync") {
        return Err("usage: iroh_endpoint_cost [carrier|carrier-no-mdns|sync]".into());
    }
    let mut policy = HostPolicy::default();
    if mode == "carrier-no-mdns" {
        policy.mdns = None;
    }

    let directory = tempfile::tempdir()?;
    let blobs = Arc::new(BlobStore::open(directory.path().join("blobs")).await?);
    let authority = BlobReadAuthorizer::new();
    let (identity, wallet) = custody(&directory.path().join("custody"))?;
    let mut endpoints = Vec::<Endpoint>::new();
    report(0, Instant::now())?;

    for command in io::stdin().lock().lines() {
        let count: usize = command?.parse()?;
        let start = Instant::now();
        while endpoints.len() > count {
            endpoints.pop().expect("nonempty endpoints").close().await?;
        }
        while endpoints.len() < count {
            let index = endpoints.len();
            let mut graph = [0; 32];
            graph[..8].copy_from_slice(&(index as u64).to_le_bytes());
            let endpoint = if mode != "sync" {
                let key = UnassociatedKeypair::generate();
                let carrier = IrohTransport::builder_for(&key).scoped_blobs(
                    &blobs,
                    BlobScope::new(graph),
                    authority.clone(),
                );
                Endpoint::Carrier(
                    OverlayHost::bind(
                        carrier,
                        IrohOverlay::builder().gossip(),
                        sync_overlay_topic(graph),
                        &policy,
                    )
                    .await?,
                )
            } else {
                let config = PersonalSyncHostConfig {
                    graph,
                    store_path: directory.path().join(format!("graph-{index}.redb")),
                    roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                    selection: SyncSelection::default().with_blob_availability(true),
                    peer_tickets: Vec::new(),
                    peer_hints: Vec::new(),
                    paired_nodes: Vec::new(),
                    relay_urls: Vec::new(),
                    bind: policy.bind,
                    mdns: policy.mdns.clone(),
                };
                let device = ListedDevice::open(Arc::clone(&identity), wallet.clone(), graph)?;
                Endpoint::Sync(Box::new(
                    PersonalSyncHost::open_listed_with_blob_custody(
                        identity.as_ref(),
                        &device,
                        config,
                        Arc::clone(&blobs),
                        authority.clone(),
                    )
                    .await?,
                ))
            };
            endpoints.push(endpoint);
        }
        let keys: BTreeSet<_> = endpoints
            .iter()
            .map(|endpoint| endpoint.id().to_bytes())
            .collect();
        assert_eq!(keys.len(), count, "endpoint keys must be distinct");
        report(count, start)?;
    }

    for endpoint in endpoints.into_iter().rev() {
        endpoint.close().await?;
    }
    blobs.shutdown().await?;
    Ok(())
}

fn report(count: usize, start: Instant) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{count} {}", start.elapsed().as_millis())?;
    stdout.flush()
}
