use super::build::hyperlink;
use super::*;
use crate::canvas::edge_cells::selector_for_relation_kind;
use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::fixtures::GraphFixtures;
use layout_dom_api::{LayoutDom, LocalName, Namespace};
use std::collections::HashMap;
pub(crate) use through_view::ThroughView;

mod affinity;
pub(crate) mod arrangement_goldens;
mod arrangement_roles;
mod binding;
mod bounded_scenes;
mod cache_lifetimes;
mod camera;
#[cfg(feature = "physics-engine")]
mod card_layouts;
mod combinators;
mod density;
mod density_admits;
mod density_probe;
mod density_wander;
mod dynamics_spec;
pub(crate) mod edits;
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
mod outline;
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
mod scale;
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
