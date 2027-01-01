//! Bind one admitted component per proposal. Only granted values cross.
//! Never put the host's application or commit methods in the guest linker.
pub use guest_sandbox::Budget;
use guest_sandbox::{Floor, GuestStore};
pub use mere_source_edit::authoring::{Outcome, Owner, Rejection, Request, TextRequest, dispatch};
pub use mere_source_edit::grant;
use mere_source_edit::{
    Proposal,
    grant::{Grant, Operation, Span},
};
use wasmtime::{Engine, component::Linker};
pub mod command;
mod domains;
pub mod joint;
#[cfg(test)]
mod tests;

macro_rules! role {
    ($name:ident, $world:literal) => {
        pub mod $name {
            wasmtime::component::bindgen!({
                path: "../../../../crates/graphshell-endpoint/authoring-wit",
                world: $world,
                exports: { default: async },
            });
        }
    }
}
role!(text, "text-tool");
role!(bytes, "byte-tool");
role!(tree, "tree-tool");
role!(statements, "statement-tool");
role!(arrangement, "arrangement-tool");

pub struct Host {
    engine: Engine,
    _watchdog: guest_sandbox::Watchdog,
}

impl Host {
    /// # Errors
    /// Returns the sandbox engine setup error.
    pub fn new() -> wasmtime::Result<Self> {
        let engine = guest_sandbox::guarded_engine()?;
        let watchdog = guest_sandbox::watchdog(&engine);
        Ok(Self {
            engine,
            _watchdog: watchdog,
        })
    }

    /// A fresh store prevents a later grant from observing a prior window.
    fn prepare(
        &self,
        bytes: &[u8],
        budget: Budget,
    ) -> wasmtime::Result<(
        GuestStore<()>,
        wasmtime::component::Component,
        Linker<guest_sandbox::Guest<()>>,
    )> {
        let component = guest_sandbox::compile(&self.engine, bytes)?;
        let mut linker = Linker::new(&self.engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Pure)?;
        let store = GuestStore::new(&self.engine, Floor::Pure, budget, vec![], ())?;
        Ok((store, component, linker))
    }

    /// Keep the authenticated tool identity and routing information outside
    /// the component, including when it produces no edits.
    ///
    /// # Errors
    /// Reject missing routing identity or a failed text proposal.
    pub fn text_request(
        &self,
        bytes: &[u8],
        budget: Budget,
        grant: Grant,
        request_id: &str,
        author: &str,
        owner: &str,
    ) -> wasmtime::Result<Option<TextRequest>> {
        if [request_id, author, owner]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            wasmtime::bail!("missing authoring request identity");
        }
        Ok(self
            .propose_text(bytes, budget, grant)?
            .map(|proposal| TextRequest::text(request_id, author, owner, proposal)))
    }

    /// # Errors
    /// Reject a trap, refusal, expired invocation or out-of-grant edit.
    pub fn propose_text(
        &self,
        bytes: &[u8],
        budget: Budget,
        grant: Grant,
    ) -> wasmtime::Result<Option<Proposal>> {
        use text::exports::mere::authoring::text::Operation as Op;
        use text::mere::authoring::protocol::Request;
        let (mut store, component, linker) = self.prepare(bytes, budget)?;
        let bindings = store.run(|s| text::TextTool::instantiate_async(s, &component, &linker))?;
        let request = Request {
            invocation: grant.invocation(),
        };
        let windows: Vec<_> = grant.windows().map(str::to_owned).collect();
        let tool = bindings.mere_authoring_text();
        let reply = store
            .run(|s| tool.call_propose(s, request, &windows))?
            .map_err(|reason| wasmtime::format_err!("tool refused: {reason:?}"))?;
        if reply.invocation != grant.invocation() {
            wasmtime::bail!("expired authoring invocation");
        }
        if reply.operations.is_empty() {
            return Ok(None);
        }
        let ops = reply
            .operations
            .into_iter()
            .map(|op| match op {
                Op::Replace(r) => Operation::Replace(span(r.target), r.value),
                Op::Relocate(t) => {
                    Operation::Move(span(t.source), t.destination.window, t.destination.offset)
                },
                Op::Copy(t) => {
                    Operation::Copy(span(t.source), t.destination.window, t.destination.offset)
                },
            })
            .collect();
        grant
            .propose(reply.invocation, ops)
            .map(Some)
            .map_err(|why| wasmtime::format_err!("invalid proposal: {why:?}"))
    }
}

fn span(value: text::mere::authoring::protocol::Span) -> Span {
    Span {
        window: value.window,
        start: value.start,
        end: value.end,
    }
}
