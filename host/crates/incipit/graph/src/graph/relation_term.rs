// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What a relation row is (declared-lens D20): a held predicate, by IRI, or
//! the pair's traversal events, a family with no predicate. Read through the
//! core and workspace table: match on [`RelationTerm::id`] against the
//! generated ids, and on [`RelationTerm::family`] against the family ids.

use std::fmt;

use mere::model::RelationSelector;
use mere::profile::intern::TermId;

use crate::workspace::{self, ids};

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelationTerm {
    family: TermId,
    /// The predicate's id; `None` for traversal and for an open predicate,
    /// which a row names by its family alone, as views always grouped them.
    id: Option<TermId>,
}

impl RelationTerm {
    /// A relation of `predicate`.
    pub fn predicate(predicate: &str) -> Self {
        Self {
            family: workspace::family_of(predicate),
            id: workspace::id(predicate),
        }
    }

    /// A relation of the core or workspace predicate `id`.
    pub fn of(id: TermId) -> Self {
        Self::predicate(workspace::iri(id))
    }

    /// The pair's traversal events.
    pub fn traversal() -> Self {
        Self {
            family: ids::FAMILY_TRAVERSAL,
            id: None,
        }
    }

    pub fn family(&self) -> TermId {
        self.family
    }

    /// The predicate's generated id, unless it is open or traversal.
    pub fn id(&self) -> Option<TermId> {
        self.id
    }

    /// The predicate IRI, when this names a core or workspace predicate.
    pub fn iri(&self) -> Option<&'static str> {
        self.id.map(workspace::iri)
    }

    pub fn is_traversal(&self) -> bool {
        self.family == ids::FAMILY_TRAVERSAL
    }

    /// A predicate no table here declares: semantic, read by its IRI.
    pub fn is_open(&self) -> bool {
        self.id.is_none() && !self.is_traversal()
    }

    /// The selector a view keys this relation by: its predicate, or its
    /// family for an open predicate and for traversal.
    pub fn selector(&self) -> RelationSelector {
        match self.iri() {
            Some(predicate) => RelationSelector::Predicate(predicate.to_owned()),
            None => workspace::family_selector(self.family),
        }
    }
}

impl fmt::Debug for RelationTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.iri() {
            Some(predicate) => write!(f, "RelationTerm({predicate})"),
            None if self.is_traversal() => write!(f, "RelationTerm(traversal)"),
            None => write!(f, "RelationTerm(open)"),
        }
    }
}
