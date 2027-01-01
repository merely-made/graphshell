use super::*;
use crate::PinnedView;
use pandect::{GraphRevision, ResourceDigest};
use scenotime::EngineRevision;

#[derive(Clone, Debug)]
pub(super) struct SceneEngine {
    counter: u64,
    revision: GraphRevision,
}

fn engine_revision(revision: &GraphRevision) -> EngineRevision {
    EngineRevision {
        session: revision.session.as_uuid().to_string(),
        cursor: revision.cursor.0,
        digest: revision.digest.clone(),
    }
}

impl<B: Backend> MereHost<B> {
    pub fn show_pinned(&mut self, pin: PinnedView) -> Result<Option<PinnedView>, MereHostError> {
        if pin.session() != self.graph_session.id() {
            return Err(MereHostError::WrongSession);
        }
        self.reset_served_registry();
        Ok(self.pin.replace(pin))
    }

    pub fn follow_live(&mut self) -> Option<PinnedView> {
        let pin = self.pin.take();
        if pin.is_some() {
            self.reset_served_registry();
        }
        pin
    }

    pub fn pinned(&self) -> Option<&PinnedView> {
        self.pin.as_ref()
    }

    pub fn pinned_resource_digest(&self) -> Result<&ResourceDigest, MereHostError> {
        let pin = self.pin.as_ref().ok_or(MereHostError::NotPinned)?;
        Ok(pin.resource_digest()?)
    }

    pub(super) fn scene_graph(&self) -> &Graph {
        self.pin
            .as_ref()
            .map_or_else(|| self.graph_session.graph(), PinnedView::graph)
    }

    pub fn scene_engine_revision(&self) -> Result<EngineRevision, MereHostError> {
        Ok(engine_revision(&self.scene_revision()?))
    }

    pub fn live_engine_revision(&self) -> Result<EngineRevision, MereHostError> {
        Ok(engine_revision(&self.graph_session.live_revision()?))
    }

    fn scene_revision(&self) -> Result<GraphRevision, MereHostError> {
        match &self.pin {
            Some(pin) => Ok(pin.revision_identity()),
            None => Ok(self.graph_session.live_revision()?),
        }
    }

    pub(super) fn stamp_scene(&mut self) -> Result<EngineRevision, MereHostError> {
        let revision = self.scene_revision()?;
        if self.scene_engine.as_ref().is_some_and(|stamped| {
            stamped.counter == self.projection_revision && stamped.revision != revision
        }) {
            self.projection_revision = self.projection_revision.wrapping_add(1);
        }
        let stamped = engine_revision(&revision);
        self.scene_engine = Some(SceneEngine {
            counter: self.projection_revision,
            revision,
        });
        Ok(stamped)
    }

    pub(super) fn stale_reply(&self) -> Result<IntentResult, MereHostError> {
        Ok(IntentResult::stale_at_engine(
            SceneEpoch(self.projection_epoch),
            Revision(self.projection_revision),
            Some(self.live_engine_revision()?),
        ))
    }

    pub(super) fn engine_moved(&self) -> Result<bool, MereHostError> {
        let Some(stamped) = &self.scene_engine else {
            return Ok(false);
        };
        Ok(stamped.revision != self.graph_session.live_revision()?)
    }

    pub(super) fn live_target(&self, target: NodeKey) -> Option<NodeKey> {
        match &self.pin {
            Some(pin) => {
                let id = pin.graph().get_node(target)?.id;
                self.graph().get_node_key_by_id(id)
            },
            None => Some(target),
        }
    }

    fn reset_served_registry(&mut self) {
        *self
            .served_registry
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            cartography::canvas::ChannelRegistry::new();
    }
}

pub struct HistoricalGraphScene {
    pub snapshot: ProjectionSnapshot,
    resources: BTreeMap<ContentHash, Vec<u8>>,
}

impl HistoricalGraphScene {
    pub fn resource(&self, request: ResourceRequest) -> Result<ResourceResponse, MereHostError> {
        if request.session != self.snapshot.session {
            return Err(MereHostError::WrongSession);
        }
        let bytes = self
            .resources
            .get(&request.resource)
            .cloned()
            .ok_or(MereHostError::MissingResource)?;
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }
}

impl<B: Backend> MereHost<B> {
    pub fn historical_graph_scene(
        &mut self,
        cursor: u64,
        digest: Option<&str>,
        epoch: SceneEpoch,
    ) -> Result<HistoricalGraphScene, MereHostError> {
        let pin = self.graph_session.pin(kernel::graph::Seq(cursor))?;
        if digest.is_some_and(|expected| expected != pin.revision_identity().digest) {
            return Err(MereHostError::InvalidSnapshot(
                "The saved graph revision no longer matches the journal.".into(),
            ));
        }

        let live_registry = std::mem::take(&mut self.served_registry);
        let live_stamp = self.scene_engine.take();
        let live_revision = std::mem::replace(&mut self.projection_revision, 1);
        let live_resources = std::mem::take(&mut self.resources);
        let live_targets = std::mem::take(&mut self.instance_targets);
        let live_slots = std::mem::take(&mut self.instance_slots);
        let result = self.show_pinned(pin).and_then(|live_pin| {
            let result = self.build_snapshot(Some(epoch), chirograph::ProtocolVersion::V1_4);
            self.follow_live();
            self.pin = live_pin;
            result
        });
        self.served_registry = live_registry;
        self.scene_engine = live_stamp;
        self.projection_revision = live_revision;
        self.instance_targets = live_targets;
        self.instance_slots = live_slots;
        let resources = std::mem::replace(&mut self.resources, live_resources);
        result.map(|mut snapshot| {
            for offer in snapshot.presentation.offers.values_mut().flatten() {
                offer.semantics.actions.clear();
            }
            HistoricalGraphScene {
                snapshot,
                resources,
            }
        })
    }

    pub fn snapshot_in_epoch(
        &mut self,
        request: ProjectionRequest,
        epoch: SceneEpoch,
    ) -> Result<ProjectionSnapshot, MereHostError> {
        if request.session != self.session() || !request.version.supported() {
            return Err(MereHostError::WrongSession);
        }
        self.build_snapshot(Some(epoch), request.version)
    }
}

#[cfg(test)]
#[path = "mere_host_pin_tests.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "mere_host_arrangement_tests.rs"]
mod arrangement_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "mere_host_p7_arrangement_tests.rs"]
mod p7_arrangement_tests;

#[cfg(test)]
#[path = "mere_host_digest_tests.rs"]
mod digest_tests;

#[cfg(test)]
#[path = "mere_host_recovery_tests.rs"]
mod recovery_tests;
