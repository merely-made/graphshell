use std::collections::HashMap;

use incipit::forme::{
    Arrangement, ArrangementEdgeKind, ArrangementNode, ArrangementNodeId, ArrangementNodeKind,
    GraphMemberId,
};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectionKind {
    Tree,
    Cartography,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TilePlan {
    pub node: ArrangementNodeId,
    pub member: Option<GraphMemberId>,
    pub label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanSlot {
    Tile(TilePlan),
    Tabs(Vec<TilePlan>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchPlan {
    pub slots: Vec<PlanSlot>,
}

impl WorkbenchPlan {
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn tile_count(&self) -> usize {
        self.slots
            .iter()
            .map(|s| match s {
                PlanSlot::Tile(_) => 1,
                PlanSlot::Tabs(v) => v.len(),
            })
            .sum()
    }
}

pub fn project_tree(arrangement: &Arrangement) -> WorkbenchPlan {
    let root = arrangement.root();
    let ordered: Vec<TilePlan> = arrangement
        .members_of(root)
        .filter_map(|id| arrangement.node(id).and_then(tile_plan))
        .collect();

    let mut slots: Vec<PlanSlot> = Vec::new();
    let mut slot_of: HashMap<ArrangementNodeId, usize> = HashMap::new();

    for tile in ordered {
        match stacked_slot(arrangement, tile.node, &slot_of) {
            Some(i) => {
                match &mut slots[i] {
                    PlanSlot::Tile(first) => {
                        let first = first.clone();
                        slots[i] = PlanSlot::Tabs(vec![first, tile.clone()]);
                    },
                    PlanSlot::Tabs(v) => v.push(tile.clone()),
                }
                slot_of.insert(tile.node, i);
            },
            None => {
                let i = slots.len();
                slot_of.insert(tile.node, i);
                slots.push(PlanSlot::Tile(tile));
            },
        }
    }

    WorkbenchPlan { slots }
}

pub fn tile_tree_from_plan(
    plan: &WorkbenchPlan,
    mut tile_for: impl FnMut(&TilePlan) -> workbench::Tile,
) -> Option<workbench::TileTree> {
    use workbench::{SplitAxis, TileBranch, TileTree};

    if plan.slots.is_empty() {
        return None;
    }
    let slot_tree =
        |slot: &PlanSlot, tile_for: &mut dyn FnMut(&TilePlan) -> workbench::Tile| match slot {
            PlanSlot::Tile(t) => TileTree::single(tile_for(t)),
            PlanSlot::Tabs(v) => TileTree::stack(v.iter().map(|t| tile_for(t)).collect(), 0),
        };

    if plan.slots.len() == 1 {
        return Some(slot_tree(&plan.slots[0], &mut tile_for));
    }
    let fraction = 1.0 / plan.slots.len() as f32;
    let children = plan
        .slots
        .iter()
        .map(|slot| TileBranch::new(fraction, slot_tree(slot, &mut tile_for)))
        .collect();
    Some(TileTree::split(SplitAxis::Row, children))
}

fn tile_plan(node: &ArrangementNode) -> Option<TilePlan> {
    let member = match &node.kind {
        ArrangementNodeKind::MemberIntent { member } => Some(*member),
        ArrangementNodeKind::TileIntent { member } => *member,
        _ => return None,
    };
    Some(TilePlan {
        node: node.id,
        member,
        label: node.label.clone(),
    })
}

fn stacked_slot(
    arrangement: &Arrangement,
    node: ArrangementNodeId,
    slot_of: &HashMap<ArrangementNodeId, usize>,
) -> Option<usize> {
    arrangement.edges().find_map(|e| {
        if e.kind != ArrangementEdgeKind::StackedWith {
            return None;
        }
        if e.from == node {
            slot_of.get(&e.to).copied()
        } else if e.to == node {
            slot_of.get(&e.from).copied()
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn empty_arrangement_projects_no_slots() {
        let plan = project_tree(&Arrangement::new());
        assert!(plan.is_empty());
        assert_eq!(plan.tile_count(), 0);
    }

    #[test]
    fn unstacked_tiles_become_split_slots_in_order() {
        let mut a = Arrangement::new();
        a.add_tile_intent(Some(Uuid::from_u128(1)));
        a.add_tile_intent(Some(Uuid::from_u128(2)));
        a.add_member_intent(Uuid::from_u128(3));
        let plan = project_tree(&a);
        assert_eq!(plan.slots.len(), 3);
        assert_eq!(plan.tile_count(), 3);
        assert!(plan.slots.iter().all(|s| matches!(s, PlanSlot::Tile(_))));
    }

    #[test]
    fn stacked_tiles_collapse_into_one_tab_slot() {
        let mut a = Arrangement::new();
        let t1 = a.add_tile_intent(Some(Uuid::from_u128(1)));
        let t2 = a.add_tile_intent(Some(Uuid::from_u128(2)));
        let t3 = a.add_tile_intent(Some(Uuid::from_u128(3)));
        a.stack(t1, t2);
        a.stack(t2, t3);
        let plan = project_tree(&a);
        assert_eq!(plan.slots.len(), 1);
        match &plan.slots[0] {
            PlanSlot::Tabs(v) => assert_eq!(v.len(), 3),
            other => panic!("expected Tabs, got {other:?}"),
        }
    }

    #[test]
    fn mix_of_split_and_tab() {
        let mut a = Arrangement::new();
        let _solo = a.add_tile_intent(Some(Uuid::from_u128(1)));
        let t2 = a.add_tile_intent(Some(Uuid::from_u128(2)));
        let t3 = a.add_tile_intent(Some(Uuid::from_u128(3)));
        a.stack(t2, t3);
        let plan = project_tree(&a);
        assert_eq!(plan.slots.len(), 2);
        assert_eq!(plan.tile_count(), 3);
        assert!(matches!(plan.slots[0], PlanSlot::Tile(_)));
        assert!(matches!(plan.slots[1], PlanSlot::Tabs(_)));
    }

    #[test]
    fn groups_and_root_are_not_leaf_tiles() {
        let mut a = Arrangement::new();
        a.add_group(Some("g".into()));
        let plan = project_tree(&a);
        assert!(plan.is_empty());
    }

    #[test]
    fn plan_round_trips_through_json() {
        let mut a = Arrangement::new();
        a.add_tile_intent(Some(Uuid::from_u128(7)));
        let plan = project_tree(&a);
        let json = serde_json::to_string(&plan).unwrap();
        let back: WorkbenchPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(plan, back);
    }

    use workbench::{ContentSource, DocumentRef, SplitAxis, Tile, TileId, TileTree};

    fn make_tile_for() -> impl FnMut(&TilePlan) -> Tile {
        let mut next = 0u64;
        move |t: &TilePlan| {
            next += 1;
            Tile {
                id: TileId(next),
                title: t.label.clone().unwrap_or_default(),
                content: ContentSource::Document(DocumentRef(String::new())),
                accent: None,
            }
        }
    }

    #[test]
    fn empty_plan_projects_to_no_tree() {
        let plan = project_tree(&Arrangement::new());
        assert!(tile_tree_from_plan(&plan, make_tile_for()).is_none());
    }

    #[test]
    fn single_slot_projects_to_a_bare_stack() {
        let mut a = Arrangement::new();
        a.add_tile_intent(Some(Uuid::from_u128(1)));
        let plan = project_tree(&a);
        let tree = tile_tree_from_plan(&plan, make_tile_for()).expect("one slot -> a tree");
        assert!(
            matches!(tree, TileTree::Stack(_)),
            "a lone slot is the stack itself"
        );
        assert_eq!(tree.tiles().len(), 1);
    }

    #[test]
    fn stacked_slot_projects_to_a_tabbed_stack() {
        let mut a = Arrangement::new();
        let t1 = a.add_tile_intent(Some(Uuid::from_u128(1)));
        let t2 = a.add_tile_intent(Some(Uuid::from_u128(2)));
        a.stack(t1, t2);
        let plan = project_tree(&a);
        let tree = tile_tree_from_plan(&plan, make_tile_for()).expect("tree");
        match tree {
            TileTree::Stack(s) => {
                assert_eq!(s.tabs.len(), 2, "both stacked tiles are tabs");
                assert_eq!(s.active, 0, "the first is active");
            },
            other => panic!("expected a stack, got {other:?}"),
        }
    }

    #[test]
    fn multiple_slots_project_to_an_even_row_split() {
        let mut a = Arrangement::new();
        a.add_tile_intent(Some(Uuid::from_u128(1)));
        a.add_tile_intent(Some(Uuid::from_u128(2)));
        a.add_tile_intent(Some(Uuid::from_u128(3)));
        let plan = project_tree(&a);
        let tree = tile_tree_from_plan(&plan, make_tile_for()).expect("tree");
        match tree {
            TileTree::Split { axis, children } => {
                assert_eq!(axis, SplitAxis::Row, "side-by-side slots are a row");
                assert_eq!(children.len(), 3);
                for b in &children {
                    assert!(
                        (b.fraction - 1.0 / 3.0).abs() < 1e-6,
                        "even shares, got {}",
                        b.fraction
                    );
                }
            },
            other => panic!("expected a row split, got {other:?}"),
        }
        assert_eq!(
            tile_tree_from_plan(&plan, make_tile_for())
                .unwrap()
                .tiles()
                .len(),
            3
        );
    }
}
