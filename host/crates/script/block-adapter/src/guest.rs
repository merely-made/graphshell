// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
//! A guest component answering block adapter calls in process under wasmtime.

use crate::{
    AdapterError, Answer, BlockAdapter, BlockInput, Change, Claim, GuestView, Row, RunResult, ViewAsk,
    attrs, wit,
};
use block_host::{BlockGuestHost, Budget, Watchdog, guarded_engine, wasmtime, watchdog};
use std::collections::BTreeMap;
use std::sync::Mutex;
use wasmtime::Engine;

/// An engine with its watchdog; keep both alive as long as any adapter runs on the engine.
pub struct GuestEngine {
    pub engine: Engine,
    _watchdog: Watchdog,
}

impl GuestEngine {
    pub fn new() -> Result<Self, String> {
        let engine = guarded_engine().map_err(|e| e.to_string())?;
        let watchdog = watchdog(&engine);
        Ok(Self {
            engine,
            _watchdog: watchdog,
        })
    }
}

/// A guest component answering the pane's calls in process.
pub struct GuestAdapter {
    claim: Claim,
    host: Mutex<BlockGuestHost>,
}

impl GuestAdapter {
    /// Instantiate a component the caller has reviewed. `granted` is the powers the review
    /// approved. Pack review is the caller's: its signature, that `bytes` are the reviewed
    /// component, and that the `power:block-adapter` grant is held. The claim must name one
    /// class.
    pub fn attach(engine: &GuestEngine, bytes: &[u8], granted: &[String]) -> Result<Self, String> {
        Self::attach_with(engine, bytes, granted, Budget::pure())
    }

    /// [`attach`](Self::attach) with the host's own budget for each call.
    pub fn attach_with(
        engine: &GuestEngine,
        bytes: &[u8],
        granted: &[String],
        budget: Budget,
    ) -> Result<Self, String> {
        let mut host = BlockGuestHost::attach_bytes_blocking(
            &engine.engine,
            bytes,
            granted.to_vec(),
            budget,
        )
        .map_err(|e| e.to_string())?;
        let claim = host.describe().map_err(|e| e.to_string())?.try_into()?;
        Ok(Self {
            claim,
            host: Mutex::new(host),
        })
    }

    fn with<T>(
        &self,
        call: impl FnOnce(&mut BlockGuestHost) -> wasmtime::Result<Result<T, String>>,
    ) -> Answer<T> {
        let mut host = self.host.lock().map_err(|_| "The adapter is unavailable")?;
        match call(&mut host) {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(text)) => Err(AdapterError::Refused(text)),
            // A trap (deadline, memory) ends the turn; the adapter stays refused with its text.
            Err(trap) => Err(AdapterError::Refused(format!(
                "The block adapter stopped: {trap}"
            ))),
        }
    }
}

impl BlockAdapter for GuestAdapter {
    fn claim(&self) -> &Claim {
        &self.claim
    }

    fn rows(&self, block: &BlockInput) -> Answer<Vec<Row>> {
        let rows = self.with(|h| h.rows(block.into()))?;
        Ok(rows.into_iter().map(Row::from).collect())
    }

    fn choices(&self, block: &BlockInput, command: &str) -> Answer<Vec<Change>> {
        let changes = self.with(|h| h.choices(block.into(), command))?;
        Ok(changes.into_iter().map(Change::from).collect())
    }

    fn apply(
        &self,
        block: &BlockInput,
        command: &str,
        changes: &[Change],
    ) -> Answer<BTreeMap<String, String>> {
        let changes = changes.iter().map(wit::Change::from).collect();
        self.with(|h| h.apply(block.into(), command, changes))
            .map(attrs)
    }

    fn run(&self, block: &BlockInput, command: &str, arg: &str) -> Answer<RunResult> {
        self.with(|h| h.run(block.into(), command, arg))
            .map(RunResult::from)
    }

    fn view(&self, block: &BlockInput, ask: &ViewAsk) -> Answer<Option<GuestView>> {
        let view = self.with(|h| h.view(block.into(), ask.into()))?;
        GuestView::try_from(view)
            .map(Some)
            .map_err(AdapterError::Refused)
    }
}
