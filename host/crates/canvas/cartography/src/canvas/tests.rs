// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The canvas test suite, split by subject into `src/tests/` so no single file
//! carries the whole surface (the workspace keeps files under 600 LOC). This
//! root holds only what the subject modules share: the imports they glob
//! through `use super::*`, and the one cross-cutting fixture below.

use super::build::hyperlink;
use super::*;
use crate::canvas::edge_cells::selector_for_relation_kind;
use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::fixtures::GraphFixtures;
use layout_dom_api::{LayoutDom, LocalName, Namespace};
use mere::model::RelationSelector;
use std::collections::HashMap;
pub(crate) use through_view::ThroughView;

mod affinity;
pub(crate) mod arrangement_goldens;
mod arrangement_roles;
mod binding;
mod bounded_scenes;
mod cache_lifetimes;
mod camera;
mod combinators;
mod density;
mod density_admits;
mod density_probe;
mod density_wander;
mod dynamics_spec;
mod face_on_body;
mod fold_and_source_time;
mod framing;
mod gloss;
mod grammar;
mod grammar_view;
mod grouped;
mod home_at_budget_end;
mod host_lifetimes;
mod label_density;
mod layout_and_drag;
mod link_suggestions;
mod live_physics;
pub(crate) mod loopback;
#[cfg(feature = "meaning")]
mod meaning;
pub(crate) mod meaning_topics;
mod mosaic;
mod node_face;
mod node_minting;
mod node_state;
mod permitted_actions;
mod physics_catalog;
mod physics_form;
mod physics_registry;
mod physics_terms;
mod pointer_gestures;
mod reader;
mod registry_readers;
mod relations;
mod restore_and_queries;
mod retained_layout;
mod rings;
mod schedule;
mod scope_and_cartography;
mod score_and_physics;
mod selection;
mod sizing;
mod speed;
pub(crate) mod through_view;

fn first_edge_cell_between(
    canvas: &Canvas,
    a: kernel::graph::NodeKey,
    b: kernel::graph::NodeKey,
) -> EdgeCell {
    canvas
        .graph()
        .projected_relations()
        .find_map(|(_, relation)| {
            let same_pair = (relation.from == a && relation.to == b)
                || (relation.from == b && relation.to == a);
            same_pair.then_some(EdgeCell {
                from: relation.from,
                to: relation.to,
                selector: selector_for_relation_kind(&relation.kind),
            })
        })
        .expect("relation cell between the endpoints")
}
