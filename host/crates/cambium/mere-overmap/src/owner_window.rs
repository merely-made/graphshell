// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Only Focus crosses the application's door. Requests and frames travel
//! between the resident and its own desktop child over inherited pipes.
use pandect::{DomainId, MereId, SessionId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    pub mere_id: Option<MereId>,
    pub domain: Option<DomainId>,
    pub graph: Option<SessionId>,
}

impl Focus {
    /// Decode the focus passed to the resident command, without opening a store.
    pub fn from_address(address: &str) -> Result<Self, String> {
        if address == "@local" {
            return Ok(Self::default());
        }
        let (mere, graph) = address
            .split_once('/')
            .map_or((address, None), |(domain, id)| (domain, Some(id)));
        let (domain, id) = mere
            .split_once('@')
            .map_or((mere, None), |(domain, id)| (domain, Some(id)));
        let mere_id = match id {
            None | Some("unverified") => None,
            Some(id) => Some(MereId(id.parse().map_err(|_| "invalid mere ID")?)),
        };
        let graph = graph
            .map(|id| id.parse().map(SessionId::from_uuid))
            .transpose()
            .map_err(|_| "invalid graph ID")?;
        Ok(Self {
            domain: Some(DomainId::new(domain).map_err(|e| e.to_string())?),
            mere_id,
            graph,
        })
    }

    pub fn matches(&self, domain: &DomainId, id: MereId) -> bool {
        self.domain.as_ref() == Some(domain) && self.mere_id == Some(id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub domain: DomainId,
    pub id: MereId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    Focus(Focus),
    Browse,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Read(Page),
    OpenFull(Focus),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    Reveal,
    Focus {
        focus: Focus,
        apps: Option<Vec<String>>,
        people: Option<(String, Option<Vec<String>>)>,
        available: bool,
    },
    Browse(Option<Vec<CatalogEntry>>),
    Notice(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_familiar_domain_is_not_proof_of_the_same_mere() {
        let domain = DomainId::new("notes").unwrap();
        let first = MereId("00000000-0000-0000-0000-000000000001".parse().unwrap());
        let second = MereId("00000000-0000-0000-0000-000000000002".parse().unwrap());
        let mut focus = Focus {
            domain: Some(domain.clone()),
            ..Focus::default()
        };
        assert!(!focus.matches(&domain, first));
        focus.mere_id = Some(first);
        assert!(focus.matches(&domain, first));
        assert!(!focus.matches(&domain, second));
        assert!(!focus.matches(&DomainId::new("reading").unwrap(), first));
        assert_eq!(Focus::from_address("@local").unwrap(), Focus::default());
        assert_eq!(
            Focus::from_address("notes@00000000-0000-0000-0000-000000000001").unwrap(),
            focus
        );
        assert!(
            !Focus::from_address("notes@unverified")
                .unwrap()
                .matches(&domain, first)
        );
        assert!(Focus::from_address("notes@bad-id").is_err());
        assert!(Focus::from_address("notes@unverified/not-a-graph").is_err());
    }
}
