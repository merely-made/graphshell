use crate::limits::{validate_shares, validate_stack};
use crate::{Axis, FormeLimits, TreeBranch, TreeGeometry};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;
use uuid::Uuid;

const MAX_NESTED_SPLITS: usize = (FormeLimits::MAX_DEPTH - 7) / 4;

#[derive(Serialize, Deserialize)]
enum Stored {
    Stack {
        members: Vec<Uuid>,
        active: usize,
    },
    Split {
        axis: Axis,
        children: Vec<TreeBranch>,
    },
    Preorder(Vec<Entry>),
}

#[derive(Serialize, Deserialize)]
enum Entry {
    Stack { members: Vec<Uuid>, active: usize },
    Split { axis: Axis, shares: Vec<f32> },
}

pub fn serialize<S: Serializer>(
    geometry: &Option<TreeGeometry>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let Some(root) = geometry else {
        return serializer.serialize_none();
    };
    let mut pending = vec![(root, 0)];
    let mut max_depth = 0;
    while let Some((node, depth)) = pending.pop() {
        max_depth = max_depth.max(depth);
        if depth > FormeLimits::MAX_DEPTH {
            return Err(serde::ser::Error::custom(
                "Workbench exceeds supported nesting depth",
            ));
        }
        if let TreeGeometry::Split { children, .. } = node {
            pending.extend(children.iter().map(|b| (&b.node, depth + 1)));
        }
    }
    if max_depth <= MAX_NESTED_SPLITS {
        return serializer.serialize_some(root);
    }
    let mut entries = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        entries.push(match node {
            TreeGeometry::Stack { members, active } => Entry::Stack {
                members: members.clone(),
                active: *active,
            },
            TreeGeometry::Split { axis, children } => {
                pending.extend(children.iter().rev().map(|b| &b.node));
                Entry::Split {
                    axis: *axis,
                    shares: children.iter().map(|b| b.fraction).collect(),
                }
            },
        });
    }
    serializer.serialize_some(&Stored::Preorder(entries))
}

pub fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<TreeGeometry>, D::Error> {
    match Option::<Stored>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Stored::Stack { members, active }) => {
            Ok(Some(TreeGeometry::Stack { members, active }))
        },
        Some(Stored::Split { axis, children }) => Ok(Some(TreeGeometry::Split { axis, children })),
        Some(Stored::Preorder(entries)) => {
            decode(entries).map(Some).map_err(serde::de::Error::custom)
        },
    }
}

fn decode(entries: Vec<Entry>) -> Result<TreeGeometry, String> {
    let mut views = HashSet::new();
    let mut remaining = vec![1usize];
    for entry in &entries {
        if remaining.len() > FormeLimits::MAX_DEPTH + 1 {
            return Err("Workbench exceeds supported nesting depth".into());
        }
        *remaining.last_mut().ok_or("Extra workbench root")? -= 1;
        match entry {
            Entry::Stack { members, active } => validate_stack(members, *active, &mut views)?,
            Entry::Split { shares, .. } => {
                validate_shares(shares.iter().copied())?;
                remaining.push(shares.len());
            },
        }
        while remaining.last() == Some(&0) {
            remaining.pop();
        }
    }
    if !remaining.is_empty() {
        return Err("Incomplete workbench split".into());
    }
    let mut built = Vec::new();
    for entry in entries.into_iter().rev() {
        let node = match entry {
            Entry::Stack { members, active } => TreeGeometry::Stack { members, active },
            Entry::Split { axis, shares } => {
                let mut children = Vec::with_capacity(shares.len());
                for fraction in shares {
                    children.push(TreeBranch {
                        fraction,
                        node: built.pop().ok_or("Missing split child")?,
                    });
                }
                TreeGeometry::Split { axis, children }
            },
        };
        built.push(node);
    }
    built.pop().ok_or_else(|| "Empty workbench geometry".into())
}

#[cfg(test)]
mod tests;
