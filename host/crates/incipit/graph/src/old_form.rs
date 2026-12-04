// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Old forms the kernel's own records refuse by name (long-runs D77, D82),
//! in the words Mere's `model::old_form` uses, so a session open names the
//! entry and the form whichever reader met it.

/// Relations named by family and sub-kind, as engines before L7 stored them.
pub(crate) const FAMILY_NAMES: &str = "relations named by family and sub-kind";
/// A navigation trigger by its variant name, as stored before declared-lens D34.
pub(crate) const TRIGGER_NAME: &str = "a navigation trigger named before D34";

/// A graph snapshot written before the assertion schema (schema 0).
pub const SNAPSHOT_BEFORE_ASSERTION_SCHEMA: &str = "a snapshot before the assertion schema";
/// Node metadata in the pre-facet snapshot columns.
pub const NODE_METADATA_COLUMNS: &str = "node metadata columns";
/// Inline image bytes on a snapshot node, before content-addressed images.
pub const IMAGES_INSIDE_THE_GRAPH: &str = "images inside the graph";
/// A node whose address is only in the `url` field, before typed addresses.
pub const ADDRESS_IN_URL_ALONE: &str = "a node address in the url field alone";

/// The phrase a refusal carries ahead of the form in brackets.
const PHRASE: &str = "in an old form this build does not read (";

/// The serde error for a record in `form`.
pub(crate) fn refuse<E: serde::de::Error>(form: &str) -> E {
    E::custom(format!("{PHRASE}{form})"))
}

/// The form an error's text names, if it is an old-form refusal, whichever
/// reader (this crate's or Mere's) refused.
pub fn form_in(error: &str) -> Option<&str> {
    let (_, rest) = error.split_once(PHRASE)?;
    rest.split_once(')').map(|(form, _)| form)
}

/// The refusal of the record at `key`, stored in `form` (long-runs D77).
pub fn refusal(key: &str, form: &str) -> String {
    format!("{key} is {PHRASE}{form}); it is left as it is")
}

#[cfg(test)]
mod tests {
    use crate::graph::{RelationClaim, SurfaceEdge};
    use crate::persistence::PersistedSurfaceEdge;
    use crate::persistence_surface_edge::persisted_surface_edge;

    fn refused<T: serde::de::DeserializeOwned + std::fmt::Debug>(
        json: serde_json::Value,
    ) -> String {
        serde_json::from_value::<T>(json).unwrap_err().to_string()
    }

    fn names(error: &str, form: &str) -> bool {
        error.contains(&format!("in an old form this build does not read ({form})"))
    }

    #[test]
    fn a_relation_claim_by_family_name_is_refused_by_name() {
        let current = serde_json::to_value(RelationClaim::of(mere::profile::core::ids::REL_CITES));
        assert!(serde_json::from_value::<RelationClaim>(current.unwrap()).is_ok());
        let error = refused::<RelationClaim>(serde_json::json!({ "Containment": "UrlPath" }));
        assert!(names(&error, super::FAMILY_NAMES), "{error}");
    }

    #[test]
    fn a_surface_row_with_family_sidecars_is_refused_by_name() {
        let edge = persisted_surface_edge("a".into(), "b".into(), &SurfaceEdge::new());
        let mut json = serde_json::to_value(&edge).unwrap();
        assert!(serde_json::from_value::<PersistedSurfaceEdge>(json.clone()).is_ok());
        json["containment"] = serde_json::json!({ "sub_kinds": ["UrlPath"] });
        let error = refused::<PersistedSurfaceEdge>(json);
        assert!(names(&error, super::FAMILY_NAMES), "{error}");
    }
}
