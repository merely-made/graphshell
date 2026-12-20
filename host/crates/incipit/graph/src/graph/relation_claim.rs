use std::fmt;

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

    pub fn of(id: mere::profile::intern::TermId) -> Self {
        Self::new(workspace::iri(id), None)
    }

    pub fn with_label(id: mere::profile::intern::TermId, label: Option<String>) -> Self {
        Self::new(workspace::iri(id), label)
    }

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

impl<'de> Visitor<'de> for ClaimVisitor {
    type Value = RelationClaim;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a predicate's UUID, IRI and label")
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
        let (mut uuid, mut iri, mut label) = (None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "predicate_uuid" => uuid = Some(map.next_value::<uuid::Uuid>()?),
                "predicate" => iri = map.next_value::<Option<String>>()?,
                "label" => label = map.next_value::<Option<String>>()?,
                _ => return Err(crate::old_form::refuse(crate::old_form::FAMILY_NAMES)),
            }
        }
        let predicate = read_predicate(uuid, iri).map_err(de::Error::custom)?;
        Ok(RelationClaim { predicate, label })
    }
}

pub fn provenance_predicate<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    mere::model::relation::stored::nested::deserialize(deserializer)
}
