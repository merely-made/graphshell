#![cfg(feature = "arrangement")]

use incipit::forme::*;
use proptest::prelude::*;

const MAX_MEMBER_ID: u64 = 20;

fn arb_nav_action() -> impl Strategy<Value = NavAction<u64>> {
    prop_oneof![
        1 => (1..=MAX_MEMBER_ID).prop_map(|m| NavAction::Attach {
            member: m,
            provenance: Provenance::Anchor,
        }),
        1 => (1..=MAX_MEMBER_ID, 1..=MAX_MEMBER_ID).prop_map(|(m, s)| NavAction::Attach {
            member: m,
            provenance: Provenance::Traversal {
                source: s,
                edge_kind: None,
            },
        }),
        1 => (1..=MAX_MEMBER_ID, 1..=MAX_MEMBER_ID).prop_map(|(m, s)| NavAction::Attach {
            member: m,
            provenance: Provenance::Manual {
                source: Some(s),
                context: None,
            },
        }),
        2 => (1..=MAX_MEMBER_ID).prop_map(NavAction::Dismiss),
        1 => (1..=MAX_MEMBER_ID, any::<bool>()).prop_map(|(m, r)| NavAction::Detach {
            member: m,
            recursive: r,
        }),
        1 => (1..=MAX_MEMBER_ID).prop_map(NavAction::Select),
        1 => (1..=MAX_MEMBER_ID).prop_map(NavAction::Activate),
        1 => (1..=MAX_MEMBER_ID).prop_map(NavAction::ToggleExpand),
        1 => (1..=MAX_MEMBER_ID).prop_map(NavAction::Reveal),
        1 => (1..=MAX_MEMBER_ID, 1..=MAX_MEMBER_ID).prop_map(|(m, p)| NavAction::Reparent {
            member: m,
            new_parent: p,
        }),
        1 => (1..=MAX_MEMBER_ID, prop_oneof![
            Just(Lifecycle::Active),
            Just(Lifecycle::Warm),
            Just(Lifecycle::Cold),
        ]).prop_map(|(m, l)| NavAction::SetLifecycle(m, l)),
        1 => prop_oneof![
            Just(LayoutMode::TreeStyleTabs),
            Just(LayoutMode::FlatTabs),
            Just(LayoutMode::SplitPanes),
        ].prop_map(NavAction::SetLayoutMode),
        1 => prop_oneof![
            Just(ProjectionLens::Traversal),
            Just(ProjectionLens::Arrangement),
            Just(ProjectionLens::Containment),
            Just(ProjectionLens::Semantic),
            Just(ProjectionLens::Recency),
            Just(ProjectionLens::All),
        ].prop_map(NavAction::SetLens),
        1 => prop_oneof![
            Just(FocusDirection::Next),
            Just(FocusDirection::Previous),
        ].prop_map(NavAction::CycleFocus),
        1 => prop_oneof![
            Just(FocusCycleRegion::Roots),
            Just(FocusCycleRegion::Branches),
            Just(FocusCycleRegion::Leaves),
        ].prop_map(NavAction::CycleFocusRegion),
        1 => (1..=MAX_MEMBER_ID, proptest::option::of(0.0f32..=1.0))
            .prop_map(|(m, ratio)| NavAction::SetLayoutOverride(m, incipit::forme::LayoutOverride {
                min_width: None,
                min_height: None,
                flex_grow: None,
                flex_shrink: None,
                preferred_split: None,
                split_ratio: ratio,
            })),
    ]
}

fn assert_tree_invariants(tree: &GraphTree<u64>) {
    tree.topology().assert_invariants();

    for (id, _) in tree.members() {
        assert!(
            tree.topology().contains(id),
            "member {:?} exists in members map but not in topology — orphaned",
            id
        );
        let _ = tree.depth_of(id);
    }

    for root in tree.topology().roots() {
        assert!(
            tree.contains(root),
            "topology root {:?} has no members entry",
            root
        );
    }

    if let Some(active) = tree.active() {
        assert!(
            tree.contains(active),
            "active member {:?} not in members map",
            active
        );
    }

    assert_eq!(
        tree.member_count(),
        tree.members().count(),
        "member_count disagrees with members iterator"
    );

    assert_eq!(
        tree.active_count() + tree.warm_count() + tree.cold_count(),
        tree.member_count(),
        "lifecycle counts don't sum to member_count"
    );

    let _ = tree.visible_rows();

    let _ = tree.compute_layout(Rect::new(0.0, 0.0, 800.0, 600.0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn random_nav_actions_preserve_invariants(
        actions in proptest::collection::vec(arb_nav_action(), 1..40)
    ) {
        let mut tree = GraphTree::new(LayoutMode::TreeStyleTabs, ProjectionLens::Traversal);

        for action in actions {
            tree.apply(action);
            assert_tree_invariants(&tree);
        }
    }

    #[test]
    fn serialization_survives_random_state(
        actions in proptest::collection::vec(arb_nav_action(), 1..40)
    ) {
        let mut tree = GraphTree::new(LayoutMode::TreeStyleTabs, ProjectionLens::Traversal);

        for action in actions {
            tree.apply(action);
        }

        let json = serde_json::to_string(&tree).unwrap();
        let restored: GraphTree<u64> = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.member_count(), tree.member_count());
        assert_tree_invariants(&restored);
    }
}
