//! WIT lowering for the local handoff. Only relative guest values cross
//! this boundary. The offering editor retains private target and revision.
use crate::live::{Edits, Material, Quad, StatementEdit, Term, TextEdit, TreeEdit};
use authoring_host::joint::{Bounds, Offer, wire as w};
use uuid::Uuid;

fn quad((subject, predicate, object, graph): Quad) -> w::Quad {
    w::Quad {
        subject,
        predicate,
        object,
        graph,
    }
}
fn row(q: w::Quad) -> Quad {
    (q.subject, q.predicate, q.object, q.graph)
}
pub(super) fn offer(id: Uuid, label: String, value: Material) -> Offer<Uuid> {
    let mut bounds = Bounds::WindowsOrTree;
    let value = match value {
        Material::Text(v) => w::View::Text(v),
        Material::Bytes(v) => w::View::Bytes(v),
        Material::Tree(v) => w::View::Tree(
            v.into_iter()
                .map(|(parent, value)| w::Node { parent, value })
                .collect(),
        ),
        Material::Arrangement { ticks, spans } => {
            bounds = Bounds::Arrangement { ticks };
            w::View::Arrangement(
                spans
                    .into_iter()
                    .map(|(start_tick, end_tick)| w::Interval {
                        start_tick,
                        end_tick,
                    })
                    .collect(),
            )
        },
        Material::Statements { terms, quads } => {
            bounds = Bounds::Graph {
                assertions: vec![],
                creates: vec![],
                drops: vec![],
            };
            w::View::Graph(w::Statements {
                terms: terms
                    .into_iter()
                    .map(|t| match t {
                        Term::Iri(iri) => w::Term::Iri(iri),
                        Term::Literal(v) => w::Term::Literal(v),
                        Term::Blank => w::Term::Blank,
                    })
                    .collect(),
                quads: quads.into_iter().map(quad).collect(),
            })
        },
    };
    Offer::new(
        label,
        id,
        w::Grant {
            value,
            writable: true,
            inputs: vec![],
            outputs: vec![],
        },
        bounds,
    )
}

fn transfer(t: w::Transfer, copy: bool) -> TextEdit {
    let w::Span { window, start, end } = t.source;
    let w::Point {
        window: to_window,
        offset,
    } = t.destination;
    if copy {
        TextEdit::Copy {
            window,
            start,
            end,
            to_window,
            offset,
        }
    } else {
        TextEdit::Move {
            window,
            start,
            end,
            to_window,
            offset,
        }
    }
}

pub(super) fn lower(changes: w::Edits) -> Result<Edits, String> {
    Ok(match changes {
        w::Edits::Text(ops) => Edits::Text(
            ops.into_iter()
                .map(|e| match e {
                    w::TextOperation::Replace(r) => TextEdit::Replace {
                        window: r.target.window,
                        start: r.target.start,
                        end: r.target.end,
                        value: r.value,
                    },
                    w::TextOperation::Copy(t) => transfer(t, true),
                    w::TextOperation::Relocate(t) => transfer(t, false),
                })
                .collect(),
        ),
        w::Edits::Bytes(ops) => Edits::Bytes(
            ops.into_iter()
                .map(|e| (e.target.window, e.target.start, e.target.end, e.replacement))
                .collect(),
        ),
        w::Edits::Tree(ops) => Edits::Tree(
            ops.into_iter()
                .map(|e| {
                    (
                        e.target,
                        match e.edit {
                            w::Change::SetText(v) => TreeEdit::SetText(v),
                            w::Change::Remove => TreeEdit::Remove,
                            w::Change::InsertBefore(v) => TreeEdit::InsertBefore(v),
                            w::Change::AppendChild(v) => TreeEdit::AppendChild(v),
                        },
                    )
                })
                .collect(),
        ),
        w::Edits::Arrangement(ops) => Edits::Arrangement(
            ops.into_iter()
                .map(|e| (e.target, e.timing.start_tick, e.timing.end_tick))
                .collect(),
        ),
        w::Edits::Graph(ops) => Edits::Statements(
            ops.into_iter()
                .map(|e| match e {
                    w::StatementOperation::Withdraw(q) => Ok(StatementEdit::Withdraw(row(q))),
                    _ => Err("The remote owner granted only the selected statements".to_string()),
                })
                .collect::<Result<_, _>>()?,
        ),
    })
}

pub(super) fn show(v: &Material) -> String {
    match v {
        Material::Text(windows) => windows
            .iter()
            .enumerate()
            .map(|(i, s)| format!("Selection {}: {s:?}", i + 1))
            .collect::<Vec<_>>()
            .join("\n"),
        Material::Arrangement { ticks, spans } => {
            format!("{ticks} ticks · selected spans {spans:?}")
        },
        Material::Tree(nodes) => format!("Selected subtree: {nodes:?}"),
        Material::Statements { terms, quads } => format!("Terms: {terms:?}\nStatements: {quads:?}"),
        Material::Bytes(windows) => windows
            .iter()
            .enumerate()
            .map(|(i, b)| format!("Selection {}: {b:02x?}", i + 1))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
pub(super) fn describe(v: &Edits) -> String {
    match v {
        Edits::Text(ops) => ops
            .iter()
            .map(|op| match op {
                TextEdit::Replace {
                    window,
                    start,
                    end,
                    value,
                } => format!(
                    "Selection {} · replace bytes {start}..{end} with {value:?}",
                    window + 1
                ),
                TextEdit::Copy {
                    window,
                    start,
                    end,
                    to_window,
                    offset,
                } => format!(
                    "Copy selection {} bytes {start}..{end} to selection {} byte {offset}",
                    window + 1,
                    to_window + 1
                ),
                TextEdit::Move {
                    window,
                    start,
                    end,
                    to_window,
                    offset,
                } => format!(
                    "Move selection {} bytes {start}..{end} to selection {} byte {offset}",
                    window + 1,
                    to_window + 1
                ),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Edits::Bytes(ops) => ops
            .iter()
            .map(|(window, start, end, replacement)| {
                format!(
                    "Selection {} · replace bytes {start}..{end} with {replacement:02x?}",
                    window + 1
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Edits::Tree(ops) => ops
            .iter()
            .map(|(node, action)| format!("Node {node}: {action:?}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Edits::Arrangement(ops) => ops
            .iter()
            .map(|(n, start, end)| format!("Span {} · change to ticks {start}..{end}", n + 1))
            .collect::<Vec<_>>()
            .join("\n"),
        Edits::Statements(ops) => ops
            .iter()
            .map(|x| format!("{x:?}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
