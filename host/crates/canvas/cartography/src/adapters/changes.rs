use std::fmt;

pub use scenomise::history::{
    Change, ComparedFields, Comparison, OccurrenceChange, RELATIONSHIP_FIELDS, RelationshipChange,
    RevisionChanges, RevisionView, classify_revisions,
};
pub use scenomise::host_dataset::{
    HOST_DATASET_SCHEMA_V2, HostDatasetRevisionV2, HostDatasetV2, parse_host_history,
};

use crate::adapters::matrix::ReadingAxis;
use crate::reading::{ActorScope, GraphReadingProfile, ReadingEmphasis};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangesReadingError {
    NotAChangesReading { reading: String },
    NoRevision { index: usize },
}

impl fmt::Display for ChangesReadingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAChangesReading { reading } => {
                write!(f, "reading {reading} does not compare adjacent revisions")
            },
            Self::NoRevision { index } => write!(f, "the history has no revision {index}"),
        }
    }
}

impl std::error::Error for ChangesReadingError {}

pub fn read_changes(
    profile: &GraphReadingProfile,
    history: &HostDatasetV2,
) -> Result<RevisionChanges, ChangesReadingError> {
    read_changes_at(profile, history, history.revisions.len() - 1)
}

pub fn read_changes_at(
    profile: &GraphReadingProfile,
    history: &HostDatasetV2,
    index: usize,
) -> Result<RevisionChanges, ChangesReadingError> {
    if profile.actor_scope != ActorScope::AdjacentRevision
        || profile.emphasis != ReadingEmphasis::Change
    {
        return Err(ChangesReadingError::NotAChangesReading {
            reading: profile.id.clone(),
        });
    }
    history
        .changes_at(index)
        .ok_or(ChangesReadingError::NoRevision { index })
}

impl<'a> ReadingAxis<'a> {
    pub fn of_history(
        authority: &'a str,
        record: &'a str,
        profile: &'a GraphReadingProfile,
        focus: Option<&'a str>,
        history: &'a HostDatasetV2,
        label_field: &'a str,
    ) -> Self {
        let current = history.current();
        let previous = history
            .revisions
            .len()
            .checked_sub(2)
            .map(|index| RevisionView::from(&history.revisions[index]));
        Self {
            authority,
            record,
            profile,
            focus,
            dataset: &current.dataset,
            relationships: &current.relationships,
            previous,
            label_field,
        }
    }
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod tests;
