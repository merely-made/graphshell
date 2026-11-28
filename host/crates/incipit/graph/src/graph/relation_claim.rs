// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A relation to assert, by IRI (declared-lens D20): its predicate and, for a
//! semantic one, its label. A journal entry written before L7 stored an
//! assertion by family and sub-kind name, `{"Containment": {"sub_kind":
//! "UserFolder"}}`; that reads as the IRI it meant (D17). A claim names its
//! predicate by UUIDv5, and by IRI too only off the core pack (D28), as
//! pandect's sync claim does: `{predicate_uuid, predicate?, label?}`.

use std::fmt;

use mere::model::relation::legacy;
use mere::model::relation::stored::{predicate_uuid, read_predicate, stored_iri};
use rkyv::{Archive, Deserialize, Serialize};
use serde::de::{self, MapAccess, SeqAccess, Visitor};

use crate::workspace;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Archive, Serialize, Deserialize)]
pub struct RelationClaim {
    pub predicate: String,
    pub label: Option<String>,
}

impl RelationClaim {
    pub fn new(predicate: impl Into<String>, label: Option<String>) -> Self {
        Self {
            predicate: predicate.into(),
            label,
        }
    }

    /// A claim of the core or workspace predicate `id`, unlabelled.
    pub fn of(id: mere::profile::intern::TermId) -> Self {
        Self::new(workspace::iri(id), None)
    }

    /// A claim of the core or workspace predicate `id` with `label`.
    pub fn with_label(id: mere::profile::intern::TermId, label: Option<String>) -> Self {
        Self::new(workspace::iri(id), label)
    }

    /// Whether the predicate counts as semantic on the surface.
    pub fn is_semantic(&self) -> bool {
        workspace::vocabulary().is_semantic(&self.predicate)
    }
}

impl serde::Serialize for RelationClaim {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let human = serializer.is_human_readable();
        let iri = stored_iri(&self.predicate);
        let (with_iri, with_label) = (!human || iri.is_some(), !human || self.label.is_some());
        let len = 1 + usize::from(with_iri) + usize::from(with_label);
        let mut state = serializer.serialize_struct("RelationClaim", len)?;
        state.serialize_field("predicate_uuid", &predicate_uuid(&self.predicate))?;
        if with_iri {
            state.serialize_field("predicate", &iri)?;
        }
        if with_label {
            state.serialize_field("label", &self.label)?;
        }
        state.end()
    }
}

impl<'de> serde::Deserialize<'de> for RelationClaim {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_struct(
            "RelationClaim",
            &["predicate_uuid", "predicate", "label"],
            ClaimVisitor,
        )
    }
}

struct ClaimVisitor;

/// The body of a pre-L7 assertion: a sub-kind name and, if semantic, a label.
#[derive(serde::Deserialize)]
struct LegacyBody {
    sub_kind: String,
    #[serde(default)]
    label: Option<String>,
}

impl<'de> Visitor<'de> for ClaimVisitor {
    type Value = RelationClaim;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a predicate's UUID, IRI and label, or a pre-L7 assertion")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let uuid: uuid::Uuid = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
        let iri: Option<String> = seq.next_element()?.unwrap_or(None);
        let label = seq.next_element()?.unwrap_or(None);
        let predicate = read_predicate(Some(uuid), iri).map_err(de::Error::custom)?;
        Ok(RelationClaim { predicate, label })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let (mut uuid, mut iri, mut label, mut old) = (None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "predicate_uuid" => uuid = Some(map.next_value::<uuid::Uuid>()?),
                "predicate" => iri = map.next_value::<Option<String>>()?,
                "label" => label = map.next_value::<Option<String>>()?,
                family => {
                    let body: LegacyBody = map.next_value()?;
                    old = Some(legacy::predicate_iri(family, &body.sub_kind));
                    label = body.label;
                },
            }
        }
        let predicate = match (old, uuid, iri) {
            (Some(old), None, None) => old,
            (None, uuid, iri) => read_predicate(uuid, iri).map_err(de::Error::custom)?,
            _ => return Err(de::Error::custom("a claim names one predicate")),
        };
        Ok(RelationClaim { predicate, label })
    }
}

/// A provenance predicate as a record stores it (D28), or before D28 as its
/// IRI, or before L7 as its sub-kind name (`CopiedFrom`), read as the IRI.
pub fn provenance_predicate<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    mere::model::relation::stored::nested::read(deserializer, |stored| {
        if legacy::is_iri(&stored) {
            stored
        } else {
            legacy::predicate_iri("Provenance", &stored)
        }
    })
}
