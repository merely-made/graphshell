use crate::TreeGeometry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FormeLimits {
    pub members: usize,
    pub remembered_ids: usize,
    pub depth: usize,
}

impl Default for FormeLimits {
    fn default() -> Self {
        Self {
            members: 256,
            remembered_ids: 1024,
            depth: 32,
        }
    }
}

impl FormeLimits {
    pub const MAX_DEPTH: usize = 127;

    pub fn validate_config(self) -> Result<(), String> {
        if self.members == 0 || self.remembered_ids == 0 {
            return Err("Workbench tile and remembered ID limits must be positive".into());
        }
        if self.members > self.remembered_ids {
            return Err("Workbench tile limit exceeds remembered ID limit".into());
        }
        if self.depth > Self::MAX_DEPTH {
            return Err(format!(
                "Workbench supports at most {} split levels",
                Self::MAX_DEPTH
            ));
        }
        Ok(())
    }

    pub(crate) fn check_ids(self, count: usize) -> Result<(), String> {
        if count > self.remembered_ids {
            return Err(format!(
                "Workbench remembered tile ID limit reached ({})",
                self.remembered_ids
            ));
        }
        Ok(())
    }

    pub(crate) fn check_members(self, count: usize) -> Result<(), String> {
        if count > self.members {
            return Err(format!("Workbench tile limit reached ({})", self.members));
        }
        Ok(())
    }

    pub(crate) fn validate(
        self,
        geometry: Option<&TreeGeometry>,
        documents: &BTreeMap<Uuid, Uuid>,
    ) -> Result<HashSet<Uuid>, String> {
        self.validate_config()?;
        let mut views = HashSet::new();
        if let Some(geometry) = geometry {
            let mut pending = vec![(geometry, 0)];
            while let Some((node, depth)) = pending.pop() {
                if depth > self.depth {
                    return Err(format!(
                        "Workbench split depth limit reached ({})",
                        self.depth
                    ));
                }
                match node {
                    TreeGeometry::Stack { members, active } => {
                        validate_stack(members, *active, &mut views)?;
                        self.check_members(views.len())?;
                    },
                    TreeGeometry::Split { children, .. } => {
                        validate_shares(children.iter().map(|branch| branch.fraction))?;
                        pending.extend(children.iter().map(|b| (&b.node, depth + 1)));
                    },
                }
            }
        }
        if documents
            .iter()
            .any(|(view, document)| view.is_nil() || documents.contains_key(document))
        {
            return Err("Invalid workbench document binding".into());
        }
        Ok(views)
    }
}
pub(crate) fn validate_stack(
    members: &[Uuid],
    active: usize,
    views: &mut HashSet<Uuid>,
) -> Result<(), String> {
    if members.is_empty() || active >= members.len() {
        return Err("invalid tab stack".into());
    }
    for &view in members {
        if !views.insert(view) {
            return Err("duplicate view in forme".into());
        }
    }
    Ok(())
}

pub(crate) fn validate_shares(shares: impl ExactSizeIterator<Item = f32>) -> Result<(), String> {
    if shares.len() < 2 {
        return Err("invalid split".into());
    }
    let mut total = 0.;
    for share in shares {
        if !share.is_finite() || share <= 0. {
            return Err("invalid split share".into());
        }
        total += share;
    }
    if !total.is_finite() {
        return Err("invalid split shares".into());
    }
    Ok(())
}
