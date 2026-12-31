//! Propose withdrawing only the explicitly selected statements, including their graph slots.
wit_bindgen::generate!({
    path: "../../../../../../crates/graphshell-endpoint/authoring-wit",
    world: "statement-tool",
});

use exports::mere::authoring::statements::{Guest, Operation, Proposal, Quad, Term};
use mere::authoring::protocol::{Refusal, Request};

struct Withdraw;

impl Guest for Withdraw {
    fn propose(context: Request, _terms: Vec<Term>, quads: Vec<Quad>) -> Result<Proposal, Refusal> {
        let mut operations = Vec::new();
        operations.extend(quads.into_iter().map(Operation::Withdraw));
        Ok(Proposal {
            invocation: context.invocation,
            operations,
        })
    }
}

export!(Withdraw);
