// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use crate::canvas::Canvas;
use mere::model::RelationSelector;

#[test]
fn member_addressed_relation_editing_targets_one_relation_cell() {
    let mut canvas = Canvas::new();
    let a = canvas.open_member_as_new_node(None, "https://a.test");
    let b = canvas.open_member_as_new_node(None, "https://b.test");

    assert!(canvas.assert_relation_between_members(
        a,
        b,
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
    ));
    assert!(canvas.assert_relation_between_members(
        a,
        b,
        mere::profile::core::iri(mere::profile::core::ids::REL_QUOTES)
    ));
    assert_eq!(
        canvas.graph().projected_relations().count(),
        2,
        "the directed bundle carries both relation cells",
    );

    assert_eq!(
        canvas.retract_relation_between_members(
            a,
            b,
            mere::model::RelationSelector::predicate(mere::profile::core::iri(
                mere::profile::core::ids::REL_CITES
            )),
        ),
        1,
        "only the selected relation cell is removed",
    );
    let remaining: Vec<_> = canvas
        .graph()
        .projected_relations()
        .map(|(_, r)| r.kind)
        .collect();
    assert_eq!(
        remaining,
        vec![kernel::graph::RelationTerm::of(
            mere::profile::core::ids::REL_QUOTES
        )]
    );
}
