//! Propose LF in place of each complete CRLF inside granted text.
//! A CR at the edge of a selection is not a complete line ending.
wit_bindgen::generate!({
    path: "../../../../../crates/graphshell-endpoint/authoring-wit",
    world: "text-tool",
});

use exports::mere::authoring::text::{Guest, Operation, Proposal, Replacement};
use mere::authoring::protocol::{Refusal, Request, Span};

struct LineEndings;

impl Guest for LineEndings {
    fn propose(context: Request, windows: Vec<String>) -> Result<Proposal, Refusal> {
        let mut operations = Vec::new();
        for (index, text) in windows.iter().enumerate() {
            let window = u32::try_from(index).map_err(|_| Refusal::Limit)?;
            for (offset, _) in text.match_indices("\r\n") {
                let start = offset as u64;
                operations.push(Operation::Replace(Replacement {
                    target: Span {
                        window,
                        start,
                        end: start + 1,
                    },
                    value: String::new(),
                }));
            }
        }
        Ok(Proposal {
            invocation: context.invocation,
            operations,
        })
    }
}

export!(LineEndings);
