// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Event-driven shared mere panel over one admitted endpoint. SessionDriver
//! owns wire correlation and resource validation; this adapter sequences the
//! sessions, graph and optional archive readings and never owns a store.
use crate::{
    route as mere_route,
    wire::{MERE_ARCHIVE, MERE_GRAPH, MERE_SESSIONS},
};
use chirograph::{
    CapabilityProfile, ContentHash, EndpointDescriptor, ProjectionSession, ProjectionSnapshot,
    ProtocolVersion,
};
use graphshell_client::core::Outcome;
use graphshell_client::driver::Advance;
use graphshell_client::{MountedScene, ResolvedContent, SessionDriver};
use mere_view::{
    HostAction, MereViewModel, MereViewRequest, MergeOption, MergeRequest, StatusNote, ViewStatus,
};
use sceno::InstanceId;
use std::collections::{BTreeMap, HashMap, VecDeque};
#[derive(Clone)]
enum Task {
    Mount(usize),
    Resolve(ProjectionSession, InstanceId, ContentHash),
    Invoke(MereViewRequest),
    RecordAction {
        key: String,
        target: graphshell_client::ActionDraftTarget,
        action: chirograph::AdvertisedAction,
        command: hest::Invocation,
    },
    Media(ProjectionSession, InstanceId),
    /// A pending merge card's material in the sessions projection.
    MergeMedia(ProjectionSession, InstanceId),
}
pub struct MereRouteSession {
    /// The admitted application this panel reads as. The owner discloses
    /// only that application's own parallel view state.
    application: String,
    driver: SessionDriver,
    indices: Vec<usize>,
    sessions: ProjectionSession,
    graph: ProjectionSession,
    archive: Option<ProjectionSession>,
    tasks: VecDeque<Task>,
    current: Option<Task>,
    cards: HashMap<ContentHash, Vec<u8>>,
    outbox: Vec<Vec<u8>>,
    model: MereViewModel,
    notice: Option<String>,
    closed: bool,
    primary: Option<MountedScene>,
    saved_view: incipit::view::ViewIntent,
    saved_attention: incipit::view::AttentionState,
    read_only: bool,
    material: Option<crate::wire::SessionGraphV1>,
    /// The material hydrated once, for the view to draw.
    source: Option<mere_view::GraphSource>,
    stamp: u64,
    /// A reader writes nothing back: every reading is read-only to it.
    reader: bool,
    records: HashMap<String, chirograph::PortableCardV1>,
    inspected: Option<String>,
    transient_layout: Option<String>,
    /// The pending merge the owner discloses, and the choices made on it here
    /// so far, by conflict key. Choices stay with this panel until Apply.
    merge: Option<crate::wire::PendingMergeV1>,
    merge_choices: BTreeMap<String, MergeOption>,
}

impl MereRouteSession {
    /// Select a disclosed record for inspection without saving attention.
    pub fn inspect_record(&mut self, key: &str) -> Result<(), String> {
        if !self.records.contains_key(key) {
            return Err("The record is no longer disclosed.".into());
        }
        self.inspected = Some(key.to_owned());
        Ok(())
    }

    /// This device's attention for the view, kept apart from the arrangement.
    pub fn saved_attention(&self) -> &incipit::view::AttentionState {
        &self.saved_attention
    }
}

/// The panel over a native admitted stream: `graphshell_client::pump`
/// carries its wire items (transport agnosticism note, T3), as a browser's data
/// channel does. A failure is the panel's own (`fail`), so the pump goes on
/// only while the panel is open.
impl graphshell_client::ItemDriven for MereRouteSession {
    fn take_outgoing(&mut self) -> Vec<Vec<u8>> {
        MereRouteSession::take_outgoing(self)
    }

    fn on_item(&mut self, item: &[u8]) -> Result<(), String> {
        MereRouteSession::on_item(self, item);
        if !self.closed {
            return Ok(());
        }
        Err(match &self.model.status {
            ViewStatus::Unavailable(note) => note.message.clone(),
            _ => "The resident mere is unavailable.".into(),
        })
    }
}

#[cfg(test)]
#[path = "route_session/busy_tests.rs"]
mod busy_tests;

#[path = "route_session/progress.rs"]
mod progress;

#[path = "route_session/operations.rs"]
mod operations;

#[path = "route_session/source.rs"]
mod source;

#[cfg(test)]
#[path = "route_session/source_tests.rs"]
mod source_tests;
