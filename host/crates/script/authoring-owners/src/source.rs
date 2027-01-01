//! Byte-window bridge to the same local source owner used by Ortet.
use std::ops::Range;

pub use authoring_host::bytes::exports::mere::authoring::bytes::Splice;
use authoring_host::{Outcome, Owner, Rejection, Request};
use genet_source_owner::ByteSplice;
pub use genet_source_owner::{
    ByteGrant, GrantError, LocalSourceOwner, Patch, SourceFileKey, SourceRevision,
};

use crate::{Call, Tool, charge};

const SCHEMA: &str = "mere.authoring.bytes/1";
const OWNER: &str = "genet.source";

pub struct Target {
    pub(crate) call: Call,
    pub(crate) grant: ByteGrant,
}

pub type Proposal = Request<Target, SourceRevision, Vec<Splice>>;

pub struct ByteOwner<'a> {
    pub source: &'a mut LocalSourceOwner,
    pub admitted: &'a dyn Fn(&Call, &ByteGrant) -> bool,
}

fn rejection(error: GrantError) -> Rejection<String> {
    match error {
        GrantError::Stale => Rejection::Stale,
        error => Rejection::Refused(error.to_string()),
    }
}

fn splices(proposal: &Proposal) -> impl Iterator<Item = ByteSplice<'_>> {
    proposal.operations.iter().map(|op| ByteSplice {
        window: op.target.window,
        bytes: op.target.start..op.target.end,
        replacement: &op.replacement,
    })
}

pub(crate) struct Windows {
    pub target: Target,
    pub values: Vec<Vec<u8>>,
    pub remaining: usize,
}

pub(crate) fn bind<T>(target: Target, operations: T) -> Request<Target, SourceRevision, T> {
    Request {
        request_id: target.call.request_id.clone(),
        author: target.call.digest.clone(),
        owner: OWNER.into(),
        expected: target.grant.revision(),
        target,
        schema: SCHEMA.into(),
        operations,
    }
}

impl ByteOwner<'_> {
    pub(crate) fn offer(
        &self,
        tool: &Tool<'_>,
        file: SourceFileKey,
        ranges: Vec<Range<usize>>,
    ) -> Result<Windows, String> {
        let call = tool.call()?;
        let grant = self
            .source
            .grant_bytes(file, ranges)
            .map_err(|e| e.to_string())?;
        if !(self.admitted)(&call, &grant) {
            return Err("byte windows not admitted".into());
        }
        if grant.ranges().len() > tool.budget.handles {
            return Err("too many byte windows".into());
        }
        let mut remaining = tool.budget.transfer_bytes;
        let mut windows = Vec::new();
        for window in grant.windows() {
            charge(&mut remaining, window.len().saturating_add(8))?;
            windows.push(window.to_vec());
        }
        Ok(Windows {
            target: Target { call, grant },
            values: windows,
            remaining,
        })
    }

    /// # Errors
    /// Reject invalid windows, excess input, revoked access and bad component replies.
    pub fn propose(
        &self,
        tool: &Tool<'_>,
        file: SourceFileKey,
        ranges: Vec<Range<usize>>,
    ) -> Result<Option<Proposal>, String> {
        let Windows {
            target,
            values,
            mut remaining,
        } = self.offer(tool, file, ranges)?;
        let request = bind(target, values);
        let proposal = tool
            .host
            .propose_bytes(tool.bytes, tool.budget, request)
            .map_err(|e| e.to_string())?;
        for op in &proposal.operations {
            charge(&mut remaining, op.replacement.len().saturating_add(32))?;
        }
        if proposal.operations.is_empty() {
            return Ok(None);
        }
        self.check(&proposal)
            .map_err(|e| format!("invalid byte proposal: {e:?}"))?;
        Ok(Some(proposal))
    }

    fn validate(&self, request: &Proposal) -> Result<(), Rejection<String>> {
        let Target { call, grant } = &request.target;
        if request.owner != OWNER
            || request.schema != SCHEMA
            || request.request_id != call.request_id
            || request.author != call.digest
            || request.expected != grant.revision()
            || !(self.admitted)(call, grant)
        {
            return Err(Rejection::Refused(
                "invalid byte request or revoked access".into(),
            ));
        }
        Ok(())
    }

    /// Absolute byte coordinates and expected preimage for private review.
    ///
    /// # Errors
    /// Recheck the live working source and host admission before previewing.
    pub fn review(&self, request: &Proposal) -> Result<Patch, Rejection<String>> {
        self.validate(request)?;
        self.source
            .check_bytes(&request.target.grant, splices(request))
            .map_err(rejection)
    }
}

impl Owner<Proposal> for ByteOwner<'_> {
    type Receipt = SourceRevision;
    type Failure = String;

    fn check(&self, request: &Proposal) -> Result<(), Rejection<String>> {
        self.review(request).map(drop)
    }
    fn submit(&mut self, request: &Proposal) -> Outcome<SourceRevision, String> {
        if let Err(error) = self.validate(request) {
            return error.into();
        }
        match self
            .source
            .apply_bytes(&request.target.grant, splices(request))
        {
            Ok(revision) => Outcome::Applied(revision),
            Err(error) => rejection(error).into(),
        }
    }
}
