// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The ordinal tags hidden relations carried before L7, read as the IRIs they
//! meant (declared-lens D19). A tag was the family's ordinal shifted left 24
//! plus the sub-kind's ordinal, in the old enums' declaration order, with the
//! all-ones sub-ordinal in the semantic byte for any open predicate. The names
//! here are conversion only: each pair reads through the engine's old-name
//! reader, [`legacy::predicate_iri`].

use mere::model::relation::legacy;
use mere::profile::core::{self, ids};

/// The families by ordinal, with their sub-kinds by ordinal.
const FAMILIES: [(&str, &[&str]); 6] = [
    (
        "Semantic",
        &[
            "Hyperlink",
            "UserGrouped",
            "AgentDerived",
            "Cites",
            "Quotes",
            "Summarizes",
            "Elaborates",
            "ExampleOf",
            "Supports",
            "Contradicts",
            "Questions",
            "SameEntityAs",
            "DuplicateOf",
            "CanonicalMirrorOf",
            "DependsOn",
            "Blocks",
            "NextStep",
        ],
    ),
    ("Traversal", &[]),
    (
        "Containment",
        &[
            "UrlPath",
            "Domain",
            "FileSystem",
            "UserFolder",
            "ClipSource",
            "NotebookSection",
            "CollectionMember",
        ],
    ),
    ("Arrangement", &["FrameMember", "TileGroup", "SplitPair"]),
    (
        "Imported",
        &[
            "BookmarkFolder",
            "HistoryImport",
            "SessionImport",
            "RssMembership",
            "FileSystemImport",
            "ArchiveMembership",
            "SharedCollection",
        ],
    ),
    (
        "Provenance",
        &[
            "ClippedFrom",
            "ExcerptedFrom",
            "SummarizedFrom",
            "TranslatedFrom",
            "RewrittenFrom",
            "GeneratedFrom",
            "ExtractedFrom",
            "ImportedFromSource",
            "CopiedFrom",
            "MergedFrom",
        ],
    ),
];

const OPEN_PREDICATE: u32 = 0x00ff_ffff;

/// The IRI an old tag named: a predicate's, or for traversal and any open
/// predicate the family's. A tag no engine wrote keeps its value, opaque.
pub(super) fn iri(tag: u32) -> String {
    let (family, sub) = ((tag >> 24) as usize, tag & 0x00ff_ffff);
    match (family, sub) {
        (0, OPEN_PREDICATE) => return core::iri(ids::FAMILY_SEMANTIC).to_owned(),
        // A workspace family: the scheme its IRI was minted by.
        (1, 0) => return legacy::family_iri("Traversal"),
        _ => {},
    }
    FAMILIES
        .get(family)
        .and_then(|(name, subs)| Some((name, subs.get(sub as usize)?)))
        .map(|(name, sub)| legacy::predicate_iri(name, sub))
        .unwrap_or_else(|| format!("urn:mere:relation-tag:{tag:#010x}"))
}
