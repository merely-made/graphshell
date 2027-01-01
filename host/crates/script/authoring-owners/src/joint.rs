//! Two real owner routes for the joint world. A confirmed Genet working
//! revision can be a prerequisite for the reviewed graph change. It is
//! neither a durable passage identifier nor a value to put into RDF.
use std::ops::Range;
use std::sync::Arc;

use authoring_host::bytes::mere::authoring::protocol::Span;
use authoring_host::joint::{Bounds, Offer, Output, Owners, Review, Submission, wire};
use authoring_host::statements::exports::mere::authoring::statements as rdf;
use mere::session::SessionGraph;
use pandect::graph_session::LegacyTransactionBackend;

use crate::source::{self, ByteGrant, ByteOwner, Patch, SourceFileKey, SourceRevision};
use crate::statements::{self, Applied, Author, ChangeSet, Choices, StatementOwner, Statements};
use crate::{Call, Outcome, Owner, Rejection, Tool};

#[cfg(test)]
mod tests;

pub const REVISION: &str = "genet:source/working-revision@1";

pub struct SourceInput {
    pub name: String,
    pub file: SourceFileKey,
    pub windows: Vec<Range<usize>>,
}

pub struct GraphInput {
    pub name: String,
    pub author: Author,
    pub permitted: ChangeSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dependency {
    Independent,
    GraphRequiresRevision,
}

pub struct SourceGraph<'a, B, G: SessionGraph> {
    pub bytes: ByteOwner<'a>,
    pub graph: StatementOwner<'a, B, G>,
}

/// A host can show the original selected material (including exact RDF
/// literals and graphs) at the disclosure prompt. Only the wire view leaves.
pub struct Target(Input);
enum Input {
    Source(source::Target),
    Graph(Box<statements::Target>, Box<Choices>, Dependency),
}

impl Target {
    pub fn source(&self) -> Option<&ByteGrant> {
        match &self.0 {
            Input::Source(t) => Some(&t.grant),
            _ => None,
        }
    }
    pub fn graph(&self) -> Option<&Statements> {
        match &self.0 {
            Input::Graph(t, ..) => Some(&t.grant),
            _ => None,
        }
    }
}

/// Keep private requests inside the one-use review. Expose the exact patch
/// or whole batch, not a mutable proposal or individual write capability.
pub struct Proposal(Action);
enum Action {
    Source(Arc<source::Proposal>, Patch),
    Graph(Box<statements::Proposal>, Dependency),
}

impl Proposal {
    pub fn patch(&self) -> Option<&Patch> {
        match &self.0 {
            Action::Source(_, patch) => Some(patch),
            _ => None,
        }
    }
    pub fn changes(&self) -> Option<&ChangeSet> {
        match &self.0 {
            Action::Graph(r, _) => Some(&r.operations),
            _ => None,
        }
    }
}

pub enum Receipt {
    Working(SourceRevision),
    Journal(Applied),
}

pub struct SourceResult {
    origin: Arc<source::Proposal>,
    installed: ByteGrant,
}

impl<B: LegacyTransactionBackend + Clone, G: SessionGraph> SourceGraph<'_, B, G> {
    /// # Errors
    /// Reject expired grants, denied joint access, guest failure or an
    /// invalid group. A successful review has not applied either operation.
    pub fn propose(
        &self,
        tool: &Tool<'_>,
        source: SourceInput,
        graph: GraphInput,
        dependency: Dependency,
        ask: impl FnOnce(&Call, &[Offer<Target>]) -> bool,
    ) -> Result<Review<Proposal>, String> {
        let source::Windows { target, values, .. } =
            self.bytes.offer(tool, source.file, source.windows)?;
        let call = target.call.clone();
        let grant = Statements::capture(self.graph.session, graph.author, graph.permitted)
            .map_err(|e| e.to_string())?;
        if !(self.graph.admitted)(&call, &grant) {
            return Err("statements not admitted".into());
        }
        let (choices, terms, rows) = Choices::build(grant.allowed(), tool.budget)?;
        let bounds = choices.bounds();
        let revision = match dependency {
            Dependency::GraphRequiresRevision => vec![REVISION.into()],
            Dependency::Independent => Vec::new(),
        };
        let selected = wire::Statements {
            terms: terms
                .into_iter()
                .map(|t| match t {
                    rdf::Term::Iri(s) => wire::Term::Iri(s),
                    rdf::Term::Literal(s) => wire::Term::Literal(s),
                    rdf::Term::Blank => wire::Term::Blank,
                })
                .collect(),
            quads: rows
                .into_iter()
                .map(|q| wire::Quad {
                    subject: q.subject,
                    predicate: q.predicate,
                    object: q.object,
                    graph: q.graph,
                })
                .collect(),
        };
        let offers = vec![
            Offer::new(
                source.name,
                Target(Input::Source(target)),
                wire::Grant {
                    value: wire::View::Bytes(values),
                    writable: true,
                    inputs: vec![],
                    outputs: revision.clone(),
                },
                Bounds::WindowsOrTree,
            ),
            Offer::new(
                graph.name,
                Target(Input::Graph(
                    Box::new(statements::Target { call, grant }),
                    Box::new(choices),
                    dependency,
                )),
                wire::Grant {
                    value: wire::View::Graph(selected),
                    writable: true,
                    inputs: revision,
                    outputs: vec![],
                },
                bounds,
            ),
        ];
        tool.joint(self, offers, ask)
    }
}

fn statement(op: wire::StatementOperation) -> rdf::Operation {
    let quad = |q: wire::Quad| rdf::Quad {
        subject: q.subject,
        predicate: q.predicate,
        object: q.object,
        graph: q.graph,
    };
    match op {
        wire::StatementOperation::AssertQuad(q) => rdf::Operation::AssertQuad(quad(q)),
        wire::StatementOperation::Withdraw(q) => rdf::Operation::Withdraw(quad(q)),
        wire::StatementOperation::CreateGraph(i) => rdf::Operation::CreateGraph(i),
        wire::StatementOperation::DropGraph(i) => rdf::Operation::DropGraph(i),
    }
}

fn routed<R, E: std::fmt::Display>(
    outcome: Outcome<R, E>,
    f: impl FnOnce(R) -> Receipt,
) -> Outcome<Receipt, String> {
    match outcome {
        Outcome::Applied(r) => Outcome::Applied(f(r)),
        Outcome::Durable(r) => Outcome::Durable(f(r)),
        Outcome::Unattempted => Outcome::Unattempted,
        Outcome::Accepted => Outcome::Accepted,
        Outcome::Submitted => Outcome::Submitted,
        Outcome::Stale => Outcome::Stale,
        Outcome::Refused(e) => Outcome::Refused(e.to_string()),
    }
}

impl<B: LegacyTransactionBackend + Clone, G: SessionGraph> Owners for SourceGraph<'_, B, G> {
    type Target = Target;
    type Proposal = Proposal;
    type Receipt = Receipt;
    type Value = SourceResult;

    fn admit(&self, call: &Call, offers: &[Offer<Target>]) -> Result<(), String> {
        for offer in offers {
            match &offer.target().0 {
                Input::Source(t) => {
                    if &t.call != call || !(self.bytes.admitted)(call, &t.grant) {
                        return Err("source access revoked".into());
                    }
                    self.bytes
                        .source
                        .check_bytes(&t.grant, std::iter::empty())
                        .map_err(|e| e.to_string())?;
                },
                Input::Graph(t, ..) => {
                    if &t.call != call || !(self.graph.admitted)(call, &t.grant) {
                        return Err("graph access revoked".into());
                    }
                    let session = &self.graph.session;
                    session.ensure_writable().map_err(|e| e.to_string())?;
                    let base = t.grant.base();
                    if session.id() != base.session
                        || session.revision() != base.revision
                        || session.graph().resources().version() != base.resources
                    {
                        return Err("graph target changed".into());
                    }
                },
            }
        }
        Ok(())
    }

    fn lower(&self, _: &Call, target: Target, ops: wire::Edits) -> Result<Proposal, String> {
        match (target.0, ops) {
            (Input::Source(target), wire::Edits::Bytes(ops)) => {
                let splices = ops
                    .into_iter()
                    .map(|op| source::Splice {
                        target: Span {
                            window: op.target.window,
                            start: op.target.start,
                            end: op.target.end,
                        },
                        replacement: op.replacement,
                    })
                    .collect();
                let request = source::bind(target, splices);
                let patch = self
                    .bytes
                    .review(&request)
                    .map_err(|e| format!("invalid byte proposal: {e:?}"))?;
                Ok(Proposal(Action::Source(Arc::new(request), patch)))
            },
            (Input::Graph(target, choices, dependency), wire::Edits::Graph(ops)) => {
                let batch = choices.resolve(
                    target.grant.allowed(),
                    ops.into_iter().map(statement).collect(),
                )?;
                let request = statements::bind(*target, batch);
                Ok(Proposal(Action::Graph(Box::new(request), dependency)))
            },
            _ => Err("wrong joint owner".into()),
        }
    }

    fn check(&self, proposal: &Proposal) -> Result<(), Rejection<String>> {
        match &proposal.0 {
            Action::Source(request, ..) => self.bytes.check(request),
            Action::Graph(request, _) => self.graph.check(request).map_err(|e| match e {
                Rejection::Stale => Rejection::Stale,
                Rejection::Refused(r) => Rejection::Refused(r.to_string()),
            }),
        }
    }

    fn resolve(
        &self,
        proposal: &Proposal,
        receipt: &Receipt,
        output: u32,
    ) -> Option<Output<SourceResult>> {
        let (Action::Source(request, patch), Receipt::Working(revision), 0) =
            (&proposal.0, receipt, output)
        else {
            return None;
        };
        // Capture an empty marker on the *installed* revision. Its owner
        // also checks the exact source allocation, even after a reopen.
        let installed = self
            .bytes
            .source
            .grant_bytes(patch.file, std::iter::once(0..0).collect())
            .ok()?;
        if installed.revision() != *revision
            || !(self.bytes.admitted)(&request.target.call, &request.target.grant)
        {
            return None;
        }
        Some(Output {
            kind: REVISION.into(),
            value: SourceResult {
                origin: Arc::clone(request),
                installed,
            },
        })
    }

    fn submit(
        &mut self,
        proposal: Submission<'_, Proposal>,
        inputs: &[SourceResult],
    ) -> Outcome<Receipt, String> {
        match (&proposal.proposal().0, inputs) {
            (Action::Source(request, ..), []) => {
                routed(self.bytes.submit(request), Receipt::Working)
            },
            (Action::Graph(request, Dependency::Independent), []) => {
                routed(self.graph.submit(request), Receipt::Journal)
            },
            (Action::Graph(request, Dependency::GraphRequiresRevision), [result])
                if result.origin.target.call == request.target.call =>
            {
                let src = &result.origin.target;
                if !(self.bytes.admitted)(&src.call, &src.grant) {
                    return Outcome::Refused("source result access revoked".into());
                }
                if self
                    .bytes
                    .source
                    .check_bytes(&result.installed, std::iter::empty())
                    .is_err()
                {
                    return Outcome::Stale;
                }
                routed(self.graph.submit(request), Receipt::Journal)
            },
            _ => Outcome::Refused("missing or incompatible working source result".into()),
        }
    }
}
