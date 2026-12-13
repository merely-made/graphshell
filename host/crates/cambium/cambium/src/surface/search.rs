// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! An owner-published search for surface followers (Turnstone synthesis plan
//! D56: a pane publishes a search and the Omnibar reads it).
//!
//! A surface says what it can search right now, answers a query with rows, and
//! takes back the row a follower picked, so any pane can offer one. This
//! mirrors the controls beside it: the owner stamps what it publishes with a
//! `revision`, the follower echoes the revision it saw, and the owner refuses
//! a query or an activation whose revision is no longer the current one.
//! Added 2026-12-13; additive to v1.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{ContainedSession, RetainedSurfaceSession};

/// What a stale query or activation is told.
pub const STALE_SEARCH: &str = "The results changed. Search again.";

/// What a surface offers to search right now. `revision` is an opaque token
/// the surface changes whenever the searchable material changes, so a
/// follower knows to ask again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSearch {
    pub revision: String,
    /// Names the material, for example `Kept pages`.
    pub label: String,
    /// The command wording a host shows, for example `Search kept pages`.
    pub prompt: String,
}

/// A follower's query, echoing the revision of the [`SurfaceSearch`] it saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSearchQuery {
    pub revision: String,
    pub text: String,
    /// The most rows the follower wants back.
    pub limit: usize,
}

/// One row of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSearchRow {
    pub id: String,
    pub title: String,
    pub detail: Option<String>,
}

/// An answer to a query. `revision` stamps this result set; `summary` is a
/// short line in plain words (for example `3 matches`), empty when there is
/// nothing to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSearchRows {
    pub revision: String,
    pub rows: Vec<SurfaceSearchRow>,
    pub summary: String,
}

/// A follower's pick of one row, echoing the revision of the rows it saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceSearchActivation {
    pub revision: String,
    pub id: String,
}

impl SurfaceSearch {
    /// Check a query against what this surface offers now: the revision must
    /// be the current one. A session calls this on the search it would
    /// publish now.
    pub fn admit(&self, query: &SurfaceSearchQuery) -> Result<(), String> {
        if query.revision != self.revision {
            return Err(STALE_SEARCH.into());
        }
        Ok(())
    }
}

impl SurfaceSearchRows {
    /// Check an activation against these rows: the revision must be the
    /// current one and the row one that was offered. Returns that row.
    pub fn admit(&self, activation: &SurfaceSearchActivation) -> Result<&SurfaceSearchRow, String> {
        if activation.revision != self.revision {
            return Err(STALE_SEARCH.into());
        }
        self.rows
            .iter()
            .find(|row| row.id == activation.id)
            .ok_or_else(|| "That result is no longer offered.".into())
    }
}

impl<S: RetainedSurfaceSession> ContainedSession<S> {
    /// Search the wrapped session; a panic retires it like any other call.
    pub(super) fn search_contained(
        &mut self,
        query: SurfaceSearchQuery,
    ) -> Result<SurfaceSearchRows, String> {
        if self.failed() {
            return Err("The surface is unavailable.".into());
        }
        match catch_unwind(AssertUnwindSafe(|| self.session.search(query))) {
            Ok(result) => result,
            Err(payload) => {
                self.record("search", payload);
                Err("The surface is unavailable.".into())
            },
        }
    }

    /// Activate a row of the wrapped session; a panic retires it likewise.
    pub(super) fn activate_search_row_contained(
        &mut self,
        activation: SurfaceSearchActivation,
    ) -> Result<(), String> {
        if self.failed() {
            return Err("The surface is unavailable.".into());
        }
        match catch_unwind(AssertUnwindSafe(|| self.session.activate_search_row(activation))) {
            Ok(result) => result,
            Err(payload) => {
                self.record("activate_search_row", payload);
                Err("The surface is unavailable.".into())
            },
        }
    }
}

#[cfg(test)]
mod tests;
