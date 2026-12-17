// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The `authority-guest` component host (cycle breaks P3, D15 (h)).
//!
//! A domain's authority ships as a pure component: its world imports only `log` and exports
//! `domain-authority` (`describe`, `validate`, `admit`). The candidate crosses the boundary
//! as copied bytes in the format the guest declares. This crate loads the component,
//! enforces the budget, and returns a verdict. It knows no domain and no Mere type.
//!
//! Containment, and why each choice:
//!
//! * **Fuel, not time.** Every call gets [`Budget::fuel`] and no more. Fuel is deterministic,
//!   so two devices running the same component on the same candidate are cut off at the same
//!   place; a wall-clock watchdog is not.
//! * **A fresh instance per call.** A trap (fuel cut-off, panic, memory cap) leaves a
//!   component instance unable to be entered again, and a call that leaves state behind
//!   would let one candidate influence the next verdict. Instantiating from the
//!   pre-linked, once-compiled component costs 0.4 ms (spike), so each call runs in a new
//!   store and a trap needs no recovery: the next call is simply a new instance.
//! * **A closed WASI.** The Rust standard library on `wasm32-wasip2` imports WASI. The host
//!   links [`guest_sandbox`]'s pure floor and leaves its clock at zero, so the guest can read
//!   neither the time nor entropy, and an iteration order it takes from a hashed collection
//!   is the same on every device.
//! * **A trap is a refusal.** A cut-off, panic or memory cap is reported as
//!   [`Verdict::Trapped`]; the caller refuses the candidate. An authority never fails open.
//!
//! Compilation (Cranelift, about a second for a 7.5 MiB component) happens once per
//! [`AuthorityComponent::load`]. Nothing is deserialised from a stored artifact:
//! `Component::deserialize` is `unsafe` and trusts the bytes, so a precompiled file on disk
//! would let anyone who can write the data directory bypass the pinned component hash.

use std::time::{Duration, Instant};

pub use guest_sandbox::{MAX_COMPONENT_BYTES, engine_config, wasmtime};
use guest_sandbox::{Floor, Guest, GuestStore};
use wasmtime::Engine;
use wasmtime::component::Linker;

wasmtime::component::bindgen!({
    // The shared `mere:script` contract (one WIT, many worlds).
    path: "../wit",
    world: "authority-guest",
    exports: { default: async },
    with: { "mere:script/log": guest_sandbox::log },
});

use exports::mere::script::domain_authority::Claim as WitClaim;

/// The candidate format the resident encodes today.
pub const GRAPH_SNAPSHOT_AND_FACETS: &str = "mere.graph-snapshot-and-facets/json";

/// A graph in [`GRAPH_SNAPSHOT_AND_FACETS`]: one JSON object, `{"snapshot": ..., "facets": ...}`,
/// the kernel's snapshot and its facet store (a snapshot alone does not carry the facets).
/// The resident encodes candidates with it and a viewer pane feeds a viewer mod with it.
///
/// # Errors
///
/// The graph could not be serialised.
pub fn encode_graph_feed(graph: &kernel::graph::Graph) -> Result<Vec<u8>, String> {
    #[derive(serde::Serialize)]
    struct Feed<'a, S: serde::Serialize> {
        snapshot: &'a S,
        facets: &'a kernel::graph::NodeFacetStore,
    }
    let snapshot = graph.to_snapshot_at(0);
    serde_json::to_vec(&Feed { snapshot: &snapshot, facets: graph.facets() })
        .map_err(|error| format!("candidate encoding: {error}"))
}

/// What one call may spend. The defaults come from the P3 spike over the corpus of the seven
/// moving tests plus 571 tampers (Findings, "P3 spike"), with headroom for graphs larger than
/// the corpus: the corpus peaked at 1.74e9 fuel (about 101 ms), 6.6 MiB of memory and a
/// 296 KB candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Fuel per call: 2e10, 11 times the corpus maximum, about 1 s of guest time at the
    /// measured rate (3.9e8 fuel in 20 ms).
    pub fuel: u64,
    /// Memory a call's instance may hold: 128 MiB, 19 times the measured peak.
    pub memory_bytes: usize,
    /// The largest candidate (or before and after together) a call accepts: 16 MiB, 54
    /// times the corpus maximum. The guest decodes it into a graph several times that size.
    pub candidate_bytes: usize,
}

impl Budget {
    /// The least fuel an owner may give a domain's calls: 1e8, about 5 ms of guest time.
    pub const MIN_FUEL: u64 = 100_000_000;
    /// The most: 2e11, about 10 s of guest time on every save.
    pub const MAX_FUEL: u64 = 200_000_000_000;

    /// The default budget with `fuel` per call instead, within [`Self::MIN_FUEL`] and
    /// [`Self::MAX_FUEL`].
    pub fn with_fuel(fuel: u64) -> Result<Self, String> {
        if !(Self::MIN_FUEL..=Self::MAX_FUEL).contains(&fuel) {
            return Err(format!(
                "fuel per call runs from {} to {}, not {fuel}",
                Self::MIN_FUEL,
                Self::MAX_FUEL
            ));
        }
        Ok(Self { fuel, ..Self::default() })
    }
}

impl Budget {
    /// The sandbox's terms for one call. No deadline: this engine ticks no epoch, and a
    /// wall clock would cut two devices off at different places.
    fn sandbox(self) -> guest_sandbox::Budget {
        guest_sandbox::Budget {
            mem_bytes: self.memory_bytes,
            fuel: self.fuel,
            epoch_deadline_ticks: 1 << 40,
            log_lines: 64,
            ..guest_sandbox::Budget::pure()
        }
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            fuel: 20_000_000_000,
            memory_bytes: 128 * 1024 * 1024,
            candidate_bytes: 16 * 1024 * 1024,
        }
    }
}

/// What a guest claims (the WIT's `claim`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub domain: String,
    pub version: String,
    pub graph_format: String,
    /// Whether `admit` is a real check; when false it is never called.
    pub admission: bool,
    pub causal_history: bool,
}

impl From<WitClaim> for Claim {
    fn from(claim: WitClaim) -> Self {
        Self {
            domain: claim.domain,
            version: claim.version,
            graph_format: claim.graph_format,
            admission: claim.admission,
            causal_history: false,
        }
    }
}

/// A guest could not be loaded.
#[derive(Debug)]
pub enum LoadError {
    /// Over [`MAX_COMPONENT_BYTES`].
    TooLarge(usize),
    /// Not a component, or it does not fit the `authority-guest` world (an import beyond
    /// `log` and WASI, a missing export).
    Invalid(String),
    /// `describe` trapped or did not answer within the budget.
    Describe(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge(bytes) => write!(f, "component is {bytes} bytes, over {MAX_COMPONENT_BYTES}"),
            Self::Invalid(message) => write!(f, "not an authority-guest component: {message}"),
            Self::Describe(message) => write!(f, "describe failed: {message}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// The guest's answer to one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The candidate is admissible.
    Admitted,
    /// The guest refused it, with its text.
    Refused(String),
    /// The guest trapped (fuel, panic, memory) or the candidate was over budget before it
    /// ran. The caller refuses the candidate.
    Trapped(String),
}

impl Verdict {
    /// `Ok` when admitted; otherwise the refusal text, a trap prefixed so a client can tell it.
    pub fn into_result(self) -> Result<(), String> {
        match self {
            Self::Admitted => Ok(()),
            Self::Refused(message) => Err(message),
            Self::Trapped(message) => Err(format!("authority guest trapped: {message}")),
        }
    }
}

/// What one call cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub fuel: u64,
    /// The most memory the instance asked to hold, in bytes.
    pub peak_memory: usize,
    pub elapsed: Duration,
}

/// One compiled, linked authority component: cheap to call, safe to share between threads.
pub struct AuthorityComponent {
    engine: Engine,
    pre: AuthorityGuestPre<Guest<()>>,
    claim: Claim,
    budget: Budget,
    component_bytes: usize,
}

impl AuthorityComponent {
    /// An engine with fuel metering on, for [`Self::load`]. Share one between components.
    pub fn engine() -> wasmtime::Result<Engine> {
        let mut config = engine_config();
        config.consume_fuel(true);
        Engine::new(&config)
    }

    /// Compile `bytes` (the exact bytes a host verified), link the world, and call
    /// `describe` once under the budget. Compiles on the calling thread (about a second
    /// for a component of the divination validator's size).
    pub fn load(engine: &Engine, bytes: &[u8], budget: Budget) -> Result<Self, LoadError> {
        if bytes.len() > MAX_COMPONENT_BYTES {
            return Err(LoadError::TooLarge(bytes.len()));
        }
        let invalid = |error: wasmtime::Error| LoadError::Invalid(format!("{error:#}"));
        let component = guest_sandbox::compile(engine, bytes).map_err(invalid)?;
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Pure).map_err(invalid)?;
        guest_sandbox::link_log(&mut linker).map_err(invalid)?;
        let pre = AuthorityGuestPre::new(linker.instantiate_pre(&component).map_err(invalid)?).map_err(invalid)?;
        let mut loaded = Self {
            engine: engine.clone(),
            pre,
            claim: Claim {
                domain: String::new(),
                version: String::new(),
                graph_format: String::new(),
                admission: false,
                causal_history: false,
            },
            budget,
            component_bytes: bytes.len(),
        };
        let (claim, _) = loaded
            .call(|guest, store| {
                let authority = guest.mere_script_domain_authority();
                store.run_on(|store| authority.call_describe(store))
            })
            .map_err(|error| LoadError::Describe(error.to_string()))?;
        loaded.claim = claim.into();
        loaded.claim.causal_history = component.get_export_index(None, "causal-history").is_some();
        Ok(loaded)
    }

    /// What the guest claimed at load.
    pub fn claim(&self) -> &Claim {
        &self.claim
    }

    pub fn budget(&self) -> Budget {
        self.budget
    }

    /// The size of the component this was loaded from.
    pub fn component_bytes(&self) -> usize {
        self.component_bytes
    }

    /// Run one call in a fresh, fuel-limited, memory-capped instance.
    fn call<T>(
        &self,
        run: impl FnOnce(&AuthorityGuest, &mut GuestStore<()>) -> wasmtime::Result<T>,
    ) -> Result<(T, Metrics), wasmtime::Error> {
        let mut store =
            GuestStore::new(&self.engine, Floor::Pure, self.budget.sandbox(), Vec::new(), ())?;
        let started = Instant::now();
        // One budget covers the instantiation and the call.
        let guest = store.run(|store| self.pre.instantiate_async(store))?;
        let outcome = run(&guest, &mut store);
        let metrics = Metrics {
            fuel: store.fuel_used(),
            peak_memory: store.peak_memory(),
            elapsed: started.elapsed(),
        };
        outcome.map(|value| (value, metrics))
    }

    fn verdict(&self, result: Result<(Result<(), String>, Metrics), wasmtime::Error>) -> (Verdict, Metrics) {
        match result {
            Ok((Ok(()), metrics)) => (Verdict::Admitted, metrics),
            Ok((Err(message), metrics)) => (Verdict::Refused(message), metrics),
            Err(trap) => (Verdict::Trapped(format!("{trap:#}")), Metrics::default()),
        }
    }

    /// Whether the complete `candidate` is admissible, and what the call cost.
    pub fn validate_measured(&self, candidate: &[u8]) -> (Verdict, Metrics) {
        if candidate.len() > self.budget.candidate_bytes {
            return (
                Verdict::Trapped(format!(
                    "candidate is {} bytes, over the {} byte budget",
                    candidate.len(),
                    self.budget.candidate_bytes
                )),
                Metrics::default(),
            );
        }
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            store.run_on(|store| authority.call_validate(store, candidate))
        });
        self.verdict(result)
    }

    pub fn validate(&self, candidate: &[u8]) -> Verdict {
        self.validate_measured(candidate).0
    }

    /// The before/after check, when the claim says there is one. A guest without one admits.
    pub fn admit_measured(&self, before: &[u8], after: &[u8]) -> (Verdict, Metrics) {
        if !self.claim.admission {
            return (Verdict::Admitted, Metrics::default());
        }
        if before.len().saturating_add(after.len()) > self.budget.candidate_bytes {
            return (
                Verdict::Trapped("transition is over the candidate budget".into()),
                Metrics::default(),
            );
        }
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            store.run_on(|store| authority.call_admit(store, before, after))
        });
        self.verdict(result)
    }

    pub fn admit(&self, before: &[u8], after: &[u8]) -> Verdict {
        self.admit_measured(before, after).0
    }

    /// The guest's `log` output for one validation, for tests and diagnostics.
    pub fn validate_logged(&self, candidate: &[u8]) -> (Verdict, Vec<String>) {
        let mut logs = Vec::new();
        let result = self.call(|guest, store| {
            let authority = guest.mere_script_domain_authority();
            let verdict = store.run_on(|store| authority.call_validate(store, candidate));
            logs = store.logs().to_vec();
            verdict
        });
        (self.verdict(result).0, logs)
    }
}
