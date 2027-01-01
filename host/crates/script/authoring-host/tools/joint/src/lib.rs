//! Review related source cleanup, statement withdrawal and timing edits.
//! A tree cleanup following a text cleanup depends on that source edit.
//! A consuming owner declares its required result kinds; the component
//! names matching earlier ports without ever receiving the actual values.
wit_bindgen::generate!({
    path: "../../../../../../crates/graphshell-endpoint/joint-authoring-wit",
    world: "joint-tool",
});

use exports::mere::authoring::joint::*;

struct Joint;

fn trailing(window: usize, bytes: &[u8]) -> Option<Span> {
    let start = bytes
        .iter()
        .rposition(|b| !matches!(b, b' ' | b'\t'))
        .map_or(0, |i| i + 1);
    (start < bytes.len()).then_some(Span {
        window: window as u32,
        start: start as u64,
        end: bytes.len() as u64,
    })
}

fn edits(view: &View) -> Result<Option<Edits>, Refusal> {
    Ok(match view {
        View::Text(windows) => {
            let changes: Vec<_> = windows
                .iter()
                .enumerate()
                .filter_map(|(slot, text)| trailing(slot, text.as_bytes()))
                .map(|target| {
                    TextOperation::Replace(Replacement {
                        target,
                        value: String::new(),
                    })
                })
                .collect();
            (!changes.is_empty()).then_some(Edits::Text(changes))
        },
        View::Bytes(windows) => {
            let changes: Vec<_> = windows
                .iter()
                .enumerate()
                .filter_map(|(slot, bytes)| trailing(slot, bytes))
                .map(|target| Splice {
                    target,
                    replacement: Vec::new(),
                })
                .collect();
            (!changes.is_empty()).then_some(Edits::Bytes(changes))
        },
        View::Tree(nodes) => {
            let mut leaves = vec![true; nodes.len()];
            for parent in nodes.iter().filter_map(|node| node.parent) {
                *leaves
                    .get_mut(parent as usize)
                    .ok_or(Refusal::OutsideGrant)? = false;
            }
            let changes: Vec<_> = nodes
                .iter()
                .zip(leaves)
                .enumerate()
                .filter_map(|(i, (node, leaf))| {
                    let text = node.value.trim();
                    (leaf && !text.is_empty() && text != node.value).then(|| TreeOperation {
                        target: i as u32,
                        edit: Change::SetText(text.to_owned()),
                    })
                })
                .collect();
            (!changes.is_empty()).then_some(Edits::Tree(changes))
        },
        View::Graph(graph) => {
            let changes: Vec<_> = graph
                .quads
                .iter()
                .cloned()
                .map(StatementOperation::Withdraw)
                .collect();
            (!changes.is_empty()).then_some(Edits::Graph(changes))
        },
        View::Arrangement(spans) => {
            let mut changes = Vec::new();
            for (i, span) in spans.iter().enumerate() {
                if span.start_tick >= span.end_tick {
                    return Err(Refusal::Invalid);
                }
                if span.start_tick > 0 {
                    changes.push(TimingEdit {
                        target: i as u32,
                        timing: Interval {
                            start_tick: span.start_tick - 1,
                            end_tick: span.end_tick - 1,
                        },
                    });
                }
            }
            (!changes.is_empty()).then_some(Edits::Arrangement(changes))
        },
    })
}

impl Guest for Joint {
    fn propose(context: Request, grants: Vec<Grant>) -> Result<Proposal, Refusal> {
        let mut groups: Vec<Group> = Vec::new();
        let mut text = None;
        for (slot, grant) in grants.iter().enumerate() {
            if !grant.writable {
                continue;
            }
            let Some(operations) = edits(&grant.value)? else {
                continue;
            };
            let mut requires = Vec::new();
            if matches!(operations, Edits::Tree(_)) {
                requires.extend(text);
            }
            let mut bindings = Vec::new();
            for (input, kind) in grant.inputs.iter().enumerate() {
                let mut matches = groups.iter().flat_map(|g| {
                    grants[g.slot as usize]
                        .outputs
                        .iter()
                        .enumerate()
                        .filter_map(move |(index, offered)| {
                            (offered == kind).then_some((g.slot, index as u32))
                        })
                });
                let (producer, output) = matches.next().ok_or(Refusal::Unsupported)?;
                if matches.next().is_some() {
                    return Err(Refusal::Invalid);
                }
                if !requires.contains(&producer) {
                    requires.push(producer);
                }
                bindings.push(Binding {
                    input: input as u32,
                    producer,
                    output,
                });
            }
            if matches!(operations, Edits::Text(_)) {
                text = Some(slot as u32);
            }
            groups.push(Group {
                slot: slot as u32,
                requires,
                bindings,
                operations,
            });
        }
        Ok(Proposal {
            invocation: context.invocation,
            groups,
        })
    }
}

export!(Joint);
