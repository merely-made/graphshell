//! Updates to installed packs: a pack's folder holds a newer signed release of it.

use std::path::{Path, PathBuf};

use document_host::mod_loader::{AdmissionLevel, AdmittedPack, Grants, admit_lua_pack};
use proofs::Hash;
use serde::{Deserialize, Serialize};

use super::{Installed, Level, PackHost, lock};
use crate::release::{Judgement, PACK_RELEASE_FILE, Release, UpdatePolicy};
use crate::store::write_whole;

const POLICY_FILE: &str = "updates.json";
const VERSIONS_DIR: &str = "versions";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Version {
    digest: String,
    release: Option<Release>,
}

impl Version {
    pub(super) fn label(&self) -> String {
        match &self.release {
            Some(release) => release.version.to_string(),
            None => self.digest.clone(),
        }
    }
}

/// An update waiting for the person. The version they let in keeps running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpdate {
    pub release: Release,
    pub digest: String,
    /// Permissions the installed version does not have.
    pub added: Vec<String>,
    pub why: String,
}

#[derive(Serialize, Deserialize)]
struct Policy {
    policy: UpdatePolicy,
}

impl PackHost {
    pub(super) fn saved_policy(&self) -> UpdatePolicy {
        let path = self.directory.join(POLICY_FILE);
        match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Policy>(&bytes) {
                Ok(saved) => saved.policy,
                Err(error) => {
                    self.note(format!("{POLICY_FILE} is unreadable, so updates ask: {error}"));
                    UpdatePolicy::Ask
                },
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => UpdatePolicy::default(),
            Err(_) => UpdatePolicy::Ask,
        }
    }

    pub fn update_policy(&self) -> UpdatePolicy {
        lock(&self.state).policy
    }

    /// Choose what updates do, and look again under the new choice.
    pub fn set_update_policy(&self, policy: UpdatePolicy) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(&Policy { policy }).map_err(|e| e.to_string())?;
        write_whole(&self.directory.join(POLICY_FILE), &text).map_err(|e| e.to_string())?;
        lock(&self.state).policy = policy;
        self.check_updates();
        Ok(())
    }

    /// Look in every pack's folder for a newer release, and apply what may apply.
    /// Returns the packs that were updated.
    pub fn check_updates(&self) -> Vec<String> {
        let packs: Vec<(String, Installed)> = lock(&self.state)
            .installed
            .iter()
            .map(|(id, pack)| (id.clone(), pack.clone()))
            .collect();
        packs
            .into_iter()
            .filter(|(id, pack)| self.check_update(id, pack))
            .map(|(id, _)| id)
            .collect()
    }

    fn check_update(&self, id: &str, pack: &Installed) -> bool {
        lock(&self.state).updates.remove(id);
        let Some((found, release)) = self.offered(id, pack) else {
            return false;
        };
        let Some(current) = &pack.release else {
            return false;
        };
        let granted = lock(&self.registry)
            .lua_pack(id)
            .map(|pack| pack.manifest.grants.clone())
            .unwrap_or_default();
        let added = added_grants(&granted, &found.manifest.grants);
        let digest = found.content.digest().to_oci();
        let judged = match current.judge(&release, &added, self.update_policy()) {
            Judgement::Apply if pack.declined.as_ref() == Some(&digest) => {
                Judgement::Ask("you went back from it".into())
            },
            judged => judged,
        };
        let update = |why| PendingUpdate {
            release,
            digest,
            added,
            why,
        };
        match judged {
            Judgement::Never => false,
            Judgement::Apply => {
                let update = update(String::new());
                match self.switch(id, &update) {
                    Ok(()) => true,
                    Err(why) => {
                        lock(&self.state).updates.insert(
                            id.to_string(),
                            PendingUpdate {
                                why: format!("it did not load: {why}"),
                                ..update
                            },
                        );
                        false
                    },
                }
            },
            Judgement::Ask(why) => {
                lock(&self.state).updates.insert(id.to_string(), update(why));
                false
            },
        }
    }

    /// The signed release now in the pack's folder, when it is a different one
    /// in the line the person let in.
    fn offered(&self, id: &str, pack: &Installed) -> Option<(AdmittedPack, Release)> {
        let current = pack.release.as_ref()?;
        if pack.level != Level::Conformant {
            return None;
        }
        let found = admit_lua_pack(&pack.root, AdmissionLevel::Conformant).ok()?;
        if pack.digest.as_ref() == Some(&found.content.digest().to_oci())
            || found.manifest.mod_id != id
        {
            return None;
        }
        let file = pack.root.join(PACK_RELEASE_FILE);
        let release = Release::read(&file, found.content.manifest()).ok()??;
        (release.name == id && release.same_line(current)).then_some((found, release))
    }

    /// The person accepts the waiting update, exactly as it was shown to them.
    pub fn accept_update(&self, id: &str) -> Result<(), String> {
        let update = lock(&self.state)
            .updates
            .get(id)
            .cloned()
            .ok_or_else(|| format!("no update is waiting for {id}"))?;
        self.switch(id, &update)
    }

    fn switch(&self, id: &str, update: &PendingUpdate) -> Result<(), String> {
        let old = self.installed(id)?;
        let next = Installed {
            digest: Some(update.digest.clone()),
            release: Some(update.release.clone()),
            previous: version_of(&old),
            declined: None,
            ..old.clone()
        };
        self.replace(id, &old, &next, &next.root)
    }

    /// Return to the version the last update replaced. What it leaves stays on
    /// offer and does not apply again by itself.
    pub fn go_back(&self, id: &str) -> Result<(), String> {
        let old = self.installed(id)?;
        let to = old
            .previous
            .clone()
            .ok_or_else(|| format!("{id} has no earlier version"))?;
        let kept = self.unpack(&to.digest)?;
        let next = Installed {
            digest: Some(to.digest),
            release: to.release,
            previous: None,
            declined: old.digest.clone(),
            ..old.clone()
        };
        self.replace(id, &old, &next, &kept)?;
        self.check_update(id, &next);
        Ok(())
    }

    fn installed(&self, id: &str) -> Result<Installed, String> {
        let state = lock(&self.state);
        state.installed.get(id).cloned().ok_or_else(|| format!("no pack {id}"))
    }

    fn replace(
        &self,
        id: &str,
        old: &Installed,
        next: &Installed,
        from: &Path,
    ) -> Result<(), String> {
        let running = lock(&self.registry).lua_pack(id).map(|pack| pack.root.clone());
        self.unload(id)?;
        let result = self.load_from(next, from);
        if let Err(why) = &result {
            // Its folder may already hold the update, so fall back to the kept copy.
            let restored = self
                .load_from(old, running.as_deref().unwrap_or(&old.root))
                .or_else(|why| self.load_kept(old, why));
            let mut state = lock(&self.state);
            match restored {
                Ok(_) => drop(state.failures.insert(id.to_string(), why.clone())),
                Err(why) => state.held.push((old.clone(), why)),
            }
        }
        self.save_list(&lock(&self.state));
        result.map(drop)
    }

    /// The pack's folder no longer holds what was let in. When what it holds is
    /// a release in the same line, keep running the version let in.
    pub(super) fn load_kept(&self, pack: &Installed, why: String) -> Result<String, String> {
        let (Some(digest), Some(release)) = (&pack.digest, &pack.release) else {
            return Err(why);
        };
        if self.offered(&release.name, pack).is_none() {
            return Err(why);
        }
        let kept = self.unpack(digest).map_err(|lost| format!("{why}; {lost}"))?;
        self.load_from(pack, &kept)
    }

    /// Write a kept pack out as a folder the loader can read. The loader checks
    /// it against the digest again.
    fn unpack(&self, digest: &str) -> Result<PathBuf, String> {
        let content = self.store.open(digest)?;
        let hash = Hash::parse(digest).map_err(|error| error.to_string())?;
        let root = self.directory.join(VERSIONS_DIR).join(hash.to_hex());
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(|error| error.to_string())?;
        }
        for (path, bytes) in content.files() {
            write_whole(&root.join(path), bytes).map_err(|error| format!("{path}: {error}"))?;
        }
        Ok(root)
    }

    /// Reloading a pack whose folder holds a signed update follows the update
    /// rule, so it cannot take new permissions unseen.
    pub(super) fn reload_as_update(&self, id: &str) -> bool {
        let Ok(pack) = self.installed(id) else {
            return false;
        };
        let offered = self.offered(id, &pack).is_some();
        if offered {
            self.check_update(id, &pack);
        }
        offered
    }

    /// Remove unpacked copies that nothing runs from. The store still has them.
    pub(super) fn tidy_versions(&self) {
        let running: Vec<PathBuf> = {
            let registry = lock(&self.registry);
            let state = lock(&self.state);
            let ids = state.installed.keys();
            ids.filter_map(|id| Some(registry.lua_pack(id)?.root.clone())).collect()
        };
        let copies = std::fs::read_dir(self.directory.join(VERSIONS_DIR));
        for copy in copies.into_iter().flatten().flatten() {
            if !running.contains(&copy.path()) {
                if let Err(error) = std::fs::remove_dir_all(copy.path()) {
                    tracing::warn!(%error, "could not remove an old command pack copy");
                }
            }
        }
    }

    /// Remember who signed the pack a person has just let in, and leave alone
    /// one that was let in before: a signature added since proves nothing.
    pub(super) fn note_release(&self, id: &str) {
        let Some((from, manifest)) = lock(&self.registry)
            .lua_pack(id)
            .map(|pack| (pack.root.clone(), pack.content.manifest().to_vec()))
        else {
            return;
        };
        let mut state = lock(&self.state);
        let Some(pack) = state.installed.get_mut(id) else {
            return;
        };
        let kept_copy = from != pack.root;
        let mut problem = None;
        if !kept_copy {
            pack.release = match Release::read(&from.join(PACK_RELEASE_FILE), &manifest) {
                Ok(Some(release)) if release.name == id => Some(release),
                Ok(Some(release)) => {
                    problem = Some(format!("the signature is for {}", release.name));
                    None
                },
                Ok(None) => None,
                Err(why) => {
                    problem = Some(why);
                    None
                },
            };
            state.updates.remove(id);
        }
        self.save_list(&state);
        drop(state);
        if let Some(why) = problem {
            self.note(format!("{id} is treated as unsigned: {why}"));
        }
    }

    /// Packs that must stay in the store: the ones let in and the ones to go back to.
    pub(super) fn digests_in_use(&self) -> Vec<String> {
        let state = lock(&self.state);
        let packs = state.installed.values().chain(state.held.iter().map(|(pack, _)| pack));
        packs
            .flat_map(|pack| {
                let previous = pack.previous.as_ref().map(|version| version.digest.clone());
                pack.digest.clone().into_iter().chain(previous)
            })
            .collect()
    }
}

fn version_of(pack: &Installed) -> Option<Version> {
    Some(Version {
        digest: pack.digest.clone()?,
        release: pack.release.clone(),
    })
}

fn added_grants(now: &Grants, next: &Grants) -> Vec<String> {
    let classes = next.classes.iter().filter(|class| !now.classes.contains(class));
    let commands = next.commands.iter().filter(|command| !now.commands.contains(command));
    classes.map(|class| format!("{class:?}")).chain(commands.cloned()).collect()
}
