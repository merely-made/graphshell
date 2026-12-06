// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::{State, View};
use cambium::{FileEvent, FileFilter, button, open_file};
use mere_overmap::owner_window::{Focus, RemoteControl, RemoteStatus, Request};

#[derive(Default)]
pub(super) struct Sources {
    pub status: RemoteStatus,
    pub origin: Option<String>,
    pub search: Option<String>,
    pub destinations: std::collections::BTreeMap<String, String>,
    manage: bool,
    import: bool,
    invite: bool,
}

impl Sources {
    pub fn reset(&mut self) {
        self.origin = None;
        self.search = None;
        self.destinations.clear();
        self.manage = false;
        self.import = false;
        self.invite = false;
    }
}

impl State {
    pub(super) fn update_remote_status(&mut self, status: RemoteStatus) {
        if let Some(source) = &self.remote.search {
            let has_reservoir = status.reservoirs.iter().any(|(id, _)| id == source);
            let lost_grant = self
                .remote
                .destinations
                .values()
                .any(|key| !status.sources.iter().any(|(id, _)| id == key));
            if !has_reservoir || lost_grant {
                self.remote.destinations.clear();
                self.nav.results = Some(Err("Invitation unavailable.".into()));
            }
        }
        self.remote.status = status;
    }
    pub(super) fn stop_remote_search(&mut self) {
        self.remote.destinations.clear();
        if self.remote.search.take().is_some() {
            self.request(Request::RemoteClear);
        }
    }
    pub(super) fn clear_local_scope(&mut self) {
        if self.nav.all
            && let Some(g) = &self.graph
        {
            self.request(Request::Search {
                focus: g.focus.clone(),
                query: String::new(),
            });
        }
        self.nav.all = false;
    }
    pub(super) fn remote_actions(&self, local: Option<Focus>) -> Vec<View> {
        use RemoteControl::*;
        if !self.remote.status.available {
            return vec![];
        }
        let toggle: View = Box::new(
            button("Search invitations", |s: &mut State, _| {
                s.remote.manage = !s.remote.manage
            })
            .attr("aria-expanded", self.remote.manage.to_string()),
        );
        if !self.remote.manage {
            return vec![toggle];
        }
        let on = self.remote.status.enabled;
        let mut rows: Vec<View> = vec![
            toggle,
            Box::new(button(
                if on {
                    "Stop offering remote search"
                } else {
                    "Offer read-only remote search"
                },
                move |s: &mut State, _| s.request(Request::RemoteControl(Enable(!on))),
            )),
            Box::new(button("Save my search contact", |s: &mut State, _| {
                s.request(Request::RemoteControl(ExportContact))
            })),
            Box::new(open_file(
                button("Add a search invitation", |s: &mut State, _| {
                    s.remote.import = true
                }),
                self.remote.import,
                FileFilter::extensions(["json"]),
                |s: &mut State, files: FileEvent| {
                    s.remote.import = false;
                    if let Some(file) = files.files.into_iter().next() {
                        s.request(Request::RemoteControl(Import(file.bytes)));
                    }
                },
            )),
        ];
        if on && let Some(focus) = local {
            rows.push(Box::new(open_file(
                button("Invite a reader for 7 days…", |s: &mut State, _| {
                    s.remote.invite = true
                }),
                self.remote.invite,
                FileFilter::extensions(["json"]),
                move |s: &mut State, files: FileEvent| {
                    s.remote.invite = false;
                    if let Some(file) = files.files.into_iter().next() {
                        s.request(Request::RemoteControl(Invite {
                            focus: focus.clone(),
                            contact: file.bytes,
                        }));
                    }
                },
            )));
        }
        for (key, guest) in &self.remote.status.issued {
            let key = key.clone();
            rows.push(Box::new(button(
                format!("Withdraw invitation: {guest}"),
                move |s: &mut State, _| s.request(Request::RemoteControl(Withdraw(key.clone()))),
            )));
        }
        rows
    }
}

pub(super) fn save(name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let Some(path) =
        cambium_genet_winit_host::choose_save_path("Save Mere search file", name, &["json"])
    else {
        return Ok(());
    };
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("Choose a new file name: {e}"))?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
