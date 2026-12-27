use incipit::forme::GraphMemberId;
use serde::{Deserialize, Serialize};
use workbench::SplitAxis;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Row,
    Column,
}

impl From<SplitAxis> for Axis {
    fn from(a: SplitAxis) -> Self {
        match a {
            SplitAxis::Row => Axis::Row,
            SplitAxis::Column => Axis::Column,
        }
    }
}

impl From<Axis> for SplitAxis {
    fn from(a: Axis) -> Self {
        match a {
            Axis::Row => SplitAxis::Row,
            Axis::Column => SplitAxis::Column,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TreeGeometry {
    Stack {
        members: Vec<GraphMemberId>,
        active: usize,
    },
    Split {
        axis: Axis,
        children: Vec<TreeBranch>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeBranch {
    pub fraction: f32,
    pub node: TreeGeometry,
}

impl TreeGeometry {
    pub fn leaf(member: GraphMemberId) -> Self {
        TreeGeometry::Stack {
            members: vec![member],
            active: 0,
        }
    }

    pub fn members(&self) -> Vec<GraphMemberId> {
        let mut out = Vec::new();
        self.collect_members(&mut out);
        out
    }

    fn collect_members(&self, out: &mut Vec<GraphMemberId>) {
        match self {
            TreeGeometry::Stack { members, .. } => out.extend_from_slice(members),
            TreeGeometry::Split { children, .. } => {
                for b in children {
                    b.node.collect_members(out);
                }
            },
        }
    }

    pub fn leaf_count(&self) -> usize {
        match self {
            TreeGeometry::Stack { .. } => 1,
            TreeGeometry::Split { children, .. } => {
                children.iter().map(|b| b.node.leaf_count()).sum()
            },
        }
    }

    pub fn sanitize(&mut self) {
        match self {
            TreeGeometry::Stack { members, active } => {
                if members.is_empty() {
                    *active = 0;
                } else if *active >= members.len() {
                    *active = members.len() - 1;
                }
            },
            TreeGeometry::Split { children, .. } => {
                let total: f32 = children.iter().map(|b| b.fraction).sum();
                let invalid =
                    children.iter().any(|b| !(b.fraction > 0.0)) || (total - 1.0).abs() > 1e-4;
                if invalid {
                    if total > f32::EPSILON {
                        for b in children.iter_mut() {
                            b.fraction /= total;
                        }
                    } else if !children.is_empty() {
                        let f = 1.0 / children.len() as f32;
                        for b in children.iter_mut() {
                            b.fraction = f;
                        }
                    }
                }
                for b in children.iter_mut() {
                    b.node.sanitize();
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn m(n: u128) -> GraphMemberId {
        Uuid::from_u128(n)
    }

    #[test]
    fn axis_round_trips_through_split_axis() {
        for a in [Axis::Row, Axis::Column] {
            assert_eq!(a, Axis::from(SplitAxis::from(a)));
        }
    }

    #[test]
    fn members_flattens_leaves_in_order() {
        let g = TreeGeometry::Split {
            axis: Axis::Row,
            children: vec![
                TreeBranch {
                    fraction: 0.5,
                    node: TreeGeometry::leaf(m(1)),
                },
                TreeBranch {
                    fraction: 0.5,
                    node: TreeGeometry::Stack {
                        members: vec![m(2), m(3)],
                        active: 1,
                    },
                },
            ],
        };
        assert_eq!(g.members(), vec![m(1), m(2), m(3)]);
        assert_eq!(g.leaf_count(), 2);
    }

    #[test]
    fn sanitize_clamps_active_and_renormalizes_fractions() {
        let mut g = TreeGeometry::Split {
            axis: Axis::Row,
            children: vec![
                TreeBranch {
                    fraction: 3.0,
                    node: TreeGeometry::leaf(m(1)),
                },
                TreeBranch {
                    fraction: 1.0,
                    node: TreeGeometry::Stack {
                        members: vec![m(2)],
                        active: 9,
                    },
                },
            ],
        };
        g.sanitize();
        match &g {
            TreeGeometry::Split { children, .. } => {
                let sum: f32 = children.iter().map(|b| b.fraction).sum();
                assert!((sum - 1.0).abs() < 1e-5, "fractions renormalized to 1");
                assert!(
                    (children[0].fraction - 0.75).abs() < 1e-5,
                    "shares preserved"
                );
                match &children[1].node {
                    TreeGeometry::Stack { active, .. } => assert_eq!(*active, 0, "active clamped"),
                    other => panic!("expected a stack, got {other:?}"),
                }
            },
            other => panic!("expected a split, got {other:?}"),
        }
    }

    #[test]
    fn round_trips_through_json() {
        let g = TreeGeometry::Split {
            axis: Axis::Column,
            children: vec![
                TreeBranch {
                    fraction: 0.3,
                    node: TreeGeometry::leaf(m(1)),
                },
                TreeBranch {
                    fraction: 0.7,
                    node: TreeGeometry::Stack {
                        members: vec![m(2), m(3)],
                        active: 0,
                    },
                },
            ],
        };
        let json = serde_json::to_string(&g).unwrap();
        let back: TreeGeometry = serde_json::from_str(&json).unwrap();
        assert_eq!(g, back);
    }
}
