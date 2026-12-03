// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, you can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A history selection belongs to this admitted projection connection.

use super::*;
use graphshell_host::mere_host::HistoricalGraphScene;
use mere_overmap::graph_history::{
    FOLLOW_LIVE_INTENT, GraphRevisionSelectionV1, SHOW_GRAPH_REVISION_INTENT,
};

#[derive(Default)]
pub(super) struct GraphHistory {
    pub(super) scene: Option<HistoricalGraphScene>,
    epoch_mask: u64,
}

impl GraphHistory {
    pub(super) fn live_epoch(&self, epoch: SceneEpoch) -> SceneEpoch {
        SceneEpoch(epoch.0 ^ self.epoch_mask)
    }

    fn rotate_live_epoch(&mut self) {
        let old = self.epoch_mask;
        loop {
            self.epoch_mask = uuid::Uuid::new_v4().as_u64_pair().0;
            if self.epoch_mask != 0 && self.epoch_mask != old {
                break;
            }
        }
    }
}

pub(super) fn is_history_intent(intent: &IntentInvocation) -> bool {
    intent.session.0 == MERE_GRAPH
        && matches!(
            intent.intent.as_str(),
            SHOW_GRAPH_REVISION_INTENT | FOLLOW_LIVE_INTENT
        )
}

impl MereEndpoint {
    fn history_position(&self) -> (SceneEpoch, Revision) {
        if let Some(scene) = &self.history.scene {
            return (scene.snapshot.scene.epoch, scene.snapshot.scene.revision);
        }
        let (epoch, revision) = self.seen_graph;
        (self.history.live_epoch(epoch), revision)
    }

    pub(super) fn invoke_history(&mut self, intent: IntentInvocation) -> IntentResult {
        let (epoch, revision) = self.history_position();
        if intent.observed_epoch != epoch || intent.observed_revision != revision {
            return IntentResult::stale(epoch, revision);
        }
        if intent.target != InstanceId(0) {
            return IntentResult::Rejected {
                reason: "Select a revision on the session card.".into(),
            };
        }
        if intent.intent == FOLLOW_LIVE_INTENT {
            if self.history.scene.take().is_some() {
                self.history.rotate_live_epoch();
            }
            return IntentResult::Accepted;
        }
        let result = (|| {
            let selection: GraphRevisionSelectionV1 =
                chirograph::wire::decode(&intent.payload).map_err(|error| error.to_string())?;
            if selection.digest.is_none() {
                let shown_session = self
                    .history
                    .scene
                    .as_ref()
                    .and_then(|scene| scene.snapshot.scene.engine_revision.as_ref())
                    .and_then(|revision| uuid::Uuid::parse_str(&revision.session).ok())
                    .map_or(self.attached, SessionId);
                if selection.session != shown_session {
                    return Err("Select a cursor from this graph session.".into());
                }
            }
            let shared = Arc::clone(&self.shared);
            let app = self.app.clone();
            let epoch = SceneEpoch(uuid::Uuid::new_v4().as_u64_pair().0);
            let scene = run(async move {
                let host = shared.host(selection.session).await?;
                let mut host = host.lock().await;
                if host.graph_session().manifest().trashed.is_some() {
                    return Err("This graph session is in the trash.".into());
                }
                host.through(app, |host| {
                    host.historical_graph_scene(
                        selection.cursor,
                        selection.digest.as_deref(),
                        epoch,
                    )
                })
                .map_err(|error| error.to_string())
            })?;
            self.history.scene = Some(scene);
            Ok(())
        })();
        match result {
            Ok(()) => IntentResult::Accepted,
            Err(reason) => IntentResult::Rejected { reason },
        }
    }

    pub(super) fn authorize_live_graph_intent(
        &self,
        intent: &mut IntentInvocation,
    ) -> Result<(), IntentResult> {
        let (epoch, revision) = self.history_position();
        if self.history.scene.is_some() {
            return Err(IntentResult::stale(epoch, revision));
        }
        if self.history.epoch_mask != 0 {
            if intent.observed_epoch != epoch {
                return Err(IntentResult::stale(epoch, revision));
            }
            intent.observed_epoch = self.seen_graph.0;
        }
        Ok(())
    }

    pub(super) fn expose_live_graph_result(&self, result: IntentResult) -> IntentResult {
        match result {
            IntentResult::Stale {
                current_epoch,
                current_revision,
                current_engine_revision,
            } => IntentResult::stale_at_engine(
                self.history.live_epoch(current_epoch),
                current_revision,
                current_engine_revision,
            ),
            result => result,
        }
    }
}
