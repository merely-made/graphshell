use std::collections::BTreeSet;
use std::io::{self, Write};

use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};
use uuid::Uuid;

use super::{EdgePayload, Graph, SemanticStatement};
use crate::persistence::PersistedEdge;
use crate::types::GraphScope;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceEdgesBoundError {
    MissingEndpoint,
    EdgeLimitExceeded,
    ByteLimitExceeded,
    Serialization,
}

impl std::fmt::Display for ResourceEdgesBoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::MissingEndpoint => "resource pair endpoint missing",
            Self::EdgeLimitExceeded => "resource pair edge limit exceeded",
            Self::ByteLimitExceeded => "resource pair byte limit exceeded",
            Self::Serialization => "resource pair serialization failed",
        };
        f.write_str(message)
    }
}

impl std::error::Error for ResourceEdgesBoundError {}

impl Graph {
    pub fn persisted_resource_edges_between_bounded(
        &self,
        from: Uuid,
        to: Uuid,
        max_edges: usize,
        max_bytes: usize,
    ) -> Result<Vec<PersistedEdge>, ResourceEdgesBoundError> {
        let (Some(source), Some(target)) =
            (self.resources.key_of(&from), self.resources.key_of(&to))
        else {
            return Err(ResourceEdgesBoundError::MissingEndpoint);
        };
        let pair = || self.resources.inner().edges_connecting(source, target);
        let mut count = 0usize;
        for _ in pair() {
            if count == max_edges {
                return Err(ResourceEdgesBoundError::EdgeLimitExceeded);
            }
            count += 1;
        }

        measure_array(pair().map(|edge| edge.weight()), max_bytes)?;
        measure_array(
            pair().map(|edge| BorrowedEdge::new(from, to, edge.weight())),
            max_bytes,
        )?;

        Ok(pair()
            .map(|edge| {
                let payload = edge.weight();
                let mut persisted = super::snapshot::persisted_edge_for_ids(from, to, payload);
                persisted.assertions = Some(
                    payload
                        .assertions()
                        .iter()
                        .map(super::snapshot::to::persisted_assertion)
                        .collect(),
                );
                persisted
            })
            .collect())
    }
}

struct BoundedWriter {
    bytes: usize,
    limit: usize,
    exceeded: bool,
}

impl Write for BoundedWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self.bytes.checked_add(buffer.len()) {
            Some(total) if total <= self.limit => {
                self.bytes = total;
                Ok(buffer.len())
            },
            _ => {
                self.exceeded = true;
                Err(io::Error::other("byte limit exceeded"))
            },
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn measure_array<I, T>(items: I, limit: usize) -> Result<(), ResourceEdgesBoundError>
where
    I: IntoIterator<Item = T>,
    T: Serialize,
{
    let mut writer = BoundedWriter {
        bytes: 0,
        limit,
        exceeded: false,
    };
    let result = (|| -> Result<(), serde_json::Error> {
        writer.write_all(b"[").map_err(serde_json::Error::io)?;
        let mut first = true;
        for item in items {
            if !first {
                writer.write_all(b",").map_err(serde_json::Error::io)?;
            }
            first = false;
            serde_json::to_writer(&mut writer, &item)?;
        }
        writer.write_all(b"]").map_err(serde_json::Error::io)?;
        Ok(())
    })();
    match result {
        Ok(()) => Ok(()),
        Err(_) if writer.exceeded => Err(ResourceEdgesBoundError::ByteLimitExceeded),
        Err(_) => Err(ResourceEdgesBoundError::Serialization),
    }
}

#[derive(Serialize)]
pub(super) struct BorrowedEdge<'a> {
    from_node_id: String,
    to_node_id: String,
    assertions: BorrowedAssertions<'a>,
}

impl<'a> BorrowedEdge<'a> {
    pub(super) fn new(from: Uuid, to: Uuid, payload: &'a EdgePayload) -> Self {
        Self {
            from_node_id: from.to_string(),
            to_node_id: to.to_string(),
            assertions: BorrowedAssertions(payload.assertions()),
        }
    }
}

struct BorrowedAssertions<'a>(&'a [SemanticStatement]);

impl Serialize for BorrowedAssertions<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for statement in self.0 {
            seq.serialize_element(&BorrowedStatement(statement))?;
        }
        seq.end()
    }
}

struct BorrowedStatement<'a>(&'a SemanticStatement);

impl Serialize for BorrowedStatement<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let statement = self.0;
        let mut state = serializer.serialize_struct("PersistedSemanticStatement", 10)?;
        state.serialize_field("statement_id", &statement.statement_id)?;
        let iri = mere::model::relation::stored::stored_iri(&statement.predicate);
        let uuid = mere::model::relation::stored::predicate_uuid(&statement.predicate);
        state.serialize_field("predicate_uuid", &Some(uuid))?;
        if iri.is_some() {
            state.serialize_field("predicate", &iri)?;
        }
        if statement.label.is_some() {
            state.serialize_field("label", &statement.label)?;
        }
        if statement.graph_scope != GraphScope::Default {
            state.serialize_field("graph_scope", &statement.graph_scope)?;
        }
        if statement.provenance_iri.is_some() {
            state.serialize_field("provenance_iri", &statement.provenance_iri)?;
        }
        if statement.asserted_at_ms.is_some() {
            state.serialize_field("asserted_at_ms", &statement.asserted_at_ms)?;
        }
        if statement.first_asserted_ms.is_some() || statement.asserted_at_ms.is_some() {
            state.serialize_field("first_asserted_ms", &statement.first_asserted_ms)?;
        }
        if statement.withdrawn.is_some() {
            state.serialize_field("withdrawn", &statement.withdrawn)?;
        }
        if !statement.basis.is_empty() || statement.label.is_some() {
            state.serialize_field("basis", &statement.basis)?;
        }
        state.end()
    }
}
