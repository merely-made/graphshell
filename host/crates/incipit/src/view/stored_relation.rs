// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A hidden relation's IRI as the view sidecar stores it (declared-lens D28):
//! `{"uuid": .., "iri": ..}`, the IRI only off the core pack, the shape
//! incipit-graph's stored predicates take. One saved before D28 is the IRI
//! text and still reads. The sidecar is JSON only.

use mere::model::relation::stored::{predicate_uuid, read_predicate, stored_iri};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

#[derive(Serialize)]
struct Stored<'a> {
    uuid: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    iri: Option<&'a str>,
}

pub(super) fn serialize<S: Serializer>(relation: &str, serializer: S) -> Result<S::Ok, S::Error> {
    Stored {
        uuid: predicate_uuid(relation),
        iri: stored_iri(relation),
    }
    .serialize(serializer)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Read {
    Iri(String),
    Stored {
        uuid: Uuid,
        #[serde(default)]
        iri: Option<String>,
    },
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(match Option::<Read>::deserialize(deserializer)? {
        None => None,
        Some(Read::Iri(iri)) => Some(iri),
        Some(Read::Stored { uuid, iri }) => {
            Some(read_predicate(Some(uuid), iri).map_err(serde::de::Error::custom)?)
        },
    })
}
