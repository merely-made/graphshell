//! Nudge selected spans one tick earlier without shortening spans at the beginning.
wit_bindgen::generate!({
    path: "../../../../../../crates/graphshell-endpoint/authoring-wit",
    world: "arrangement-tool",
});

use exports::mere::authoring::arrangement::{Guest, Interval, Operation, Proposal};
use mere::authoring::protocol::{Refusal, Request};

struct Shift;

impl Guest for Shift {
    fn propose(context: Request, spans: Vec<Interval>) -> Result<Proposal, Refusal> {
        let mut operations = Vec::new();
        for (index, span) in spans.into_iter().enumerate() {
            if span.start_tick >= span.end_tick {
                return Err(Refusal::Invalid);
            }
            if span.start_tick > 0 {
                operations.push(Operation {
                    target: u32::try_from(index).map_err(|_| Refusal::Limit)?,
                    timing: Interval {
                        start_tick: span.start_tick - 1,
                        end_tick: span.end_tick - 1,
                    },
                });
            }
        }
        Ok(Proposal {
            invocation: context.invocation,
            operations,
        })
    }
}

export!(Shift);
