//! Statement-tool bridge. A reply can choose whole authorized quads,
//! not create new ones by rearranging their term handles.
use std::collections::HashMap;
use std::time::SystemTime;

use authoring_host::statements::exports::mere::authoring::statements as rdf;
use authoring_host::{Budget, Outcome, Owner, Rejection, Request};
pub use mere::model::Author;
pub use mere::session::ChangeSet;
use mere::session::SessionGraph;
use oxrdf::{GraphName, Quad, Term};
pub use pandect::authoring::{Base, Refusal, Statements};
use pandect::graph_session::LegacyTransactionBackend;
pub use pandect::{Applied, GraphSession};

use crate::{Call, Tool, charge};

const SCHEMA: &str = "mere.authoring.statements/1";
const OWNER: &str = "mere.statements";

pub struct Target {
    pub(crate) call: Call,
    pub(crate) grant: Statements,
}

pub type Proposal = Request<Target, Base, ChangeSet>;

pub struct StatementOwner<'a, B, G: SessionGraph> {
    pub session: &'a mut GraphSession<B, G>,
    pub admitted: &'a dyn Fn(&Call, &Statements) -> bool,
}

/// One slot per distinct RDF term. Never round-trip via the displayed
/// string: equal lexical forms can differ in language, type or blank scope.
struct Table {
    remaining: usize,
    slots: HashMap<Term, u32>,
    terms: Vec<rdf::Term>,
    handles: usize,
}

impl Table {
    fn insert(&mut self, term: Term) -> Result<u32, String> {
        if let Some(&slot) = self.slots.get(&term) {
            return Ok(slot);
        }
        if self.terms.len() >= self.handles {
            return Err("too many term handles".into());
        }
        let slot = u32::try_from(self.terms.len()).map_err(|_| "term table too large")?;
        let wire = match &term {
            Term::NamedNode(iri) => {
                charge(&mut self.remaining, iri.as_str().len())?;
                rdf::Term::Iri(iri.as_str().into())
            },
            Term::BlankNode(_) => {
                charge(&mut self.remaining, 0)?;
                rdf::Term::Blank
            },
            Term::Literal(l) => {
                charge(&mut self.remaining, l.value().len())?;
                rdf::Term::Literal(l.value().into())
            },
            Term::Triple(_) => {
                return Err("the statement interface cannot disclose a triple term".into());
            },
        };
        self.slots.insert(term, slot);
        self.terms.push(wire);
        Ok(slot)
    }

    fn quad(&mut self, q: &Quad) -> Result<rdf::Quad, String> {
        charge(&mut self.remaining, 20)?;
        Ok(rdf::Quad {
            subject: self.insert(q.subject.clone().into())?,
            predicate: self.insert(q.predicate.clone().into())?,
            object: self.insert(q.object.clone())?,
            graph: match &q.graph_name {
                GraphName::NamedNode(n) => Some(self.insert(n.clone().into())?),
                GraphName::BlankNode(n) => Some(self.insert(n.clone().into())?),
                GraphName::DefaultGraph => None,
            },
        })
    }
}

type Key = (u32, u32, u32, Option<u32>);
fn key(q: &rdf::Quad) -> Key {
    (q.subject, q.predicate, q.object, q.graph)
}

#[derive(Default)]
pub(crate) struct Choices {
    assertions: HashMap<Key, usize>,
    withdrawals: HashMap<Key, usize>,
    creates: HashMap<u32, usize>,
    drops: HashMap<u32, usize>,
    remaining: usize,
}

impl Choices {
    pub(crate) fn bounds(&self) -> authoring_host::joint::Bounds {
        use authoring_host::joint::{Bounds, wire};
        Bounds::Graph {
            assertions: self
                .assertions
                .keys()
                .map(|&(subject, predicate, object, graph)| wire::Quad {
                    subject,
                    predicate,
                    object,
                    graph,
                })
                .collect(),
            creates: self.creates.keys().copied().collect(),
            drops: self.drops.keys().copied().collect(),
        }
    }

    pub(crate) fn build(
        allowed: &ChangeSet,
        budget: Budget,
    ) -> Result<(Self, Vec<rdf::Term>, Vec<rdf::Quad>), String> {
        let mut table = Table {
            remaining: budget.transfer_bytes,
            slots: HashMap::new(),
            terms: Vec::new(),
            handles: budget.handles,
        };
        let mut choices = Self::default();
        // Rows are the selected existing statements. Terms also include
        // values the host has explicitly authorized for new assertions.
        let mut rows = Vec::new();
        for (i, q) in allowed.withdrawn.iter().enumerate() {
            let wire = table.quad(q)?;
            choices.withdrawals.insert(key(&wire), i);
            rows.push(wire);
        }
        for (i, q) in allowed.asserted.iter().enumerate() {
            choices.assertions.insert(key(&table.quad(q)?), i);
        }
        for (i, g) in allowed.graphs_created.iter().enumerate() {
            choices.creates.insert(table.insert(g.clone().into())?, i);
        }
        for (i, g) in allowed.graphs_dropped.iter().enumerate() {
            choices.drops.insert(table.insert(g.clone().into())?, i);
        }
        choices.remaining = table.remaining;
        Ok((choices, table.terms, rows))
    }

    pub(crate) fn resolve(
        mut self,
        allowed: &ChangeSet,
        ops: Vec<rdf::Operation>,
    ) -> Result<ChangeSet, String> {
        use rdf::Operation::{AssertQuad, CreateGraph, DropGraph, Withdraw};
        let mut result = ChangeSet::default();
        for op in ops {
            charge(&mut self.remaining, 24)?;
            match op {
                AssertQuad(q) => result.asserted.push(
                    allowed.asserted[self
                        .assertions
                        .remove(&key(&q))
                        .ok_or("ungranted assertion")?]
                    .clone(),
                ),
                Withdraw(q) => result.withdrawn.push(
                    allowed.withdrawn[self
                        .withdrawals
                        .remove(&key(&q))
                        .ok_or("ungranted withdrawal")?]
                    .clone(),
                ),
                CreateGraph(g) => result.graphs_created.push(
                    allowed.graphs_created[self
                        .creates
                        .remove(&g)
                        .ok_or("graph creation not granted")?]
                    .clone(),
                ),
                DropGraph(g) => result.graphs_dropped.push(
                    allowed.graphs_dropped
                        [self.drops.remove(&g).ok_or("graph deletion not granted")?]
                    .clone(),
                ),
            }
        }
        Ok(result)
    }
}

pub(crate) fn bind<T>(target: Target, operations: T) -> Request<Target, Base, T> {
    Request {
        request_id: target.call.request_id.clone(),
        author: target.call.digest.clone(),
        owner: OWNER.into(),
        expected: target.grant.base(),
        target,
        schema: SCHEMA.into(),
        operations,
    }
}

fn rejection(error: Refusal) -> Rejection<Refusal> {
    match error {
        Refusal::Stale => Rejection::Stale,
        other => Rejection::Refused(other),
    }
}

impl<B: LegacyTransactionBackend + Clone, G: SessionGraph> StatementOwner<'_, B, G> {
    /// # Errors
    /// Refuse a read-only owner, expired access, excess input or invalid component reply.
    pub fn propose(
        &self,
        tool: &Tool<'_>,
        author: Author,
        allowed: ChangeSet,
    ) -> Result<Option<Proposal>, String> {
        let call = tool.call()?;
        let grant =
            Statements::capture(self.session, author, allowed).map_err(|e| e.to_string())?;
        if !(self.admitted)(&call, &grant) {
            return Err("statements not admitted".into());
        }
        let (choices, terms, rows) = Choices::build(grant.allowed(), tool.budget)?;
        let request = bind(Target { call, grant }, (terms, rows));
        let reply = tool
            .host
            .propose_statements(tool.bytes, tool.budget, request)
            .map_err(|e| e.to_string())?;
        if reply.operations.is_empty() {
            return Ok(None);
        }
        if !(self.admitted)(&reply.target.call, &reply.target.grant) {
            return Err("statement access revoked".into());
        }
        let operations = choices.resolve(reply.target.grant.allowed(), reply.operations)?;
        Ok(Some(Request {
            request_id: reply.request_id,
            author: reply.author,
            owner: reply.owner,
            target: reply.target,
            expected: reply.expected,
            schema: reply.schema,
            operations,
        }))
    }

    fn validate(&self, request: &Proposal) -> Result<(), Rejection<Refusal>> {
        let Target { call, grant } = &request.target;
        if request.owner != OWNER
            || request.schema != SCHEMA
            || request.request_id != call.request_id
            || request.author != call.digest
            || request.expected != grant.base()
            || !(self.admitted)(call, grant)
        {
            return Err(Rejection::Refused(Refusal::Invalid(
                "invalid statement request or revoked access".into(),
            )));
        }
        Ok(())
    }

    /// Commit through the configured backend, rather than just the live journal.
    /// A memory backend acknowledges storage in that backend only.
    ///
    /// # Errors
    /// Refuse expired authorization, a stale owner or any failed transaction.
    pub async fn transact(&mut self, request: &Proposal) -> Result<Applied, Rejection<Refusal>> {
        self.validate(request)?;
        request
            .target
            .grant
            .transact(self.session, &request.operations, SystemTime::now())
            .await
            .map_err(rejection)
    }
}

impl<B: LegacyTransactionBackend + Clone, G: SessionGraph> Owner<Proposal>
    for StatementOwner<'_, B, G>
{
    type Receipt = Applied;
    type Failure = Refusal;

    fn check(&self, request: &Proposal) -> Result<(), Rejection<Refusal>> {
        self.validate(request)?;
        request
            .target
            .grant
            .check(self.session, &request.operations, SystemTime::now())
            .map_err(rejection)
    }

    fn submit(&mut self, request: &Proposal) -> Outcome<Applied, Refusal> {
        if let Err(error) = self.validate(request) {
            return error.into();
        }
        match request
            .target
            .grant
            .apply(self.session, &request.operations, SystemTime::now())
        {
            Ok(receipt) => Outcome::Applied(receipt),
            Err(error) => rejection(error).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxrdf::{Literal, NamedNode, NamedOrBlankNode};

    #[test]
    fn slots_do_not_confer_graph_or_recombination_authority() {
        let q = pandect::authoring::assertion("urn:note", "urn:cites", "urn:page")
            .unwrap()
            .asserted
            .remove(0);
        let allowed = ChangeSet {
            withdrawn: vec![q.clone()],
            ..Default::default()
        };
        let pick = |op| {
            let (slots, _, _) = Choices::build(&allowed, Budget::pure()).unwrap();
            slots.resolve(&allowed, vec![op])
        };
        let (_, _, mut rows) = Choices::build(&allowed, Budget::pure()).unwrap();
        let mut row = rows.remove(0);
        assert!(pick(rdf::Operation::CreateGraph(row.subject)).is_err());
        assert!(pick(rdf::Operation::DropGraph(row.object)).is_err());
        assert!(pick(rdf::Operation::AssertQuad(row)).is_err());
        std::mem::swap(&mut row.subject, &mut row.object);
        assert!(pick(rdf::Operation::Withdraw(row)).is_err());
        std::mem::swap(&mut row.subject, &mut row.object);
        assert_eq!(pick(rdf::Operation::Withdraw(row)).unwrap(), allowed);
    }

    #[test]
    fn equal_lexical_forms_keep_language_identity_and_directional_graph_grants() {
        let graph: NamedOrBlankNode = NamedNode::new("urn:notes").unwrap().into();
        let row = |lang| {
            Quad::new(
                NamedNode::new("urn:book").unwrap(),
                NamedNode::new("urn:title").unwrap(),
                Literal::new_language_tagged_literal("Paris", lang).unwrap(),
                graph.clone(),
            )
        };
        let allowed = ChangeSet {
            withdrawn: vec![row("en"), row("fr")],
            graphs_dropped: vec![graph.clone()],
            ..Default::default()
        };
        let (choices, _, rows) = Choices::build(&allowed, Budget::pure()).unwrap();
        assert_ne!(rows[0].object, rows[1].object);
        let ops = vec![
            rdf::Operation::Withdraw(rows[1]),
            rdf::Operation::DropGraph(rows[1].graph.unwrap()),
        ];
        let result = choices.resolve(&allowed, ops).unwrap();
        assert_eq!(result.withdrawn, vec![row("fr")]);
        assert_eq!(result.graphs_dropped, vec![graph]);
        // The owner separately checks that every graph member is accounted for.
    }
}
