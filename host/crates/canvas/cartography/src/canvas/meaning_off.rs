use super::Canvas;

pub(crate) enum MeaningSnapshot {}

#[derive(Default)]
pub(crate) struct MeaningState;

impl MeaningState {
    pub(crate) fn snapshot(&self) -> Option<&MeaningSnapshot> {
        None
    }

    pub(crate) fn forget_graph(&mut self) {}
}

impl Canvas {
    pub(crate) fn refresh_meaning(&mut self) -> bool {
        false
    }

    pub(crate) fn sync_meaning(&mut self) {}

    pub(crate) fn meaning_pending(&self) -> bool {
        false
    }
}
