use mere::model::{JournalDelta, ResourceDelta};

use super::CapturedDelta;

impl From<CapturedDelta> for JournalDelta<CapturedDelta> {
    fn from(delta: CapturedDelta) -> Self {
        match delta {
            CapturedDelta::ReplaySetResourceRecordById {
                resource_id,
                record,
            } => Self::Resource(ResourceDelta::ReplaySetResourceRecordById {
                resource_id,
                record,
            }),
            CapturedDelta::ReplaySetResourceEdgesByIds {
                from_resource_id,
                to_resource_id,
                edges,
            } => Self::Resource(ResourceDelta::ReplaySetResourceEdgesByIds {
                from_resource_id,
                to_resource_id,
                edges,
            }),
            surface => Self::Surface(surface),
        }
    }
}

impl From<ResourceDelta> for CapturedDelta {
    fn from(delta: ResourceDelta) -> Self {
        match delta {
            ResourceDelta::ReplaySetResourceRecordById {
                resource_id,
                record,
            } => Self::ReplaySetResourceRecordById {
                resource_id,
                record,
            },
            ResourceDelta::ReplaySetResourceEdgesByIds {
                from_resource_id,
                to_resource_id,
                edges,
            } => Self::ReplaySetResourceEdgesByIds {
                from_resource_id,
                to_resource_id,
                edges,
            },
        }
    }
}

impl From<JournalDelta<CapturedDelta>> for CapturedDelta {
    fn from(delta: JournalDelta<CapturedDelta>) -> Self {
        match delta {
            JournalDelta::Resource(delta) => delta.into(),
            JournalDelta::Surface(delta) => delta,
        }
    }
}
