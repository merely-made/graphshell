use std::fmt;

use mere::model::RelationSelector;
use mere::profile::intern::TermId;

use crate::workspace::{self, ids};

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelationTerm {
    family: TermId,
    id: Option<TermId>,
}

impl RelationTerm {
    pub fn predicate(predicate: &str) -> Self {
        Self {
            family: workspace::family_of(predicate),
            id: workspace::id(predicate),
        }
    }

    pub fn of(id: TermId) -> Self {
        Self::predicate(workspace::iri(id))
    }

    pub fn traversal() -> Self {
        Self {
            family: ids::FAMILY_TRAVERSAL,
            id: None,
        }
    }

    pub fn family(&self) -> TermId {
        self.family
    }

    pub fn id(&self) -> Option<TermId> {
        self.id
    }

    pub fn iri(&self) -> Option<&'static str> {
        self.id.map(workspace::iri)
    }

    pub fn is_traversal(&self) -> bool {
        self.family == ids::FAMILY_TRAVERSAL
    }

    pub fn is_open(&self) -> bool {
        self.id.is_none() && !self.is_traversal()
    }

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
