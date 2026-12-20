use std::sync::LazyLock;

use eidetic::pack::{Origin, Selection};
use eidetic::schema::TrustEnvelope;
use mere::model::{GraphStratum, RelationSelector, Vocabulary};
use mere::profile::intern::{TermId, TermTable};
use mere::profile::load::{Limits, Profile, load_local_lens};
use mere::profile::resolve::{Offered, PackRef, PackSource};

pub static WORKSPACE_PACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/workspace_pack.cbor"));

const CORE: u32 = mere::profile::core::ids::TERMS.len() as u32;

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

pub fn profile() -> &'static Profile {
    &PROFILE
}

pub fn terms() -> &'static TermTable {
    &PROFILE.terms
}

pub fn vocabulary() -> Vocabulary {
    Vocabulary::new(terms())
}

pub fn iri(id: TermId) -> &'static str {
    terms().iri(id).expect("a core or workspace term id")
}

pub fn id(predicate: &str) -> Option<TermId> {
    terms().id(predicate)
}

pub fn family_of(predicate: &str) -> TermId {
    vocabulary().relation_family(predicate)
}

pub fn family_selector(family: TermId) -> RelationSelector {
    RelationSelector::Family(iri(family).to_owned())
}

pub fn predicate_stratum(predicate: &str) -> Option<GraphStratum> {
    terms()
        .entry(predicate)
        .filter(|entry| entry.kind == eidetic::pack::TermKind::Predicate)
        .map(|entry| entry.row.stratum)
}

pub fn family_name(family: TermId) -> &'static str {
    let iri = iri(family);
    iri.rsplit_once('#').map_or(iri, |(_, local)| local)
}

pub fn family_named(name: &str) -> Option<TermId> {
    let id = id(&mere::model::relation::legacy::family_iri(name))?;
    (terms().get(id)?.kind == eidetic::pack::TermKind::Family).then_some(id)
}

pub fn family_label(family: TermId) -> Option<&'static str> {
    terms()
        .get(family)
        .filter(|entry| entry.kind == eidetic::pack::TermKind::Family)
        .map(|entry| entry.display_label("en"))
}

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

pub fn is_workspace_term(predicate: &str) -> bool {
    id(predicate).is_some_and(|id| id.0 >= CORE)
}

#[cfg(test)]
pub(crate) mod test_terms {
    use super::*;

    pub(crate) fn predicates(family: TermId) -> Vec<&'static str> {
        terms()
            .iter()
            .filter(|(_, e)| {
                e.kind == eidetic::pack::TermKind::Predicate && e.family_id == Some(family)
            })
            .map(|(_, e)| e.iri.as_str())
            .collect()
    }

    pub(crate) fn local(iri: &str) -> &str {
        iri.rsplit_once('#').map_or(iri, |(_, local)| local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mere::profile::intern::Durability;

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
