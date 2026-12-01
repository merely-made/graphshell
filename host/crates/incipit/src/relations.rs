// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Shared product relation choices and family filters over the workspace vocabulary.

use kernel::graph::RelationClaim;
use kernel::workspace::ids as workspace_ids;
use mere::profile::core::ids as core_ids;
use mere::profile::intern::TermId;

/// The predicates the detail and relationships surfaces offer, by generated id
/// (declared-lens D20, D36); a picker shows each one's short label (D33, D44).
pub const EDITABLE_RELATIONS: [TermId; 5] = [
    core_ids::REL_USER_GROUPED,
    core_ids::REL_CITES,
    core_ids::REL_HYPERLINK,
    core_ids::REL_CONTAINMENT_COLLECTION_MEMBER,
    workspace_ids::REL_ARRANGEMENT_FRAME_MEMBER,
];

/// A picker's text for a product relation: its predicate's short label.
pub fn relation_label(predicate: TermId) -> &'static str {
    kernel::workspace::relation_short_label(Some(predicate))
}

/// The family filter's choices: every relation, then each core and workspace
/// family by generated id (D20, D36).
pub const FAMILY_FILTERS: [Option<TermId>; 7] = [
    None,
    Some(core_ids::FAMILY_SEMANTIC),
    Some(workspace_ids::FAMILY_TRAVERSAL),
    Some(core_ids::FAMILY_CONTAINMENT),
    Some(workspace_ids::FAMILY_ARRANGEMENT),
    Some(core_ids::FAMILY_IMPORTED),
    Some(core_ids::FAMILY_PROVENANCE),
];

/// A family filter choice's text: the family's pack label, or "All relations"
/// for no filter.
pub fn family_filter_label(family: Option<TermId>) -> &'static str {
    family.map_or("All relations", |family| {
        kernel::workspace::family_label(family).unwrap_or_default()
    })
}

/// Whether a relation of `family` passes a family filter.
pub fn family_accepts(filter: Option<TermId>, family: TermId) -> bool {
    filter.is_none_or(|kept| kept == family)
}

/// The claim a product relation writes: the core or workspace predicate
/// `predicate`, unlabelled (D20, D36). `None` when the id names no predicate.
pub fn product_claim(predicate: TermId) -> Option<RelationClaim> {
    let iri = kernel::workspace::terms().iri(predicate)?;
    kernel::workspace::predicate_stratum(iri).map(|_| RelationClaim::of(predicate))
}
