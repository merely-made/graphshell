use kernel::graph::RelationClaim;
use kernel::workspace::ids as workspace_ids;
use mere::profile::core::ids as core_ids;
use mere::profile::intern::TermId;

pub const EDITABLE_RELATIONS: [TermId; 5] = [
    core_ids::REL_USER_GROUPED,
    core_ids::REL_CITES,
    core_ids::REL_HYPERLINK,
    core_ids::REL_CONTAINMENT_COLLECTION_MEMBER,
    workspace_ids::REL_ARRANGEMENT_FRAME_MEMBER,
];

pub fn relation_label(predicate: TermId) -> &'static str {
    kernel::workspace::relation_short_label(Some(predicate))
}

pub const FAMILY_FILTERS: [Option<TermId>; 7] = [
    None,
    Some(core_ids::FAMILY_SEMANTIC),
    Some(workspace_ids::FAMILY_TRAVERSAL),
    Some(core_ids::FAMILY_CONTAINMENT),
    Some(workspace_ids::FAMILY_ARRANGEMENT),
    Some(core_ids::FAMILY_IMPORTED),
    Some(core_ids::FAMILY_PROVENANCE),
];

pub fn family_filter_label(family: Option<TermId>) -> &'static str {
    family.map_or("All relations", |family| {
        kernel::workspace::family_label(family).unwrap_or_default()
    })
}

pub fn family_accepts(filter: Option<TermId>, family: TermId) -> bool {
    filter.is_none_or(|kept| kept == family)
}

pub fn product_claim(predicate: TermId) -> Option<RelationClaim> {
    let iri = kernel::workspace::terms().iri(predicate)?;
    kernel::workspace::predicate_stratum(iri).map(|_| RelationClaim::of(predicate))
}
