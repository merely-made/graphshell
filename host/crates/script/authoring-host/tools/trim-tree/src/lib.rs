//! Trim surrounding whitespace in nonblank leaves. The owner validates node kinds.
wit_bindgen::generate!({
    path: "../../../../../../crates/graphshell-endpoint/authoring-wit",
    world: "tree-tool",
});

use exports::mere::authoring::tree::{Change, Guest, Node, Operation, Proposal};
use mere::authoring::protocol::{Refusal, Request};

struct TrimTree;

impl Guest for TrimTree {
    fn propose(context: Request, nodes: Vec<Node>) -> Result<Proposal, Refusal> {
        let mut operations = Vec::new();
        let mut leaves = vec![true; nodes.len()];
        for parent in nodes.iter().filter_map(|node| node.parent) {
            *leaves
                .get_mut(parent as usize)
                .ok_or(Refusal::OutsideGrant)? = false;
        }
        for (index, (node, leaf)) in nodes.iter().zip(leaves).enumerate() {
            let text = node.value.trim();
            if leaf && !text.is_empty() && text != node.value {
                operations.push(Operation {
                    target: u32::try_from(index).map_err(|_| Refusal::Limit)?,
                    edit: Change::SetText(text.to_owned()),
                });
            }
        }
        Ok(Proposal {
            invocation: context.invocation,
            operations,
        })
    }
}

export!(TrimTree);
