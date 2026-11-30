// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Graphshell's workspace pack (declared-lens D13, D20, D22): the surface
//! terms the core pack leaves out, traversal and arrangement. Authored in
//! `packs/workspace.toml`, compiled by build.rs, embedded as canonical bytes
//! and loaded once through Mere's loader as a local, unsigned lens over the
//! core. Every surface payload classifies by [`vocabulary`].

use std::sync::LazyLock;

use eidetic::pack::{Origin, Selection};
use eidetic::schema::TrustEnvelope;
use mere::model::{GraphStratum, RelationSelector, Vocabulary};
use mere::profile::intern::{TermId, TermTable};
use mere::profile::load::{Limits, Profile, load_local_lens};
use mere::profile::resolve::{Offered, PackRef, PackSource};

/// The workspace pack's canonical CBOR.
pub static WORKSPACE_PACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/workspace_pack.cbor"));

/// The core pack interns first, so workspace ids start after its terms.
const CORE: u32 = mere::profile::core::ids::TERMS.len() as u32;

/// The workspace terms' dense ids, generated from the workspace pack.
pub mod ids {
    use super::CORE;
    use mere::profile::intern::TermId;

    include!(concat!(env!("OUT_DIR"), "/workspace_ids.rs"));
}

struct Bundled;

impl PackSource for Bundled {
    fn offer(&self, id: &str) -> Vec<Offered> {
        if id != ids::PACK_ID {
            return Vec::new();
        }
        vec![Offered {
            canonical: WORKSPACE_PACK.to_vec(),
            envelope: TrustEnvelope::self_asserted(),
            origin: Origin::Local,
        }]
    }

    fn handler_known(&self, _: &str) -> bool {
        false
    }
}

static PROFILE: LazyLock<Profile> = LazyLock::new(|| {
    let lens = PackRef::Select(Selection {
        pack: ids::PACK_ID.to_owned(),
        version: ids::PACK_VERSION.to_owned(),
    });
    load_local_lens(&lens, &Bundled, &Limits::default()).expect("the bundled workspace pack loads")
});

/// The core profile with the workspace pack layered on it, loaded once.
pub fn profile() -> &'static Profile {
    &PROFILE
}

/// The core and workspace terms.
pub fn terms() -> &'static TermTable {
    &PROFILE.terms
}

/// The vocabulary every surface payload classifies by.
pub fn vocabulary() -> Vocabulary {
    Vocabulary::new(terms())
}

/// A core or workspace term's IRI.
///
/// # Panics
///
/// When `id` is neither.
pub fn iri(id: TermId) -> &'static str {
    terms().iri(id).expect("a core or workspace term id")
}

/// The id of `predicate` in the core and workspace table.
pub fn id(predicate: &str) -> Option<TermId> {
    terms().id(predicate)
}

/// The family a relation of `predicate` counts in on the surface.
pub fn family_of(predicate: &str) -> TermId {
    vocabulary().relation_family(predicate)
}

/// Every relation of the core or workspace family `family`.
pub fn family_selector(family: TermId) -> RelationSelector {
    RelationSelector::Family(iri(family).to_owned())
}

/// The stratum the core and workspace table places `predicate` in, when it
/// is a predicate there.
pub fn predicate_stratum(predicate: &str) -> Option<GraphStratum> {
    terms()
        .entry(predicate)
        .filter(|entry| entry.kind == eidetic::pack::TermKind::Predicate)
        .map(|entry| entry.row.stratum)
}

/// A family's name as views record it: its IRI's local name (`containment`).
pub fn family_name(family: TermId) -> &'static str {
    let iri = iri(family);
    iri.rsplit_once('#').map_or(iri, |(_, local)| local)
}

/// The core or workspace family a recorded name, in any case, names.
pub fn family_named(name: &str) -> Option<TermId> {
    let id = id(&mere::model::relation::legacy::family_iri(name))?;
    (terms().get(id)?.kind == eidetic::pack::TermKind::Family).then_some(id)
}

/// A family's display name, its pack label (`Containment`, D29).
pub fn family_label(family: TermId) -> Option<&'static str> {
    terms()
        .get(family)
        .filter(|entry| entry.kind == eidetic::pack::TermKind::Family)
        .map(|entry| entry.display_label("en"))
}

/// A relation's text read from subject to object, or with `incoming` from
/// object to subject (declared-lens D29, D33): its predicate row's label or
/// inverse label, the label where a row declares no inverse. An undeclared
/// predicate, `None`, takes the core pack's label defaults (D39).
pub fn relation_label(id: Option<TermId>, incoming: bool) -> &'static str {
    match id.and_then(|id| terms().get(id)) {
        Some(entry) => {
            let label = entry.display_label("en");
            if incoming {
                entry.display_inverse_label("en").unwrap_or(label)
            } else {
                label
            }
        },
        None => {
            let defaults = terms().label_defaults();
            let map = if incoming {
                &defaults.inverse_labels
            } else {
                &defaults.labels
            };
            map.get("en").map_or("", String::as_str)
        },
    }
}

/// A relation's short label, the noun a list, a picker or a qualifier shows
/// (D33, D43): its predicate row's, else its label; an undeclared predicate,
/// `None`, takes the core pack's default (D39).
pub fn relation_short_label(id: Option<TermId>) -> &'static str {
    match id.and_then(|id| terms().get(id)) {
        Some(entry) => entry.display_short_label("en"),
        None => terms()
            .label_defaults()
            .short_labels
            .get("en")
            .map_or("", String::as_str),
    }
}

/// Whether `predicate` is a workspace term rather than a core one.
pub fn is_workspace_term(predicate: &str) -> bool {
    id(predicate).is_some_and(|id| id.0 >= CORE)
}

/// Term lists the tests build fixtures from.
#[cfg(test)]
pub(crate) mod test_terms {
    use super::*;

    /// Every predicate of `family` in the core and workspace table, in id order.
    pub(crate) fn predicates(family: TermId) -> Vec<&'static str> {
        terms()
            .iter()
            .filter(|(_, e)| {
                e.kind == eidetic::pack::TermKind::Predicate && e.family_id == Some(family)
            })
            .map(|(_, e)| e.iri.as_str())
            .collect()
    }

    /// A predicate's local name, for readable fixture ids.
    pub(crate) fn local(iri: &str) -> &str {
        iri.rsplit_once('#').map_or(iri, |(_, local)| local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mere::profile::intern::Durability;

    /// Each generated constant names the loaded table's id for its IRI.
    #[test]
    fn generated_ids_are_the_loaded_ids() {
        for (iri, id) in ids::TERMS {
            assert_eq!(terms().id(iri), Some(id), "{iri}");
        }
        assert_eq!(terms().len(), CORE as usize + ids::TERMS.len());
        for (iri, id) in mere::profile::core::ids::TERMS {
            assert_eq!(terms().id(iri), Some(id), "core {iri}");
        }
    }

    #[test]
    fn arrangement_is_surface_and_tile_groups_last_a_session() {
        let frame = iri(ids::REL_ARRANGEMENT_FRAME_MEMBER);
        let tile = iri(ids::REL_ARRANGEMENT_TILE_GROUP);
        assert_eq!(family_of(frame), ids::FAMILY_ARRANGEMENT);
        assert_eq!(predicate_stratum(frame), Some(GraphStratum::Surface));
        assert_eq!(
            terms().row(frame).durability,
            Durability::RetainedUntilCompaction
        );
        assert_eq!(terms().row(tile).durability, Durability::Session);
        assert!(vocabulary().is_session_only(iri(ids::REL_ARRANGEMENT_SPLIT_PAIR)));
        assert!(is_workspace_term(tile));
        assert!(!is_workspace_term(mere::profile::core::iri(
            mere::profile::core::ids::REL_CITES
        )));
        assert_eq!(predicate_stratum(iri(ids::FAMILY_TRAVERSAL)), None);
    }

    #[test]
    fn workspace_pack_resolves_through_the_common_loader_over_core_containment() {
        let profile = profile();
        assert_eq!(profile.selection.lens.id, ids::PACK_ID);
        let workspace_pin = profile
            .selection
            .pins
            .iter()
            .find(|resolved| resolved.pin.id == ids::PACK_ID)
            .expect("the Graphshell workspace pack is selected");
        assert!(workspace_pin.pin.matches(WORKSPACE_PACK));
        assert!(
            profile
                .selection
                .pins
                .iter()
                .any(|resolved| { resolved.pin.id == mere::profile::core::CORE_PACK_ID })
        );

        use mere::profile::core::ids as core_ids;

        let containment = mere::profile::core::iri(core_ids::FAMILY_CONTAINMENT);
        assert_eq!(
            family_named("containment"),
            Some(core_ids::FAMILY_CONTAINMENT)
        );
        assert_eq!(
            profile.terms.id(containment),
            Some(core_ids::FAMILY_CONTAINMENT)
        );
        assert_eq!(
            predicate_stratum(mere::profile::core::iri(
                core_ids::REL_CONTAINMENT_COLLECTION_MEMBER
            )),
            Some(GraphStratum::Surface),
            "containment stays in the core pack and is observed as Surface"
        );
        assert!(
            ids::TERMS
                .iter()
                .all(|(iri, _)| profile.terms.id(iri).is_some())
        );
        assert_eq!(relation_label(Some(ids::REL_TRAVERSAL), false), "Went to");
        assert_eq!(
            relation_label(Some(ids::REL_TRAVERSAL), true),
            "Reached from"
        );
        assert_eq!(relation_short_label(Some(ids::REL_TRAVERSAL)), "Traversal");
        assert!(
            ids::TERMS
                .iter()
                .filter(|(iri, _)| iri.starts_with("https://mere.computer/ns/trigger#"))
                .all(|(_, id)| profile
                    .terms
                    .get(*id)
                    .is_some_and(|entry| { entry.kind == eidetic::pack::TermKind::Class }))
        );
        assert!(
            ids::TERMS
                .iter()
                .all(|(iri, _)| !iri.contains("containment."))
        );
    }
}
