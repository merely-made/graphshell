// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! ScriptHost store data + wasmtime host-trait impls and linker setup.

use super::*;

/// What this host keeps for one instance: the live DOM, its host-side revision and the
/// network backend with its bounds.
pub struct ScriptHost {
    pub(crate) dom: ScriptedDom,
    pub(crate) revision: u64,
    /// The injected network backend for `net.fetch` (§11.7-7). `None` = no backend
    /// (a `net.fetch` call returns an error); set by [`DocumentScript::attach`].
    pub(crate) fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
    /// The origin allowlist this instance's `net.fetch` may reach (§E1 origin-scoped
    /// net): exact hosts or `*.suffix` globs. Empty = reach nothing (a net-granted
    /// script with no declared origins is denied every fetch). The host enforces this
    /// at the `net.fetch` boundary *before* the backend runs, so `net` means "may
    /// reach these origins", not "open internet". Set by [`DocumentScript::attach`].
    pub(crate) net_origins: Vec<String>,
    /// `net.fetch` calls made in the current turn (§A6), reset to 0 at each turn start.
    pub(crate) fetches_this_turn: u32,
    /// The per-turn `net.fetch` cap; a call past it is refused. Set from `Quota` at
    /// [`DocumentScript::attach`]; [`new_host`] seeds the default for the turn drivers.
    pub(crate) max_fetches_per_turn: u32,
}

/// `net.fetch(request)` (§11.7-7): the fiber-async network capability. Sync-signature
/// to the guest, `async fn` here — a real turn suspends the fiber during I/O while the
/// host thread stays live. The real backend (netfetcher for http(s), errand for
/// smolweb) is supplied by the content actor when it wires `net`. Linked only under
/// the `net` grant, and gated here to the instance's origin allowlist (§E1): `net`
/// means "may reach these origins", so a cross-origin URL is refused before the
/// backend runs (closes the credentialed-SSRF / cross-origin-exfil channel).
impl crate::mere::script::net::Host for ScriptHost {
    async fn fetch(
        &mut self,
        req: crate::mere::script::net::Request,
    ) -> Result<crate::mere::script::net::Response, String> {
        // Per-turn rate cap first (§A6): bound how many fetches one turn can issue, so
        // a granted script cannot flood egress in a loop. Reset each turn.
        if self.fetches_this_turn >= self.max_fetches_per_turn {
            return Err(format!(
                "net.fetch: per-turn request limit reached ({})",
                self.max_fetches_per_turn
            ));
        }
        self.fetches_this_turn += 1;
        // Origin gate: the script may only reach its granted origins (default
        // same-origin), so a granted `net` cannot exfiltrate to or read an arbitrary
        // third-party host. Enforced before the backend is even consulted.
        if !host_in_origins(&req.url, &self.net_origins) {
            return Err(format!(
                "net.fetch: {} is outside this script's net origins",
                req.url
            ));
        }
        // Uncredentialed by contract (D8): a URL carrying userinfo never reaches the backend.
        if url_carries_credentials(&req.url) {
            return Err("net.fetch: URLs carrying credentials are refused".to_string());
        }
        // Call the injected backend (netfetcher/errand, supplied by the content actor).
        // Blocking on the turn's fiber: the host thread parks for the I/O, then the
        // fiber resumes with the result. No backend configured = an error to the guest.
        let fetcher = self
            .fetcher
            .as_ref()
            .ok_or_else(|| "net backend not configured".to_string())?;
        let resp = fetcher.fetch(&req.url)?;
        Ok(crate::mere::script::net::Response {
            status: resp.status,
            content_type: resp.content_type,
            body: resp.body,
        })
    }
}

/// The `inspect` capability: the guest calls this back during a turn to pull a
/// (scoped) copied snapshot of the live DOM. Only nodes in the view are nameable.
impl crate::mere::script::document_host::Host for ScriptHost {
    async fn inspect(
        &mut self,
        query: crate::mere::script::document::DocumentQuery,
    ) -> DocumentView {
        use crate::mere::script::document::DocumentQuery;
        match query {
            DocumentQuery::WholeDocument => dom_view::snapshot(&self.dom, self.revision),
            DocumentQuery::Subtree(id) => dom_view::snapshot_subtree(&self.dom, self.revision, id),
        }
    }
}

/// The result of driving a sequence of turns.
pub struct TurnLog {
    /// One human-readable line per turn (applied / rejected / declined).
    pub outcomes: Vec<String>,
    /// The guest's captured `log` output.
    pub guest_logs: Vec<String>,
    /// The final document, document order: `(id, kind, text)`.
    pub final_rows: Vec<(u64, String, String)>,
    /// The final revision.
    pub final_revision: u64,
}

/// This host's state over `dom` at revision 0, with no network backend.
pub(crate) fn new_host(dom: ScriptedDom) -> ScriptHost {
    ScriptHost {
        dom,
        revision: 0,
        fetcher: None,
        net_origins: Vec::new(),
        fetches_this_turn: 0,
        max_fetches_per_turn: DEFAULT_MAX_FETCHES_PER_TURN,
    }
}

/// Instantiate the `document-core` component at `component_path` over a seeded
/// live `ScriptedDom`, `activate` it, drive `(kind, payload)` turns applying each
/// returned batch against the live DOM + revision, `deactivate`, and report.
/// Async because exports are invoked via `call_async`.
pub async fn run_turns(component_path: &Path, turns: &[(&str, &str)]) -> wasmtime::Result<TurnLog> {
    let engine = guarded_engine()?;
    let (mut store, bindings) = build_instance(
        &engine,
        component_path,
        seed_dom(),
        &Grant::allow_all(),
        Budget::interactive(),
        None,
    )?;
    guarded(&mut store, |store| bindings.call_activate(store))?;

    let mut outcomes = Vec::new();
    for (kind, payload) in turns {
        let ev = Event {
            kind: (*kind).to_string(),
            payload: (*payload).to_string(),
        };
        match guarded(&mut store, |store| bindings.call_handle_event(store, &ev))? {
            Ok(batch) => {
                let cited = batch.expected_revision;
                let h = store.data_mut();
                let before = h.revision;
                match dom_view::apply(&mut h.dom, &mut h.revision, batch) {
                    Ok(new_rev) if new_rev == before => {
                        outcomes.push(format!("{kind}: no-op (rev unchanged at {new_rev})"))
                    },
                    Ok(new_rev) => {
                        outcomes.push(format!("{kind}: applied (cited {cited}) -> rev {new_rev}"))
                    },
                    Err(TurnError::RevisionConflict(cur)) => outcomes.push(format!(
                        "{kind}: revision-conflict (cited {cited}, current {cur})"
                    )),
                    Err(TurnError::UnknownNode(id)) => {
                        outcomes.push(format!("{kind}: unknown-node {id} (nothing applied)"))
                    },
                    Err(TurnError::Refused(why)) => {
                        outcomes.push(format!("{kind}: refused ({why})"))
                    },
                }
            },
            Err(TurnError::Refused(why)) => outcomes.push(format!("{kind}: declined ({why})")),
            Err(TurnError::RevisionConflict(cur)) => {
                outcomes.push(format!("{kind}: guest revision-conflict ({cur})"))
            },
            Err(TurnError::UnknownNode(id)) => {
                outcomes.push(format!("{kind}: guest unknown-node {id}"))
            },
        }
    }

    guarded(&mut store, |store| bindings.call_deactivate(store))?;

    let h = store.data();
    let view = dom_view::snapshot(&h.dom, h.revision);
    let final_rows = view
        .nodes
        .iter()
        .map(|n| (n.id, n.kind.clone(), n.text.clone()))
        .collect();
    Ok(TurnLog {
        outcomes,
        guest_logs: store.logs().to_vec(),
        final_rows,
        final_revision: h.revision,
    })
}
