use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::scene::InstanceId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FoldDirection {
    Outgoing,
    Incoming,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum StandIn {
    Member(InstanceId),
    Summary {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum FoldRule {
    Selection,
    Descendants {
        root: InstanceId,
        family: String,
        direction: FoldDirection,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryBundle {
    pub outside: InstanceId,
    pub direction: FoldDirection,
    pub family: Option<String>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoldBoundary {
    pub internal_relations: u32,
    pub bundles: Vec<BoundaryBundle>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fold {
    pub members: Vec<InstanceId>,
    pub stand_in: StandIn,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<FoldRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary: Option<FoldBoundary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl Fold {
    pub fn stand_in_member(&self) -> Option<InstanceId> {
        match self.stand_in {
            StandIn::Member(member) => Some(member),
            StandIn::Summary { .. } => None,
        }
    }

    pub fn hidden(&self) -> impl Iterator<Item = InstanceId> + '_ {
        let keep = self.stand_in_member();
        self.members
            .iter()
            .copied()
            .filter(move |member| Some(*member) != keep)
    }

    pub fn hidden_count(&self) -> usize {
        self.hidden().count()
    }

    pub fn validate(&self, is_active: impl Fn(InstanceId) -> bool) -> Result<(), FoldError> {
        if self.members.len() < 2 {
            return Err(FoldError::TooFewMembers {
                count: self.members.len(),
            });
        }
        let mut seen = HashSet::new();
        for &member in &self.members {
            if !seen.insert(member) {
                return Err(FoldError::DuplicateMember(member));
            }
            if !is_active(member) {
                return Err(FoldError::AbsentMember(member));
            }
        }
        if let StandIn::Member(member) = self.stand_in
            && !seen.contains(&member)
        {
            return Err(FoldError::StandInNotMember(member));
        }
        if let Some(FoldRule::Descendants { root, .. }) = &self.rule
            && !seen.contains(root)
        {
            return Err(FoldError::RootNotMember(*root));
        }
        if let Some(label) = &self.label
            && label.trim().is_empty()
        {
            return Err(FoldError::BlankLabel);
        }
        if let Some(boundary) = &self.boundary {
            for bundle in &boundary.bundles {
                if seen.contains(&bundle.outside) {
                    return Err(FoldError::BoundaryInside(bundle.outside));
                }
                if !is_active(bundle.outside) {
                    return Err(FoldError::BoundaryAbsent(bundle.outside));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoldError {
    TooFewMembers {
        count: usize,
    },
    DuplicateMember(InstanceId),
    AbsentMember(InstanceId),
    StandInNotMember(InstanceId),
    RootNotMember(InstanceId),
    BoundaryInside(InstanceId),
    BoundaryAbsent(InstanceId),
    BlankLabel,
    Overlap {
        instance: InstanceId,
        first: u32,
        second: u32,
    },
}

impl fmt::Display for FoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewMembers { count } => {
                write!(f, "a fold needs at least two members, found {count}")
            },
            Self::DuplicateMember(id) => write!(f, "fold member {} is repeated", id.0),
            Self::AbsentMember(id) => write!(f, "fold member {} is absent or tombstoned", id.0),
            Self::StandInNotMember(id) => {
                write!(f, "fold stand-in {} is not one of its members", id.0)
            },
            Self::RootNotMember(id) => {
                write!(f, "fold rule root {} is not one of its members", id.0)
            },
            Self::BoundaryInside(id) => {
                write!(f, "fold boundary instance {} is a member", id.0)
            },
            Self::BoundaryAbsent(id) => {
                write!(f, "fold boundary instance {} is absent or tombstoned", id.0)
            },
            Self::BlankLabel => write!(f, "a fold's label is blank"),
            Self::Overlap {
                instance,
                first,
                second,
            } => write!(
                f,
                "instance {} is in folds {first} and {second}; folds do not nest",
                instance.0
            ),
        }
    }
}

impl std::error::Error for FoldError {}

pub fn validate_folds<'a>(
    folds: impl IntoIterator<Item = (u32, &'a Fold)>,
    is_active: impl Fn(InstanceId) -> bool,
) -> Result<(), FoldError> {
    let mut owner: HashMap<InstanceId, u32> = HashMap::new();
    for (index, fold) in folds {
        fold.validate(&is_active)?;
        for &member in &fold.members {
            if let Some(first) = owner.insert(member, index) {
                return Err(FoldError::Overlap {
                    instance: member,
                    first,
                    second: index,
                });
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoldEffect {
    hidden: HashMap<InstanceId, u32>,
}

impl FoldEffect {
    pub fn of<'a>(folds: impl IntoIterator<Item = (u32, &'a Fold)>) -> Self {
        let mut hidden = HashMap::new();
        for (index, fold) in folds {
            for member in fold.hidden() {
                hidden.entry(member).or_insert(index);
            }
        }
        Self { hidden }
    }

    pub fn is_hidden(&self, instance: InstanceId) -> bool {
        self.hidden.contains_key(&instance)
    }

    pub fn folded_by(&self, instance: InstanceId) -> Option<u32> {
        self.hidden.get(&instance).copied()
    }

    pub fn hidden_instances(&self) -> Vec<InstanceId> {
        let mut hidden = self.hidden.keys().copied().collect::<Vec<_>>();
        hidden.sort_by_key(|instance| instance.0);
        hidden
    }

    pub fn hidden_count(&self) -> usize {
        self.hidden.len()
    }

    pub fn is_shown(&self, instance: InstanceId, visible: bool) -> bool {
        visible && !self.is_hidden(instance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[u32]) -> Vec<InstanceId> {
        values.iter().copied().map(InstanceId).collect()
    }

    fn rooted(members: &[u32]) -> Fold {
        Fold {
            members: ids(members),
            stand_in: StandIn::Member(InstanceId(members[0])),
            rule: Some(FoldRule::Descendants {
                root: InstanceId(members[0]),
                family: "depends_on".into(),
                direction: FoldDirection::Outgoing,
            }),
            boundary: None,
            label: None,
        }
    }

    fn live(count: u32) -> impl Fn(InstanceId) -> bool {
        move |id| id.0 < count
    }

    #[test]
    fn a_member_stand_in_stays_drawn_and_counts_the_rest() {
        let fold = rooted(&[0, 1, 2, 3]);
        assert_eq!(fold.hidden().collect::<Vec<_>>(), ids(&[1, 2, 3]));
        assert_eq!(fold.hidden_count(), 3, "the +N");
        let effect = FoldEffect::of([(0, &fold)]);
        assert!(
            effect.is_shown(InstanceId(0), true),
            "never hides its stand-in"
        );
        assert!(!effect.is_shown(InstanceId(2), true));
        assert_eq!(effect.folded_by(InstanceId(2)), Some(0));
        assert_eq!(effect.hidden_instances(), ids(&[1, 2, 3]));
        assert!(
            !effect.is_shown(InstanceId(9), false),
            "own flag still counts"
        );
    }

    #[test]
    fn a_summary_stand_in_hides_every_member() {
        let fold = Fold {
            members: ids(&[4, 5]),
            stand_in: StandIn::Summary {
                label: Some("two".into()),
            },
            rule: Some(FoldRule::Selection),
            boundary: None,
            label: None,
        };
        assert_eq!(fold.hidden_count(), 2);
        assert!(fold.validate(live(6)).is_ok());
    }

    #[test]
    fn invalid_folds_are_refused() {
        assert_eq!(
            rooted(&[0]).validate(live(4)),
            Err(FoldError::TooFewMembers { count: 1 })
        );
        assert_eq!(
            rooted(&[0, 1, 1]).validate(live(4)),
            Err(FoldError::DuplicateMember(InstanceId(1)))
        );
        assert_eq!(
            rooted(&[0, 7]).validate(live(4)),
            Err(FoldError::AbsentMember(InstanceId(7)))
        );
        let mut stray = rooted(&[0, 1]);
        stray.stand_in = StandIn::Member(InstanceId(2));
        assert_eq!(
            stray.validate(live(4)),
            Err(FoldError::StandInNotMember(InstanceId(2)))
        );
        let mut rootless = rooted(&[0, 1]);
        rootless.rule = Some(FoldRule::Descendants {
            root: InstanceId(3),
            family: "depends_on".into(),
            direction: FoldDirection::Incoming,
        });
        assert_eq!(
            rootless.validate(live(4)),
            Err(FoldError::RootNotMember(InstanceId(3)))
        );
        let mut inside = rooted(&[0, 1]);
        inside.boundary = Some(FoldBoundary {
            internal_relations: 1,
            bundles: vec![BoundaryBundle {
                outside: InstanceId(1),
                direction: FoldDirection::Outgoing,
                family: None,
                count: 1,
            }],
        });
        assert_eq!(
            inside.validate(live(4)),
            Err(FoldError::BoundaryInside(InstanceId(1)))
        );
        for blank in ["", "  ", "\n\t"] {
            let mut unlabelled = rooted(&[0, 1]);
            unlabelled.label = Some(blank.into());
            assert_eq!(
                unlabelled.validate(live(4)),
                Err(FoldError::BlankLabel),
                "{blank:?}"
            );
        }
        let mut labelled = rooted(&[0, 1]);
        labelled.label = Some("Mere's dependencies".into());
        assert!(labelled.validate(live(4)).is_ok());
    }

    #[test]
    fn two_folds_never_share_an_instance() {
        let a = rooted(&[0, 1]);
        let b = rooted(&[2, 1]);
        assert_eq!(
            validate_folds([(0, &a), (3, &b)], live(4)),
            Err(FoldError::Overlap {
                instance: InstanceId(1),
                first: 0,
                second: 3
            })
        );
        let c = rooted(&[2, 3]);
        assert!(validate_folds([(0, &a), (1, &c)], live(4)).is_ok());
    }

    #[test]
    fn optional_detail_stays_off_the_wire_when_absent() {
        let bare = Fold {
            members: ids(&[0, 1]),
            stand_in: StandIn::Summary { label: None },
            rule: None,
            boundary: None,
            label: None,
        };
        let wire = serde_json::to_string(&bare).unwrap();
        assert_eq!(
            wire, r#"{"members":[0,1],"stand_in":{"Summary":{}}}"#,
            "absent rule, boundary and label are not written"
        );
        assert_eq!(serde_json::from_str::<Fold>(&wire).unwrap(), bare);
        let mut full = rooted(&[0, 1]);
        let wire = serde_json::to_string(&full).unwrap();
        assert!(!wire.contains("label"), "no label, no key: {wire}");
        assert_eq!(serde_json::from_str::<Fold>(&wire).unwrap(), full);
        full.label = Some("Mere's dependencies".into());
        let wire = serde_json::to_string(&full).unwrap();
        assert!(
            wire.ends_with(r#","label":"Mere's dependencies"}"#),
            "{wire}"
        );
        assert_eq!(serde_json::from_str::<Fold>(&wire).unwrap(), full);
    }
}
