// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Capability grants: Guarded/Grant model, grant-scoped linking, engine + component loading.

use super::*;
use crate::mod_loader::InstallRecord;

/// Outcome of a guarded single-turn run (P2.2).
#[derive(Debug)]
pub enum Guarded {
    /// The turn completed normally.
    Completed,
    /// The turn was contained — an epoch deadline cancelled a runaway loop, or a
    /// `StoreLimits` cap denied an unbounded allocation. Carries the trap text.
    /// The host thread survived either way.
    Trapped(String),
}

/// Run a single `kind` turn with `mem_bytes` of memory and `epoch_deadline_ticks` per call,
/// and say whether it finished or was contained. The host survives either way: the §11.2
/// proof ("Wasm isolation without quotas is incomplete isolation").
pub async fn run_guarded(
    component_path: &Path,
    kind: &str,
    mem_bytes: usize,
    epoch_deadline_ticks: u64,
) -> wasmtime::Result<Guarded> {
    let engine = guarded_engine()?;
    let (mut store, bindings) = build_instance(
        &engine,
        component_path,
        seed_dom(),
        &Grant::allow_all(),
        Budget {
            mem_bytes,
            epoch_deadline_ticks,
            ..Budget::interactive()
        },
        None,
    )?;
    let ev = Event {
        kind: kind.to_string(),
        payload: String::new(),
    };
    // The guest's own answer is irrelevant here: only completed or trapped.
    let outcome = guarded(&mut store, |store| bindings.call_activate(store)).and_then(|()| {
        guarded(&mut store, |store| bindings.call_handle_event(store, &ev)).map(drop)
    });
    Ok(match outcome {
        Ok(()) => Guarded::Completed,
        Err(e) => Guarded::Trapped(format!("{e}")),
    })
}

/// A capability's resolved permission. Mirrors `kernel::permissions::Permission`
/// (`Allow < Prompt < Deny`); the kernel five-scope → `Grant` mapping is a thin
/// P2.5 adapter in the caller (the content actor), so `document-host` needs no
/// graph-kernel dependency (§11.4: the policy lives here, the resolution is input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapPermission {
    Allow,
    Prompt,
    Deny,
}

/// Which `mere:script` application capabilities a script is granted. The WASI
/// runtime floor is always linked (a std guest needs it); these gate the
/// application imports. A `Deny` (or, for P2, a `Prompt`) omits the import, so a
/// component that *requires* it fails to instantiate — the secure default the probe
/// proved (§10.4): unimported means unreachable.
#[derive(Clone, Debug)]
pub struct Grant {
    pub log: CapPermission,
    pub document: CapPermission,
    /// Network egress (`net.fetch`, §11.7-7). Powerful — defaults to denied
    /// everywhere except an explicit grant; a script importing `net` fails to
    /// instantiate unless this is `Allow`.
    pub net: CapPermission,
}

impl Grant {
    /// Derive this world's import grant from a participant's structural caps —
    /// the wasm grant bridge as **the import-level face of the one grant**
    /// (participant gate B3). Each capability interface maps to a path under
    /// `doc/` (`doc/log`, `doc/document`, `doc/net`); an interface is linked
    /// only when the provider covers its path for the subject, so an
    /// ungranted import fails at instantiation exactly as a hand-written
    /// Deny does. The same derivation shape as the piccolo lane's (B2):
    /// one authority, per-lane faces.
    pub fn from_authority(
        provider: &impl servitor::AuthorityProvider,
        subject: servitor::Subject,
    ) -> Self {
        use servitor::{Cap, Mode};
        // The `doc/` paths are hierarchical scopes, so they cover by segment
        // prefix. A path that fails to parse denies rather than propagating:
        // an unrepresentable capability is one the provider cannot have
        // granted, and this lane is fail-closed by construction.
        let allow = |path: &str, mode: Mode| match Cap::scope(path) {
            Ok(cap) if provider.covers(subject, &cap, mode) => CapPermission::Allow,
            _ => CapPermission::Deny,
        };
        Self {
            log: allow("doc/log", Mode::Write),
            document: allow("doc/document", Mode::Write),
            net: allow("doc/net", Mode::Write),
        }
    }

    /// Everything the document-core world offers (including `net`).
    pub fn allow_all() -> Self {
        Self {
            log: CapPermission::Allow,
            document: CapPermission::Allow,
            net: CapPermission::Allow,
        }
    }

    /// `log` only — the document (inspect/apply) and network capabilities denied.
    pub fn deny_document() -> Self {
        Self {
            log: CapPermission::Allow,
            document: CapPermission::Deny,
            net: CapPermission::Deny,
        }
    }

    /// The granted application-capability interface names (the `caps.granted()`
    /// discovery answer, §11.4).
    pub fn granted_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        if self.log == CapPermission::Allow {
            names.push("mere:script/log".to_string());
        }
        if self.document == CapPermission::Allow {
            names.push("mere:script/document-host".to_string());
        }
        if self.net == CapPermission::Allow {
            names.push("mere:script/net".to_string());
        }
        names
    }
}

/// Link the WASI floor (always) plus exactly the granted `mere:script` imports.
/// Only `Allow` links; `Deny`/`Prompt` omit. (A `Prompt` must be resolved to
/// Allow/Deny before instantiation by the caller; P2 omits it conservatively.)
pub(crate) fn link_with_grant(
    linker: &mut Linker<Guest<ScriptHost>>,
    grant: &Grant,
) -> wasmtime::Result<()> {
    guest_sandbox::link_wasi(linker, Floor::Interactive)?;
    // `caps` is always linked — it reports the grant, it is not itself a capability
    // (§11.4), so even a maximally-denied instance can discover it has nothing.
    guest_sandbox::link_caps(linker)?;
    if grant.log == CapPermission::Allow {
        guest_sandbox::link_log(linker)?;
    }
    if grant.document == CapPermission::Allow {
        crate::mere::script::document_host::add_to_linker::<_, HasSelf<ScriptHost>>(linker, |g| {
            &mut g.data
        })?;
    }
    if grant.net == CapPermission::Allow {
        crate::mere::script::net::add_to_linker::<_, HasSelf<ScriptHost>>(linker, |g| &mut g.data)?;
    }
    Ok(())
}

/// Load a `document-core` component. `pin` is the mod's install record (mod
/// projects D4): with one, the file's bytes are read once, checked against the
/// record (the pinned component hash for a `.wasm`, the host-built hash for a
/// `.cwasm`) and loaded from those same bytes. Without one a `.wasm` loads from
/// the file and a `.cwasm` is refused: a foreign `.cwasm` is never deserialized.
pub(crate) fn load_component(
    engine: &Engine,
    path: &Path,
    pin: Option<&InstallRecord>,
) -> wasmtime::Result<Component> {
    let is_cwasm = path.extension().and_then(|e| e.to_str()) == Some("cwasm");
    match pin {
        None if is_cwasm => Err(wasmtime::Error::msg(format!(
            "{}: a .cwasm loads only against its install record (hash of a host build)",
            path.display()
        ))),
        None => Component::from_file(engine, path),
        Some(record) => {
            let bytes = std::fs::read(path)?;
            if is_cwasm {
                record.verify_cwasm(&bytes).map_err(wasmtime::Error::new)?;
                // SAFETY: the bytes hash to the `.cwasm` this host built from an
                // admitted component (`DocumentScriptRuntime::build_cwasm`) with a
                // config-matching engine; nothing else reaches `deserialize`.
                unsafe { Component::deserialize(engine, &bytes) }
            } else {
                record.verify_component(&bytes).map_err(wasmtime::Error::new)?;
                Component::new(engine, &bytes)
            }
        },
    }
}

/// Ahead-of-time compile a `document-core` `.wasm` component to a `.cwasm` byte blob
/// (P2.6): Cranelift runs *here* (build time), not at `attach`. Write the bytes to a
/// `.cwasm` file and load it with [`DocumentScript::attach`], which `deserialize`s
/// with codegen off. Load the result only through an install record
/// (`DocumentScriptRuntime::build_cwasm`, [`DocumentScript::attach_pinned`]). The blob is a per-target build artifact — never commit it.
pub fn precompile_to_cwasm(component_path: &Path) -> wasmtime::Result<Vec<u8>> {
    precompile_bytes(&std::fs::read(component_path)?)
}

/// [`precompile_to_cwasm`] over component bytes already read (and hash-checked).
///
/// # Errors
///
/// The compiler's error for bytes that are not a component.
pub fn precompile_bytes(component: &[u8]) -> wasmtime::Result<Vec<u8>> {
    let engine = guarded_engine()?;
    Component::new(&engine, component)?.serialize()
}

/// Build a `document-core` instance over `dom` on `engine` (from [`guarded_engine`]),
/// linking exactly the granted imports and the WASI floor, each call under `budget`.
/// Returns the store and bindings **before** `activate`. Fails if the component requires
/// an import the grant omitted (the runtime-enforced boundary).
pub(crate) fn build_instance(
    engine: &Engine,
    component_path: &Path,
    dom: ScriptedDom,
    grant: &Grant,
    budget: Budget,
    pin: Option<&InstallRecord>,
) -> wasmtime::Result<(GuestStore<ScriptHost>, DocumentCore)> {
    let component = load_component(engine, component_path, pin)?;
    let mut linker = Linker::new(engine);
    link_with_grant(&mut linker, grant)?;
    let granted = grant.granted_names();
    let mut store = GuestStore::new(engine, Floor::Interactive, budget, granted, new_host(dom))?;
    let bindings = guarded(&mut store, |store| {
        DocumentCore::instantiate_async(store, &component, &linker)
    })?;
    Ok((store, bindings))
}

/// Try to instantiate (and `activate`) the component under `grant`. Succeeds only
/// if every import the component *requires* is granted; a denied required
/// capability makes instantiation fail — the capability boundary, enforced by the
/// runtime, not by host convention. The seed DOM + granted names are wired so the
/// guest (and a future `caps.granted()`) see exactly what was allowed.
pub async fn instantiate_with_grant(component_path: &Path, grant: &Grant) -> wasmtime::Result<()> {
    let engine = guarded_engine()?;
    let (mut store, bindings) = build_instance(
        &engine,
        component_path,
        seed_dom(),
        grant,
        Budget::interactive(),
        None,
    )?;
    guarded(&mut store, |store| bindings.call_activate(store))?;
    Ok(())
}
