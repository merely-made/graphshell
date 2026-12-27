use std::sync::{Arc, Mutex};

use muniment::Seq;

use super::Graph;
use super::capture::{CapturedDelta, DeltaRecorder};
use super::source_time::{SourceExtent, SourceTime};
pub(crate) use mere::model::author::Author;
#[cfg(test)]
pub(crate) use mere::model::author::AuthorKind;

pub type AttributedDelta = mere::model::Attributed<CapturedDelta>;

pub type GraphJournal = mere::session::SessionJournal<Graph>;

impl SourceTime for GraphJournal {
    type Cursor = Seq;
    type Snapshot = Graph;

    fn source_extent(&self) -> SourceExtent<Self::Cursor> {
        SourceExtent {
            earliest: self.earliest_cursor(),
            current: self.live_cursor(),
        }
    }

    fn source_ticks(&self, max_points: usize) -> Vec<Self::Cursor> {
        self.sequence_ticks(max_points)
    }

    fn source_snapshot(&self, cursor: &Self::Cursor) -> Option<Self::Snapshot> {
        self.snapshot_at(*cursor).ok().flatten()
    }
}

pub fn journal_capture_hook() -> (Arc<Mutex<GraphJournal>>, DeltaRecorder) {
    let journal = Arc::new(Mutex::new(GraphJournal::new()));
    let sink = Arc::clone(&journal);
    let hook: DeltaRecorder = Arc::new(move |delta| {
        if let Ok(mut journal) = sink.lock() {
            journal.record(delta.clone());
        }
    });
    (journal, hook)
}

#[cfg(test)]
#[path = "journal/tests.rs"]
mod tests;

pub type ReplayPoint = mere::session::ReplayPoint<Graph>;
