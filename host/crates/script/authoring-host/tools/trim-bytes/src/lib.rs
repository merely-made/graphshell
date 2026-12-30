//! Remove trailing ASCII spaces and tabs from each granted byte window. Do not decode the bytes.
wit_bindgen::generate!({
    path: "../../../../../../crates/graphshell-endpoint/authoring-wit",
    world: "byte-tool",
});

use exports::mere::authoring::bytes::{Guest, Proposal, Splice};
use mere::authoring::protocol::{Refusal, Request};

struct TrimBytes;

impl Guest for TrimBytes {
    fn propose(context: Request, windows: Vec<Vec<u8>>) -> Result<Proposal, Refusal> {
        let mut operations = Vec::new();
        for (slot, bytes) in windows.iter().enumerate() {
            let end = bytes.len();
            let start = bytes
                .iter()
                .rposition(|b| !matches!(b, b' ' | b'\t'))
                .map_or(0, |n| n + 1);
            if start < end {
                operations.push(Splice {
                    target: mere::authoring::protocol::Span {
                        window: u32::try_from(slot).map_err(|_| Refusal::Limit)?,
                        start: start as u64,
                        end: end as u64,
                    },
                    replacement: Vec::new(),
                });
            }
        }
        Ok(Proposal {
            invocation: context.invocation,
            operations,
        })
    }
}

export!(TrimBytes);
