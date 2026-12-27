use std::sync::mpsc::Receiver;

use armillary::{ActorHandle, Emitter, Wake, spawn};
use esp::embed::EmbedError;

use super::meaning::{MeaningRequest, MeaningSnapshot, compute_meaning};

pub(crate) struct MeaningUpdate {
    pub content_revision: u64,
    pub generation: u64,
    pub result: Result<MeaningSnapshot, EmbedError>,
}

pub(crate) struct MeaningActor {
    handle: ActorHandle<MeaningRequest>,
    updates: Receiver<MeaningUpdate>,
    inflight: Option<(u64, u64)>,
}

impl MeaningActor {
    pub fn spawn(wake: Wake) -> Self {
        let (handle, updates) = spawn(
            wake,
            |commands: Receiver<MeaningRequest>, out: Emitter<MeaningUpdate>| {
                while let Ok(request) = commands.recv() {
                    let (content_revision, generation) = request.tag();
                    let result = compute_meaning(request);
                    out.emit(MeaningUpdate {
                        content_revision,
                        generation,
                        result,
                    });
                }
            },
        );
        Self {
            handle,
            updates,
            inflight: None,
        }
    }

    pub fn request(&mut self, request: MeaningRequest) {
        let tag = request.tag();
        if self.inflight == Some(tag) {
            return;
        }
        if self.handle.command(request) {
            self.inflight = Some(tag);
        }
    }

    pub fn inflight(&self) -> Option<(u64, u64)> {
        self.inflight
    }

    pub fn drain(&mut self) -> Option<MeaningUpdate> {
        let mut latest = None;
        while let Ok(update) = self.updates.try_recv() {
            latest = Some(update);
        }
        if let Some(update) = &latest
            && self.inflight == Some((update.content_revision, update.generation))
        {
            self.inflight = None;
        }
        latest
    }
}
