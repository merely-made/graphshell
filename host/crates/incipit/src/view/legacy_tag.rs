use mere::model::relation::legacy;
use mere::profile::core::{self, ids};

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

pub(super) fn iri(tag: u32) -> String {
    let (family, sub) = ((tag >> 24) as usize, tag & 0x00ff_ffff);
    match (family, sub) {
        (0, OPEN_PREDICATE) => return core::iri(ids::FAMILY_SEMANTIC).to_owned(),
        (1, 0) => return legacy::family_iri("Traversal"),
        _ => {},
    }
    FAMILIES
        .get(family)
        .and_then(|(name, subs)| Some((name, subs.get(sub as usize)?)))
        .map(|(name, sub)| legacy::predicate_iri(name, sub))
        .unwrap_or_else(|| format!("urn:mere:relation-tag:{tag:#010x}"))
}
