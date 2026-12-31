use std::collections::BTreeMap;
use std::sync::Arc;

use muniment::MemoryBackend;
use release_gateway::Shelf;
use site_model::PublishedSnapshotV1;
use site_model::published_pages::{
    OfferedKeeperV1, PageKeeperV1, PendingKeeperOpV1, PublishedPageAddressV1, PublishedPageStateV1,
};

use super::PublishedPagesService;
use super::keeper::{KeeperCallError, KeeperPageReport, KeeperReply, KeeperRequest, call_keeper};
use super::storage::{
    PageRecordV1, RETIRED_FILE, StoredPage, now_ms, onion_nickname, save_record, save_retired,
    shelve_journal, stop_active, validate_public_snapshot,
};
use crate::resident_releases::Journal;
use crate::settings::{hex32, parse_hex32};

impl PublishedPagesService {
    pub(super) async fn read_paired_keepers(&self) -> Vec<OfferedKeeperV1> {
        let Some(directory) = &self.directory else {
            return Vec::new();
        };
        let Ok(listing) = directory.read().await else {
            return Vec::new();
        };
        listing
            .devices
            .into_iter()
            .map(|device| {
                let since = self
                    .pages
                    .values()
                    .find_map(|page| match &page.record.keeper {
                        PageKeeperV1::PairedDevice { node_id, .. }
                            if node_id.eq_ignore_ascii_case(&device.node_id) =>
                        {
                            page.record.unreachable_since_ms
                        }
                        _ => None,
                    });
                OfferedKeeperV1 {
                    node_id: device.node_id,
                    label: device.label,
                    connected: device.connected || device.reachable,
                    unreachable_since_ms: if device.connected { None } else { since },
                }
            })
            .collect()
    }

    pub(super) fn remote_addresses_and_state(
        &self,
        stored: &StoredPage,
    ) -> (Vec<PublishedPageAddressV1>, PublishedPageStateV1) {
        let computer = stored
            .record
            .keeper
            .display_label(&self.this_computer)
            .to_owned();
        if let Some(since_ms) = stored.record.unreachable_since_ms {
            return (
                stored.record.remote_addresses.clone(),
                PublishedPageStateV1::KeeperNotAnswering {
                    computer,
                    since_ms,
                    pending: stored.record.pending_keeper,
                },
            );
        }
        if !stored.record.running {
            return (Vec::new(), PublishedPageStateV1::Stopped);
        }
        let state = stored
            .record
            .remote_state
            .clone()
            .unwrap_or(PublishedPageStateV1::GettingAddress);
        (stored.record.remote_addresses.clone(), state)
    }

    pub(super) async fn push_page_to_keeper(&mut self, page_id: &str) -> Result<(), String> {
        let (node_hex, request) = {
            let Some(stored) = self.pages.get(page_id) else {
                return Ok(());
            };
            let PageKeeperV1::PairedDevice { node_id, .. } = &stored.record.keeper else {
                return Ok(());
            };
            let req = match stored.record.pending_keeper {
                Some(PendingKeeperOpV1::Publish | PendingKeeperOpV1::Update) => {
                    let (Some(log), Some(editions), Some(snapshot)) = (
                        stored.journal.log,
                        stored.journal.encoded_editions(),
                        stored.journal.snapshot.as_ref(),
                    ) else {
                        return Err("page has no signed release to send".into());
                    };
                    KeeperRequest::Publish {
                        page_id: stored.record.id.clone(),
                        title: stored.record.title.clone(),
                        routes: stored.record.routes.clone(),
                        resume_on_restart: stored.record.resume_on_restart,
                        log,
                        editions,
                        snapshot: snapshot.bytes().to_vec(),
                    }
                }
                Some(PendingKeeperOpV1::Stop) => KeeperRequest::Stop {
                    page_id: stored.record.id.clone(),
                },
                Some(PendingKeeperOpV1::Remove) => KeeperRequest::Remove {
                    page_id: stored.record.id.clone(),
                },
                None if stored.record.running => KeeperRequest::Status {
                    page_id: stored.record.id.clone(),
                },
                None => return Ok(()),
            };
            (node_id.clone(), req)
        };

        let peer = parse_hex32(&node_hex).map_err(|error| error.to_string())?;
        let Some(host) = self.sync_host.clone() else {
            let stored = self.pages.get_mut(page_id).expect("checked");
            if stored.record.unreachable_since_ms.is_none() {
                stored.record.unreachable_since_ms = Some(now_ms());
            }
            save_record(&stored.journal.root, &stored.record)?;
            return Ok(());
        };

        match call_keeper(&host, peer, &request).await {
            Ok(KeeperReply::Report(KeeperPageReport { addresses, state })) => {
                let stored = self.pages.get_mut(page_id).expect("checked");
                stored.record.pending_keeper = None;
                stored.record.unreachable_since_ms = None;
                stored.record.remote_addresses = addresses;
                stored.record.remote_state = Some(state);
                save_record(&stored.journal.root, &stored.record)?;
                Ok(())
            }
            Ok(KeeperReply::Removed) => Ok(()),
            Ok(KeeperReply::Refused { reason }) | Err(KeeperCallError::Refused(reason)) => {
                Err(reason)
            }
            Err(KeeperCallError::Unreachable(_)) => {
                let stored = self.pages.get_mut(page_id).expect("checked");
                if stored.record.unreachable_since_ms.is_none() {
                    stored.record.unreachable_since_ms = Some(now_ms());
                }
                save_record(&stored.journal.root, &stored.record)?;
                Ok(())
            }
        }
    }

    pub async fn sync_paired_keepers(&mut self) {
        if let Some(host) = self.sync_host.clone()
            && !self.retired_remote.is_empty()
        {
            let mut remaining = Vec::new();
            for item in std::mem::take(&mut self.retired_remote) {
                let sent = match parse_hex32(&item.node_id) {
                    Ok(peer) => call_keeper(
                        &host,
                        peer,
                        &KeeperRequest::Remove {
                            page_id: item.page_id.clone(),
                        },
                    )
                    .await
                    .is_ok(),
                    Err(_) => true,
                };
                if !sent {
                    remaining.push(item);
                }
            }
            self.retired_remote = remaining;
            let _ = save_retired(&self.root.join(RETIRED_FILE), &self.retired_remote);
        }
        let ids: Vec<String> = self
            .pages
            .iter()
            .filter(|(_, p)| {
                matches!(p.record.keeper, PageKeeperV1::PairedDevice { .. })
                    && (p.record.pending_keeper.is_some() || p.record.running)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            let _ = self.push_page_to_keeper(&id).await;
        }
    }

    pub(super) async fn handle_keeper_request(
        &mut self,
        peer: [u8; 32],
        request: KeeperRequest,
    ) -> KeeperReply {
        if !self.settings.accept_paired {
            return KeeperReply::Refused {
                reason: "this computer is set not to keep published pages for paired devices"
                    .into(),
            };
        }
        let peer_prefix = &hex32(&peer)[..16];
        match request {
            KeeperRequest::Publish {
                page_id,
                title,
                routes,
                resume_on_restart,
                log,
                editions,
                snapshot,
            } => {
                let slot_key = format!("k_{peer_prefix}_{page_id}");
                if snapshot.len() as u64 > self.settings.max_keeper_page_bytes {
                    return KeeperReply::Refused {
                        reason: "page exceeds this keeper's size limit".into(),
                    };
                }
                if !self.kept_for_peers.contains_key(&slot_key)
                    && self.kept_for_peers.len() >= self.settings.max_keeper_pages
                {
                    return KeeperReply::Refused {
                        reason: "this keeper has reached its published-pages limit".into(),
                    };
                }
                if let Err(reason) = self.check_local_routes(&routes) {
                    return KeeperReply::Refused { reason };
                }
                let decoded = match PublishedSnapshotV1::decode(&snapshot) {
                    Ok(s) => s,
                    Err(reason) => return KeeperReply::Refused { reason },
                };
                if let Err(reason) = validate_public_snapshot(&decoded) {
                    return KeeperReply::Refused { reason };
                }
                let folder = self.root.join("keeper-pages").join(&slot_key);
                if let Some(existing) = self.kept_for_peers.get_mut(&slot_key) {
                    if existing.record.routes != routes {
                        stop_active(&mut existing.active).await;
                    }
                    if let Err(reason) =
                        existing.journal.accept_verified(log, &editions, &snapshot)
                    {
                        return KeeperReply::Refused { reason };
                    }
                    if let Some(reason) = shelve_journal(&existing.journal, &existing.shelf).await {
                        return KeeperReply::Refused { reason };
                    }
                    existing.record.title = title;
                    existing.record.routes = routes;
                    existing.record.resume_on_restart = resume_on_restart;
                    existing.record.running = true;
                } else {
                    let mut journal = match Journal::open(folder.clone()) {
                        Ok(j) => j,
                        Err(reason) => return KeeperReply::Refused { reason },
                    };
                    if let Err(reason) = journal.accept_verified(log, &editions, &snapshot) {
                        let _ = std::fs::remove_dir_all(&folder);
                        return KeeperReply::Refused { reason };
                    }
                    let shelf = if self.settings.shared_address {
                        Arc::clone(&self.shared_shelf)
                    } else {
                        Arc::new(Shelf::new(MemoryBackend::new()))
                    };
                    if let Some(reason) = shelve_journal(&journal, &shelf).await {
                        let _ = std::fs::remove_dir_all(&folder);
                        return KeeperReply::Refused { reason };
                    }
                    let record = PageRecordV1 {
                        version: 1,
                        id: page_id,
                        title,
                        keeper: PageKeeperV1::ThisComputer,
                        routes,
                        running: true,
                        resume_on_restart,
                        pending_keeper: None,
                        unreachable_since_ms: None,
                        remote_addresses: Vec::new(),
                        remote_state: None,
                    };
                    self.kept_for_peers.insert(
                        slot_key.clone(),
                        StoredPage {
                            record,
                            journal,
                            shelf,
                            active: BTreeMap::new(),
                            verification_error: None,
                        },
                    );
                }
                let mut taken = self.kept_for_peers.remove(&slot_key).expect("present");
                if taken.active.is_empty() {
                    self.activate_local_routes(&slot_key, &mut taken);
                }
                let _ = save_record(&folder, &taken.record);
                let (addresses, state) = self.local_addresses_and_state(&taken);
                self.kept_for_peers.insert(slot_key, taken);
                KeeperReply::Report(KeeperPageReport { addresses, state })
            }
            KeeperRequest::Stop { page_id } => {
                let slot_key = format!("k_{peer_prefix}_{page_id}");
                let Some(stored) = self.kept_for_peers.get_mut(&slot_key) else {
                    return KeeperReply::Report(KeeperPageReport {
                        addresses: Vec::new(),
                        state: PublishedPageStateV1::Stopped,
                    });
                };
                stop_active(&mut stored.active).await;
                stored.record.running = false;
                if self.settings.shared_address
                    && let Some(log) = stored.journal.log
                {
                    self.shared_shelf.keep_only(|entry| *entry != log);
                }
                let _ = save_record(&stored.journal.root, &stored.record);
                KeeperReply::Report(KeeperPageReport {
                    addresses: Vec::new(),
                    state: PublishedPageStateV1::Stopped,
                })
            }
            KeeperRequest::Remove { page_id } => {
                let slot_key = format!("k_{peer_prefix}_{page_id}");
                if let Some(mut removed) = self.kept_for_peers.remove(&slot_key) {
                    stop_active(&mut removed.active).await;
                    if self.settings.shared_address
                        && let Some(log) = removed.journal.log
                    {
                        self.shared_shelf.keep_only(|entry| *entry != log);
                    } else if let Some(tor) = &self.tor {
                        let _ = tor.remove_service(&onion_nickname(&slot_key));
                    }
                    let _ = std::fs::remove_dir_all(&removed.journal.root);
                }
                KeeperReply::Removed
            }
            KeeperRequest::Status { page_id } => {
                let slot_key = format!("k_{peer_prefix}_{page_id}");
                let Some(stored) = self.kept_for_peers.get(&slot_key) else {
                    return KeeperReply::Refused {
                        reason: "keeper does not hold this page".into(),
                    };
                };
                let (addresses, state) = self.local_addresses_and_state(stored);
                KeeperReply::Report(KeeperPageReport { addresses, state })
            }
        }
    }
}
