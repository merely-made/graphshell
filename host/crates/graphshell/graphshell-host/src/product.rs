// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Daily graph-product operations over `kernel::graph::Graph`: the pure half
//! of the reference app's `product` (synthesis plan P0). The facet names, the
//! transfer types and their error, and the reads and edit builders that take a
//! graph and no host. The `ProductHost` trait and its `MereHost` impl stay
//! with the reference app.

use chirograph::PortableCardV1;
use kernel::geometry::PortablePoint;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta};
use kernel::graph::{Graph, NodeFacetStore, NodeKey};
use kernel::persistence::GraphSnapshot;
use mere::profile::intern::TermId;
use pandect::SavedSceneV3;
use pandect::graph_placement::PlacementProfile;
use pandect::product_codicil::{InvalidCodicil, TransferScope};
use sceno::SourceRef;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::mere_host::MereHostError;

mod transfer;
pub use transfer::{filtered_facets, filtered_snapshot, product_import_edits, transfer_members};

// pandect's kernel-specialised loads over this crate's graph, through their
// `_with` twins (engine split D254, D257).

/// The profiled product codicil `bytes` hold, over the kernel graph.
pub fn decode_profiled_codicil(
    bytes: &[u8],
) -> Result<pandect::product_codicil::ProfiledProductCodicil<Graph>, InvalidCodicil> {
    pandect::product_codicil::decode_profiled_codicil_with(bytes)
}

/// The kernel graph `snapshot` describes, placed by `placement` when given.
pub fn materialize_snapshot(
    snapshot: &GraphSnapshot,
    placement: Option<PlacementProfile>,
) -> Result<Graph, String> {
    pandect::graph_placement::materialize_snapshot_with(snapshot, placement)
}

/// A codicil's snapshot and facet store as one kernel graph.
pub fn profiled_codicil_graph(
    snapshot: GraphSnapshot,
    facets: NodeFacetStore,
    placement: Option<PlacementProfile>,
) -> Result<Graph, InvalidCodicil> {
    pandect::product_codicil::profiled_codicil_graph_with(snapshot, facets, placement)
}

// pandect's graph-generic types over this crate's graph, one alias each (engine split D244).

/// What an undo kept, over the kernel graph.
pub type Kept = pandect::Kept<Graph>;
/// A version 3 product codicil over the kernel graph.
pub type ProductCodicilV3 = pandect::product_codicil::ProductCodicilV3<Graph>;
/// A product codicil with its placement profile, over the kernel graph.
pub type ProfiledProductCodicil = pandect::product_codicil::ProfiledProductCodicil<Graph>;

/// What an undo kept because another author changed it since, in words for
/// a status line (Scenograph editor plan, SE21). `None` when nothing was kept.
pub fn kept_summary(kept: &[Kept]) -> Option<String> {
    use kernel::graph::Part;
    if kept.is_empty() {
        return None;
    }
    let parts: Vec<String> = kept
        .iter()
        .map(|kept| {
            let part = match &kept.part {
                Part::Node(_) => "the node".to_string(),
                Part::Title(_) => "the title".to_string(),
                Part::Facet(_, facet) => format!("the {facet} facet"),
                other => format!("{other:?}"),
            };
            let by: Vec<String> = kept.by.iter().map(ToString::to_string).collect();
            format!("{part}, changed since by {}", by.join(" and "))
        })
        .collect();
    Some(format!("kept {}", parts.join("; ")))
}

/// The address a saved projection definition lives at.
pub fn projection_address(definition_id: &str) -> String {
    format!("mere://projection/{definition_id}")
}

pub const LOCAL_FILE_FACET: &str = "graphshell.local-file/v1";
pub const CONTENT_FACET: &str = "graphshell.content/v1";
pub const PINNED_PROJECTION_FACET: &str = "graphshell.pinned-projection/v1";
/// Where the projection editor saves a definition and its selected
/// occurrence, on a node at [`projection_address`] (Scenograph editor plan,
/// SE14).
pub const PROJECTION_DEFINITION_FACET: &str = "graphshell.projection-definition/v1";
/// The channel the projection editor's saves come through, so its Undo save
/// reaches only them and Graphshell's session undo never does (SE18).
pub const PROJECTION_EDITOR_VIA: &str = "graphshell.projection-editor";
pub use incipit::relations::{
    EDITABLE_RELATIONS, FAMILY_FILTERS, family_accepts, family_filter_label, product_claim,
    relation_label,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalFileMetadata {
    pub content_hash: String,
    pub name: String,
    pub media_type: String,
    pub byte_len: u64,
    pub last_modified_ms: u64,
}

/// User-selected public card copied from a mounted endpoint into local graph
/// truth. The source remains authoritative. Actions are deliberately absent,
/// because they are valid only in the live admitted session that advertised
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PinnedProjectionAuthorityV1 {
    SourceOwned,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedProjectionCardV1 {
    pub source: SourceRef,
    pub observed_session: String,
    pub observed_epoch: u64,
    pub observed_revision: u64,
    pub authority: PinnedProjectionAuthorityV1,
    pub card: PortableCardV1,
}

#[derive(Clone, Debug)]
pub struct ExportRequest {
    pub focused: Uuid,
    pub selected: Vec<Uuid>,
    pub scope: TransferScope,
    pub exported_at_ms: u64,
    pub include_local_file_locations: bool,
    pub scene: Option<SavedSceneV3>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportReceipt {
    pub nodes: usize,
    pub relations: usize,
    pub facets: usize,
}

#[derive(Debug)]
pub enum ProductError {
    Host(MereHostError),
    UnknownNode(Uuid),
    /// A product relation named by an id that is no core or workspace
    /// predicate.
    UnknownPredicate(TermId),
    UnknownAddress(String),
    InvalidFacetJson(String),
    EmptySelection,
    InvalidCodicil(String),
    /// An imported codicil in a form this build no longer reads, by name
    /// (graphshell long-runs D85). Nothing is imported.
    OldForm(&'static str),
    InvalidContentReference(String),
    /// A saved scene that reads but does not open: its dynamics spec is
    /// refused (dynamics grammar plan, F97).
    InvalidScene(String),
}

impl std::fmt::Display for ProductError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Host(error) => write!(formatter, "{error}"),
            Self::UnknownNode(id) => write!(formatter, "unknown graph object {id}"),
            Self::UnknownPredicate(id) => write!(formatter, "no predicate has id {}", id.0),
            Self::UnknownAddress(address) => write!(formatter, "unknown address {address}"),
            Self::InvalidFacetJson(error) => write!(formatter, "invalid facet JSON: {error}"),
            Self::EmptySelection => write!(formatter, "the transfer scope contains no objects"),
            Self::InvalidCodicil(error) => write!(formatter, "invalid graph codicil: {error}"),
            Self::OldForm(form) => write!(
                formatter,
                "the imported codicil is in an old form this build does not read ({form}); it is left as it is"
            ),
            Self::InvalidContentReference(error) => {
                write!(formatter, "invalid portable content reference: {error}")
            },
            Self::InvalidScene(error) => write!(formatter, "the scene does not open: {error}"),
        }
    }
}

impl std::error::Error for ProductError {}

impl From<MereHostError> for ProductError {
    fn from(value: MereHostError) -> Self {
        Self::Host(value)
    }
}

impl From<InvalidCodicil> for ProductError {
    fn from(value: InvalidCodicil) -> Self {
        Self::InvalidCodicil(value.0)
    }
}

/// Add a node at `address` with id `id`, titled when `title` is not blank.
pub fn add_address(graph: &mut Graph, id: Uuid, address: &str, title: &str) -> NodeKey {
    let key = add_node(
        graph,
        Some(id),
        address.to_string(),
        PortablePoint::new(0.0, 0.0),
    );
    if !title.trim().is_empty() {
        apply_graph_delta(
            graph,
            GraphDelta::SetNodeTitle {
                key,
                title: title.trim().to_string(),
            },
        );
    }
    key
}

/// A codicil's graph with its facet store laid in whole: no codicil carries
/// legacy column data, so nothing the snapshot's columns import is kept.
pub fn codicil_graph(
    snapshot: GraphSnapshot,
    facets: NodeFacetStore,
) -> Result<Graph, ProductError> {
    Ok(profiled_codicil_graph(snapshot, facets, None)?)
}

/// The product codicil `bytes` hold, refusing an old or malformed form.
pub fn decode_codicil(bytes: &[u8]) -> Result<ProductCodicilV3, ProductError> {
    Ok(decode_profiled_codicil(bytes)?.product)
}
