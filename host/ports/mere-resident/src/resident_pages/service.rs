use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use muniment::MemoryBackend;
use release_gateway::Shelf;
use site_model::PublishedSnapshotV1;
use site_model::published_pages::{
    PUBLISHED_PAGES_VERSION, PageKeeperV1, PageRouteName, PendingKeeperOpV1,
    PublishedPageAddressV1, PublishedPagePrepareV1, PublishedPageStateV1, PublishedPageSummaryV1,
    PublishedPagesStatusV1, valid_page_id,
};

use super::keeper::{KeeperRequest, call_keeper};
use super::routes::{
    ActiveRoute, TorProvider, default_tor_provider, offered_routes, start_requested_routes,
};
use super::storage::{
    PROVENANCE_SOURCE, PageRecordV1, RECORD_FILE, RETIRED_FILE, RetiredKeeperWork,
    SHARED_ONION_NAME, StoredPage, load_retired, mint_page_id, onion_nickname, open_and_shelve,
    save_record, save_retired, shelve_journal, stop_active, validate_public_snapshot,
};
use super::{I2pOpener, PageKeys, PublishedPagesSettings, VAULT_LOCKED_MESSAGE};
use crate::resident_devices::DeviceDirectorySource;
use crate::resident_releases::Journal;
use crate::settings::parse_hex32;
use crate::sync::personal_sync_host::PersonalSyncHost;

pub struct PublishedPagesService {
    pub(super) root: PathBuf,
    pub(super) this_computer: String,
    pub(super) settings: PublishedPagesSettings,
    pub(super) keys: Arc<dyn PageKeys>,
    pub(super) tor: Option<Arc<dyn TorProvider>>,
    pub(super) i2p: Option<I2pOpener>,
    pub(super) pages: BTreeMap<String, StoredPage>,
    pub(super) kept_for_peers: BTreeMap<String, StoredPage>,
    pub(super) retired_remote: Vec<RetiredKeeperWork>,
    pub(super) shared_shelf: Arc<Shelf<MemoryBackend>>,
    pub(super) shared_active: BTreeMap<PageRouteName, ActiveRoute>,
    pub(super) sync_host: Option<Arc<PersonalSyncHost>>,
    pub(super) directory: Option<DeviceDirectorySource>,
    pub(super) shut_down: bool,
}

impl PublishedPagesService {
    pub async fn open(
        root: PathBuf,
        this_computer: String,
        settings: PublishedPagesSettings,
        keys: Arc<dyn PageKeys>,
        i2p: Option<I2pOpener>,
    ) -> Result<Self, String> {
        let tor = default_tor_provider(root.join("tor"));
        Self::open_with_tor(root, this_computer, settings, keys, tor, i2p).await
    }

    pub async fn open_with_tor(
        root: PathBuf,
        this_computer: String,
        settings: PublishedPagesSettings,
        keys: Arc<dyn PageKeys>,
        tor: Option<Arc<dyn TorProvider>>,
        i2p: Option<I2pOpener>,
    ) -> Result<Self, String> {
        settings.validate()?;
        std::fs::create_dir_all(root.join("pages")).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(root.join("keeper-pages")).map_err(|error| error.to_string())?;
        let retired_remote = load_retired(&root.join(RETIRED_FILE)).unwrap_or_default();
        let mut service = Self {
            root,
            this_computer: if this_computer.trim().is_empty() {
                "this computer".into()
            } else {
                this_computer
            },
            settings,
            keys,
            tor,
            i2p,
            pages: BTreeMap::new(),
            kept_for_peers: BTreeMap::new(),
            retired_remote,
            shared_shelf: Arc::new(Shelf::new(MemoryBackend::new())),
            shared_active: BTreeMap::new(),
            sync_host: None,
            directory: None,
            shut_down: false,
        };
        service.load_directory("pages", false).await?;
        service.load_directory("keeper-pages", true).await?;
        Ok(service)
    }

    pub fn attach_personal_sync(
        &mut self,
        host: Arc<PersonalSyncHost>,
        directory: Option<DeviceDirectorySource>,
    ) {
        self.sync_host = Some(host);
        self.directory = directory;
    }

    #[must_use]
    pub fn is_shut_down(&self) -> bool {
        self.shut_down
    }

    #[must_use]
    pub fn is_vault_locked(&self) -> bool {
        self.keys.is_locked()
    }

    async fn load_directory(&mut self, subdir: &str, for_peer: bool) -> Result<(), String> {
        let dir = self.root.join(subdir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(());
        };
        let mut names = Vec::new();
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && let Some(name) = entry.file_name().to_str().map(str::to_owned)
            {
                names.push((name, entry.path()));
            }
        }
        names.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, folder) in names {
            let record_path = folder.join(RECORD_FILE);
            if !record_path.is_file() {
                continue;
            }
            let Ok(bytes) = std::fs::read(&record_path) else {
                continue;
            };
            let Ok(mut record) = serde_json::from_slice::<PageRecordV1>(&bytes) else {
                continue;
            };
            if record.version != 1 {
                continue;
            }
            let should_resume = record.running && record.resume_on_restart;
            if !should_resume {
                record.running = false;
            }
            let shelf = if self.settings.shared_address {
                Arc::clone(&self.shared_shelf)
            } else {
                Arc::new(Shelf::new(MemoryBackend::new()))
            };
            let (journal, verification_error) = open_and_shelve(&folder, &shelf).await;
            let mut stored = StoredPage {
                record,
                journal,
                shelf,
                active: BTreeMap::new(),
                verification_error,
            };
            if should_resume
                && stored.verification_error.is_none()
                && matches!(stored.record.keeper, PageKeeperV1::ThisComputer)
            {
                self.activate_local_routes(&key, &mut stored);
            }
            let _ = save_record(&folder, &stored.record);
            if for_peer {
                self.kept_for_peers.insert(key, stored);
            } else {
                self.pages.insert(key, stored);
            }
        }
        Ok(())
    }

    pub(super) fn activate_local_routes(&mut self, slot_key: &str, stored: &mut StoredPage) {
        let Some(log) = stored.journal.log else {
            stored.verification_error = Some("page has no signed release log".into());
            return;
        };
        if self.settings.shared_address {
            let shared_i2p = self.root.join("shared-i2p");
            let missing: Vec<PageRouteName> = stored
                .record
                .routes
                .iter()
                .filter(|r| !self.shared_active.contains_key(*r))
                .cloned()
                .collect();
            if !missing.is_empty() {
                let (started, problems) = start_requested_routes(
                    &missing,
                    SHARED_ONION_NAME,
                    &shared_i2p,
                    &self.shared_shelf,
                    None,
                    self.tor.as_ref(),
                    self.i2p.as_ref(),
                );
                self.shared_active.extend(started);
                if self.shared_active.is_empty() && !problems.is_empty() {
                    stored.verification_error = Some(problems.join("; "));
                }
            }
            return;
        }
        let onion_name = onion_nickname(slot_key);
        let (started, problems) = start_requested_routes(
            &stored.record.routes,
            &onion_name,
            &stored.journal.root,
            &stored.shelf,
            Some(log),
            self.tor.as_ref(),
            self.i2p.as_ref(),
        );
        stored.active = started;
        if stored.active.is_empty() && !problems.is_empty() {
            stored.verification_error = Some(problems.join("; "));
        } else {
            stored.verification_error = None;
        }
    }

    pub async fn publish_or_update(
        &mut self,
        prepare: PublishedPagePrepareV1,
        snapshot_bytes: Vec<u8>,
    ) -> Result<PublishedPageSummaryV1, String> {
        prepare.validate()?;
        if self.keys.is_locked() {
            return Err(VAULT_LOCKED_MESSAGE.into());
        }
        let snapshot = PublishedSnapshotV1::decode(&snapshot_bytes)?;
        validate_public_snapshot(&snapshot)?;
        if matches!(prepare.keeper, PageKeeperV1::ThisComputer) {
            self.check_local_routes(&prepare.routes)?;
        }
        let is_update = prepare
            .page_id
            .as_ref()
            .is_some_and(|id| self.pages.contains_key(id));
        let page_id = match prepare.page_id {
            Some(id) => {
                if !valid_page_id(&id) {
                    return Err("invalid page id".into());
                }
                id
            }
            None => mint_page_id()?,
        };
        let folder = self.root.join("pages").join(&page_id);
        let release_keys = self.keys.release_keys();
        let mut former_remote_node: Option<String> = None;
        if let Some(existing) = self.pages.get_mut(&page_id) {
            let keeper_changed = existing.record.keeper != prepare.keeper;
            if keeper_changed
                && let PageKeeperV1::PairedDevice { node_id, .. } = &existing.record.keeper
            {
                former_remote_node = Some(node_id.clone());
            }
            let routes_changed = existing.record.routes != prepare.routes || keeper_changed;
            if routes_changed {
                stop_active(&mut existing.active).await;
            }
            existing.journal.keep(&snapshot_bytes)?;
            if !existing.journal.signed() {
                existing
                    .journal
                    .sign_with_provenance(&release_keys, PROVENANCE_SOURCE, Vec::new())?;
            }
            existing.record.title = prepare.title;
            existing.record.keeper = prepare.keeper;
            existing.record.routes = prepare.routes;
            existing.record.resume_on_restart = prepare.resume_on_restart;
            existing.record.running = true;
            existing.verification_error = shelve_journal(&existing.journal, &existing.shelf).await;
        } else {
            let mut journal = Journal::open(folder.clone())?;
            journal.keep(&snapshot_bytes)?;
            journal.sign_with_provenance(&release_keys, PROVENANCE_SOURCE, Vec::new())?;
            let shelf = if self.settings.shared_address {
                Arc::clone(&self.shared_shelf)
            } else {
                Arc::new(Shelf::new(MemoryBackend::new()))
            };
            let verification_error = shelve_journal(&journal, &shelf).await;
            let record = PageRecordV1 {
                version: 1,
                id: page_id.clone(),
                title: prepare.title,
                keeper: prepare.keeper,
                routes: prepare.routes,
                running: true,
                resume_on_restart: prepare.resume_on_restart,
                pending_keeper: None,
                unreachable_since_ms: None,
                remote_addresses: Vec::new(),
                remote_state: None,
            };
            self.pages.insert(
                page_id.clone(),
                StoredPage {
                    record,
                    journal,
                    shelf,
                    active: BTreeMap::new(),
                    verification_error,
                },
            );
        }
        if let Some(old_node) = former_remote_node {
            let mut sent = false;
            if let (Some(host), Ok(peer)) = (&self.sync_host, parse_hex32(&old_node))
                && call_keeper(
                    host,
                    peer,
                    &KeeperRequest::Remove {
                        page_id: page_id.clone(),
                    },
                )
                .await
                .is_ok()
            {
                sent = true;
            }
            if !sent {
                self.retired_remote.push(RetiredKeeperWork {
                    node_id: old_node,
                    page_id: page_id.clone(),
                });
                let _ = save_retired(&self.root.join(RETIRED_FILE), &self.retired_remote);
            }
        }

        let is_local = matches!(
            self.pages[&page_id].record.keeper,
            PageKeeperV1::ThisComputer
        );
        if is_local {
            let mut taken = self.pages.remove(&page_id).expect("page inserted");
            taken.record.pending_keeper = None;
            taken.record.unreachable_since_ms = None;
            taken.record.remote_addresses.clear();
            taken.record.remote_state = None;
            if taken.active.is_empty() && taken.verification_error.is_none() {
                self.activate_local_routes(&page_id, &mut taken);
            }
            save_record(&folder, &taken.record)?;
            let summary = self.summarize(&taken);
            self.pages.insert(page_id, taken);
            Ok(summary)
        } else {
            let op = if is_update {
                PendingKeeperOpV1::Update
            } else {
                PendingKeeperOpV1::Publish
            };
            {
                let stored = self.pages.get_mut(&page_id).expect("page inserted");
                stored.record.pending_keeper = Some(op);
                save_record(&folder, &stored.record)?;
            }
            self.push_page_to_keeper(&page_id).await?;
            Ok(self.summarize(&self.pages[&page_id]))
        }
    }

    pub async fn stop(&mut self, page_id: &str) -> Result<PublishedPageSummaryV1, String> {
        let is_local = {
            let stored = self
                .pages
                .get_mut(page_id)
                .ok_or_else(|| format!("published page '{page_id}' was not found"))?;
            stop_active(&mut stored.active).await;
            stored.record.running = false;
            matches!(stored.record.keeper, PageKeeperV1::ThisComputer)
        };
        if is_local {
            if self.settings.shared_address
                && let Some(log) = self.pages[page_id].journal.log
            {
                self.shared_shelf.keep_only(|entry| *entry != log);
            }
            let stored = self.pages.get(page_id).expect("checked");
            save_record(&stored.journal.root, &stored.record)?;
            Ok(self.summarize(stored))
        } else {
            {
                let stored = self.pages.get_mut(page_id).expect("checked");
                stored.record.pending_keeper = Some(PendingKeeperOpV1::Stop);
                save_record(&stored.journal.root, &stored.record)?;
            }
            self.push_page_to_keeper(page_id).await?;
            Ok(self.summarize(&self.pages[page_id]))
        }
    }

    pub async fn start(&mut self, page_id: &str) -> Result<PublishedPageSummaryV1, String> {
        let mut taken = self
            .pages
            .remove(page_id)
            .ok_or_else(|| format!("published page '{page_id}' was not found"))?;
        taken.verification_error = shelve_journal(&taken.journal, &taken.shelf).await;
        if let Some(error) = &taken.verification_error {
            let err = error.clone();
            self.pages.insert(page_id.to_owned(), taken);
            return Err(err);
        }
        taken.record.running = true;
        if matches!(taken.record.keeper, PageKeeperV1::ThisComputer) {
            self.check_local_routes(&taken.record.routes)?;
            self.activate_local_routes(page_id, &mut taken);
            save_record(&taken.journal.root, &taken.record)?;
            let summary = self.summarize(&taken);
            self.pages.insert(page_id.to_owned(), taken);
            Ok(summary)
        } else {
            taken.record.pending_keeper = Some(PendingKeeperOpV1::Publish);
            save_record(&taken.journal.root, &taken.record)?;
            self.pages.insert(page_id.to_owned(), taken);
            self.push_page_to_keeper(page_id).await?;
            Ok(self.summarize(&self.pages[page_id]))
        }
    }

    pub async fn remove(&mut self, page_id: &str) -> Result<(), String> {
        let mut removed = self
            .pages
            .remove(page_id)
            .ok_or_else(|| format!("published page '{page_id}' was not found"))?;
        stop_active(&mut removed.active).await;
        if self.settings.shared_address
            && let Some(log) = removed.journal.log
        {
            self.shared_shelf.keep_only(|entry| *entry != log);
        } else if let Some(tor) = &self.tor {
            let _ = tor.remove_service(&onion_nickname(page_id));
        }
        if let PageKeeperV1::PairedDevice { node_id, .. } = &removed.record.keeper {
            let mut sent = false;
            if let (Some(host), Ok(peer)) = (&self.sync_host, parse_hex32(node_id))
                && call_keeper(
                    host,
                    peer,
                    &KeeperRequest::Remove {
                        page_id: page_id.to_owned(),
                    },
                )
                .await
                .is_ok()
            {
                sent = true;
            }
            if !sent {
                self.retired_remote.push(RetiredKeeperWork {
                    node_id: node_id.clone(),
                    page_id: page_id.to_owned(),
                });
                let _ = save_retired(&self.root.join(RETIRED_FILE), &self.retired_remote);
            }
        }
        match std::fs::remove_dir_all(&removed.journal.root) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!(
                "could not delete {}: {error}",
                removed.journal.root.display()
            )),
        }
    }

    pub async fn stop_route(&mut self, page_id: &str, route: &PageRouteName) -> Result<(), String> {
        let stored = self
            .pages
            .get_mut(page_id)
            .ok_or_else(|| format!("published page '{page_id}' was not found"))?;
        let active = stored
            .active
            .remove(route)
            .ok_or_else(|| format!("route '{}' is not running on '{page_id}'", route.as_str()))?;
        active.stop().await;
        Ok(())
    }

    pub async fn status(&self) -> PublishedPagesStatusV1 {
        let paired_keepers = self.read_paired_keepers().await;
        PublishedPagesStatusV1 {
            version: PUBLISHED_PAGES_VERSION,
            this_computer: self.this_computer.clone(),
            vault_locked: self.keys.is_locked(),
            shared_address: self.settings.shared_address,
            offered_routes: offered_routes(self.tor.as_ref(), self.i2p.as_ref()),
            paired_keepers,
            pages: self.pages.values().map(|p| self.summarize(p)).collect(),
        }
    }

    pub(super) fn summarize(&self, stored: &StoredPage) -> PublishedPageSummaryV1 {
        let head = stored.journal.chain.as_ref().map(|c| c.head());
        let snapshot_digest = stored
            .journal
            .snapshot
            .as_ref()
            .map_or([0u8; 32], |held| held.digest());
        let (addresses, state) = if let Some(err) = &stored.verification_error {
            (
                Vec::new(),
                PublishedPageStateV1::NotReachable {
                    reason: err.clone(),
                },
            )
        } else if matches!(stored.record.keeper, PageKeeperV1::ThisComputer) {
            self.local_addresses_and_state(stored)
        } else {
            self.remote_addresses_and_state(stored)
        };
        PublishedPageSummaryV1 {
            id: stored.record.id.clone(),
            title: stored.record.title.clone(),
            log: stored.journal.log,
            edition: head.map(|h| h.seq_num),
            snapshot_digest,
            published_ms: head.map(|h| h.body.provenance.created_ms),
            keeper: stored.record.keeper.clone(),
            routes: stored.record.routes.clone(),
            addresses,
            state,
            resume_on_restart: stored.record.resume_on_restart,
        }
    }

    pub(super) fn local_addresses_and_state(
        &self,
        stored: &StoredPage,
    ) -> (Vec<PublishedPageAddressV1>, PublishedPageStateV1) {
        if !stored.record.running {
            return (Vec::new(), PublishedPageStateV1::Stopped);
        }
        let Some(log) = stored.journal.log else {
            return (Vec::new(), PublishedPageStateV1::Saving);
        };
        let active_map = if self.settings.shared_address {
            &self.shared_active
        } else {
            &stored.active
        };
        let mut addresses = Vec::new();
        for route in &stored.record.routes {
            if let Some(active) = active_map.get(route) {
                addresses.push(active.address_status(log, self.settings.shared_address));
            }
        }
        let state = if addresses.iter().any(|addr| addr.reachable) {
            PublishedPageStateV1::Reachable
        } else if let Some(problem) = addresses.iter().find_map(|addr| addr.problem.clone()) {
            PublishedPageStateV1::NotReachable { reason: problem }
        } else {
            PublishedPageStateV1::GettingAddress
        };
        (addresses, state)
    }

    pub(super) fn check_local_routes(&self, routes: &[PageRouteName]) -> Result<(), String> {
        let offers = offered_routes(self.tor.as_ref(), self.i2p.as_ref());
        for route in routes {
            match offers.iter().find(|o| &o.route == route) {
                Some(offer) if offer.available => {}
                Some(offer) => {
                    return Err(offer
                        .unavailable_reason
                        .clone()
                        .unwrap_or_else(|| format!("{} is unavailable", route.label())));
                }
                None => {
                    return Err(format!(
                        "route '{}' is not available in this build",
                        route.as_str()
                    ));
                }
            }
        }
        Ok(())
    }

    pub async fn shutdown(&mut self) {
        self.shut_down = true;
        for stored in self.pages.values_mut() {
            stop_active(&mut stored.active).await;
        }
        for stored in self.kept_for_peers.values_mut() {
            stop_active(&mut stored.active).await;
        }
        stop_active(&mut self.shared_active).await;
    }
}
