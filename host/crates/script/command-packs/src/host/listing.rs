use std::path::PathBuf;

use document_host::mod_loader::Contribution;

use super::updates::Version;
use super::{HeldPack, PackHost, PackListing, PackRow, display_name, lock};

impl PackHost {
    pub fn listing(&self) -> PackListing {
        let (installed, held) = {
            let state = lock(&self.state);
            let listed = state.installed.values().chain(state.held.iter().map(|(pack, _)| pack));
            let installed: Vec<PathBuf> = listed.map(|pack| pack.root.clone()).collect();
            let held = state.held.iter().map(|(pack, why)| HeldPack {
                root: pack.root.clone(),
                level: pack.level,
                why: why.clone(),
            });
            (installed, held.collect())
        };
        let mut available: Vec<PathBuf> = std::fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.join("mod.toml").is_file() && !installed.contains(path))
            .collect();
        available.sort();
        PackListing {
            rows: self.rows(),
            available,
            held,
            policy: self.update_policy(),
        }
    }

    pub fn rows(&self) -> Vec<PackRow> {
        let registry = lock(&self.registry);
        let state = lock(&self.state);
        state
            .installed
            .iter()
            .filter_map(|(id, installed)| {
                let pack = registry.lua_pack(id)?;
                let grants = &pack.manifest.grants;
                let mut parts: Vec<String> =
                    grants.classes.iter().map(|c| format!("{c:?}")).collect();
                parts.extend(grants.commands.iter().cloned());
                Some(PackRow {
                    id: id.clone(),
                    name: display_name(&pack.manifest.display_name, id),
                    level: installed.level,
                    paused: installed.paused,
                    digest: pack.content.digest().to_oci(),
                    status: registry
                        .get_status(id)
                        .map_or_else(|| "unknown".into(), |s| format!("{s:?}")),
                    commands: pack
                        .manifest
                        .contributes
                        .iter()
                        .filter_map(|c| match c {
                            Contribution::Command { id, label, .. } => {
                                Some(format!("{label} ({id})"))
                            },
                            _ => None,
                        })
                        .collect(),
                    grants: if parts.is_empty() {
                        "none".into()
                    } else {
                        parts.join(", ")
                    },
                    last_failure: state.failures.get(id).cloned(),
                    release: installed.release.clone(),
                    update: state.updates.get(id).cloned(),
                    previous: installed.previous.as_ref().map(Version::label),
                })
            })
            .collect()
    }
}
