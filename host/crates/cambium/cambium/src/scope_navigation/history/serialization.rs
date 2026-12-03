// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

const OLD_HISTORY: &str =
    "Scope navigation is in an old form this build does not read (unversioned history)";

impl<P: ScopeValue, A: ScopeValue> Serialize for ScopeNavigation<P, A> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        WireRef {
            version: WIRE_VERSION,
            lineage: &self.lineage,
            bookmarks: self
                .bookmarks
                .iter()
                .enumerate()
                .map(|(visit, value)| IndexedBookmarkRef { visit, value })
                .collect(),
            remembered: &self.remembered,
        }
        .serialize(serializer)
    }
}

impl<'de, P: ScopeValue, A: ScopeValue> Deserialize<'de> for ScopeNavigation<P, A> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;

        let value = serde_json::Value::deserialize(deserializer)?;
        let object = value
            .as_object()
            .ok_or_else(|| D::Error::custom("Expected scope navigation object"))?;
        // The unversioned history written from 2026-10-23 to 10-24 is refused
        // by name; current-format markers commit to current decoding.
        let current = ["version", "lineage", "bookmarks"]
            .iter()
            .any(|key| object.contains_key(*key));
        if !current && (object.contains_key("entries") || object.contains_key("cursor")) {
            return Err(D::Error::custom(OLD_HISTORY));
        }
        let wire: Wire<P, A> = serde_json::from_value(value).map_err(D::Error::custom)?;
        if wire.version != WIRE_VERSION {
            return Err(D::Error::custom("Unsupported scope navigation version"));
        }
        if wire.bookmarks.len() != wire.lineage.visits.len() {
            return Err(D::Error::custom("Scope bookmark count mismatch"));
        }
        let mut bookmarks = vec![None; wire.lineage.visits.len()];
        for bookmark in wire.bookmarks {
            let Some(slot) = bookmarks.get_mut(bookmark.visit) else {
                return Err(D::Error::custom("Scope bookmark visit out of bounds"));
            };
            if slot.replace(bookmark.value).is_some() {
                return Err(D::Error::custom("Duplicate scope bookmark visit"));
            }
        }
        let bookmarks = bookmarks
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| D::Error::custom("Missing scope bookmark visit"))?;
        let nav = Self {
            lineage: canonical_snapshot(wire.lineage),
            bookmarks,
            remembered: wire.remembered,
        };
        validate_wire_state(&nav.lineage, &nav.bookmarks, &nav.remembered)
            .map_err(D::Error::custom)?;
        Ok(nav)
    }
}
