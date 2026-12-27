use scenograph::{PublicSourceRevision, SourceBinding};
use scenomise::projection::ProjectionDataset;

#[derive(Clone, Debug, Eq, PartialEq)]
struct DatasetId {
    source: SourceBinding,
    revision: PublicSourceRevision,
}

impl DatasetId {
    fn of(dataset: &ProjectionDataset) -> Self {
        Self {
            source: dataset.source.clone(),
            revision: dataset.revision.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingSave {
    dataset: Option<DatasetId>,
    generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveAck {
    Current,
    EarlierDataset,
    EarlierDraft,
}

impl PendingSave {
    pub fn sent(dataset: Option<&ProjectionDataset>, generation: u64) -> Self {
        Self {
            dataset: dataset.map(DatasetId::of),
            generation,
        }
    }

    pub fn acknowledge(&self, dataset: Option<&ProjectionDataset>, generation: u64) -> SaveAck {
        if self.dataset != dataset.map(DatasetId::of) {
            SaveAck::EarlierDataset
        } else if self.generation != generation {
            SaveAck::EarlierDraft
        } else {
            SaveAck::Current
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn dataset(resource: &str, revision: &str) -> ProjectionDataset {
        ProjectionDataset {
            source: SourceBinding {
                authority: "local-device".into(),
                domain: "notes".into(),
                resource: resource.into(),
            },
            revision: revision.into(),
            fields: BTreeMap::new(),
            occurrences: Vec::new(),
        }
    }

    #[test]
    fn a_save_acknowledges_only_the_editor_it_was_sent_from() {
        let notes = dataset("graph:notes", "rev-1");
        let sent = PendingSave::sent(Some(&notes), 3);
        assert_eq!(sent.acknowledge(Some(&notes), 3), SaveAck::Current);
        assert_eq!(
            sent.acknowledge(Some(&notes), 4),
            SaveAck::EarlierDraft,
            "the same dataset reloaded is another draft"
        );
        assert_eq!(
            sent.acknowledge(Some(&dataset("graph:tasks", "rev-1")), 4),
            SaveAck::EarlierDataset
        );
        assert_eq!(
            sent.acknowledge(Some(&dataset("graph:notes", "rev-2")), 3),
            SaveAck::EarlierDataset,
            "a new revision is another dataset"
        );
        assert_eq!(sent.acknowledge(None, 3), SaveAck::EarlierDataset);
    }

    #[test]
    fn a_save_without_a_dataset_is_current_until_one_loads() {
        let sent = PendingSave::sent(None, 0);
        assert_eq!(sent.acknowledge(None, 0), SaveAck::Current);
        assert_eq!(
            sent.acknowledge(Some(&dataset("graph:notes", "rev-1")), 1),
            SaveAck::EarlierDataset
        );
    }
}
