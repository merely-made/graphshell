//! Checks shared by all joint hosts, before owner-specific lowering.
use std::collections::HashSet;

use super::{Bounds, Budget, wire::*};

pub(super) struct Meter {
    remaining: usize,
    handles: usize,
}

impl Meter {
    pub(super) fn new(budget: Budget) -> Self {
        Self {
            remaining: budget.transfer_bytes,
            handles: budget.handles,
        }
    }

    // Charge each list, record and variable payload against the same run.
    // Fixed costs conservatively include variant tags, lengths and padding.
    fn items(&mut self, n: usize, width: usize) -> Result<(), String> {
        self.handles = self
            .handles
            .checked_sub(n)
            .ok_or("joint handle or operation limit")?;
        self.bytes(n.checked_mul(width).ok_or("oversized joint value")?)
    }
    fn bytes(&mut self, len: usize) -> Result<(), String> {
        self.remaining = self
            .remaining
            .checked_sub(len)
            .ok_or("joint transfer limit")?;
        Ok(())
    }

    pub(super) fn view(&mut self, g: &Grant, bounds: &Bounds) -> Result<(), String> {
        self.items(1, 48)?;
        if !g.writable && !(g.inputs.is_empty() && g.outputs.is_empty()) {
            return Err("read-only slot cannot declare edit ports".into());
        }
        for kind in g.inputs.iter().chain(&g.outputs) {
            if kind.trim().is_empty() {
                return Err("missing owner-declared port type".into());
            }
            self.items(1, 8)?;
            self.bytes(kind.len())?;
        }
        match (&g.value, bounds) {
            (View::Text(w), Bounds::WindowsOrTree) if !w.is_empty() => {
                self.items(w.len(), 8)?;
                for s in w {
                    self.bytes(s.len())?;
                }
            },
            (View::Bytes(w), Bounds::WindowsOrTree) if !w.is_empty() => {
                self.items(w.len(), 8)?;
                for b in w {
                    self.bytes(b.len())?;
                }
            },
            (View::Tree(nodes), Bounds::WindowsOrTree) if !nodes.is_empty() => {
                self.items(nodes.len(), 16)?;
                for (i, n) in nodes.iter().enumerate() {
                    if (i == 0) != n.parent.is_none() || n.parent.is_some_and(|p| p as usize >= i) {
                        return Err("expected one parent-first subtree".into());
                    }
                    self.bytes(n.value.len())?;
                }
            },
            (
                View::Graph(graph),
                Bounds::Graph {
                    assertions,
                    creates,
                    drops,
                },
            ) => {
                self.items(graph.terms.len(), 12)?;
                self.items(graph.quads.len(), 20)?;
                for t in &graph.terms {
                    match t {
                        Term::Iri(s) | Term::Literal(s) => self.bytes(s.len())?,
                        Term::Blank => {},
                    }
                }
                for q in graph.quads.iter().chain(assertions) {
                    node(&graph.terms, q.subject)?;
                    if !matches!(graph.terms.get(q.predicate as usize), Some(Term::Iri(_)))
                        || q.object as usize >= graph.terms.len()
                    {
                        return Err("invalid graph predicate or object".into());
                    }
                    if let Some(i) = q.graph {
                        node(&graph.terms, i)?;
                    }
                }
                for &g in creates.iter().chain(drops) {
                    node(&graph.terms, g)?;
                }
            },
            (View::Arrangement(spans), Bounds::Arrangement { ticks }) if !spans.is_empty() => {
                self.items(spans.len(), 16)?;
                for span in spans {
                    interval(span, *ticks)?;
                }
            },
            _ => return Err("missing joint view or wrong owner limits".into()),
        }
        Ok(())
    }

    pub(super) fn group(
        &mut self,
        g: &Grant,
        bounds: &Bounds,
        group: &Group,
    ) -> Result<(), String> {
        if !g.writable {
            return Err("read-only joint target".into());
        }
        self.items(1, 40)?;
        self.items(group.requires.len(), 4)?;
        self.items(group.bindings.len(), 12)?;
        match (&g.value, &group.operations, bounds) {
            (View::Text(w), Edits::Text(ops), _) if !ops.is_empty() => self.text(w, ops)?,
            (View::Bytes(w), Edits::Bytes(ops), _) if !ops.is_empty() => {
                self.items(ops.len(), 32)?;
                let mut ranges = Vec::new();
                for op in ops {
                    let bytes = w
                        .get(op.target.window as usize)
                        .ok_or("unknown byte window")?;
                    if op.target.start > op.target.end || op.target.end > bytes.len() as u64 {
                        return Err("splice outside byte grant".into());
                    }
                    self.bytes(op.replacement.len())?;
                    ranges.push(op.target);
                }
                disjoint(ranges)?;
            },
            (View::Tree(nodes), Edits::Tree(ops), _) if !ops.is_empty() => self.tree(nodes, ops)?,
            (
                View::Graph(graph),
                Edits::Graph(ops),
                Bounds::Graph {
                    assertions,
                    creates,
                    drops,
                },
            ) if !ops.is_empty() => {
                self.items(ops.len(), 24)?;
                graph_changes(graph, assertions, creates, drops, ops)?;
            },
            (View::Arrangement(spans), Edits::Arrangement(ops), Bounds::Arrangement { ticks })
                if !ops.is_empty() =>
            {
                self.items(ops.len(), 24)?;
                let mut seen = HashSet::new();
                for op in ops {
                    if op.target as usize >= spans.len() || !seen.insert(op.target) {
                        return Err("unknown or repeated arrangement target".into());
                    }
                    interval(&op.timing, *ticks)?;
                }
            },
            _ => return Err("empty batch or wrong joint operation tag".into()),
        }
        Ok(())
    }

    fn text(&mut self, windows: &[String], ops: &[TextOperation]) -> Result<(), String> {
        self.items(ops.len(), 48)?;
        let mut ranges = Vec::new();
        let slice = |s: Span| {
            let start = usize::try_from(s.start).ok()?;
            let end = usize::try_from(s.end).ok()?;
            windows.get(s.window as usize)?.get(start..end)
        };
        for op in ops {
            match op {
                TextOperation::Replace(r) => {
                    slice(r.target).ok_or("invalid UTF-8 span")?;
                    self.bytes(r.value.len())?;
                    ranges.push(r.target);
                },
                TextOperation::Relocate(t) | TextOperation::Copy(t) => {
                    let text = slice(t.source)
                        .filter(|s| !s.is_empty())
                        .ok_or("invalid transfer source")?;
                    let point = t.destination;
                    let dest = Span {
                        window: point.window,
                        start: point.offset,
                        end: point.offset,
                    };
                    slice(dest).ok_or("invalid transfer destination")?;
                    // A small reply can materialize many copies of a long string.
                    self.bytes(text.len())?;
                    if matches!(op, TextOperation::Relocate(_)) {
                        if t.source.window == dest.window
                            && (t.source.start..=t.source.end).contains(&dest.start)
                        {
                            return Err("move destination inside its source".into());
                        }
                        ranges.push(t.source);
                    }
                    ranges.push(dest);
                },
            }
        }
        disjoint(ranges)
    }

    fn tree(&mut self, nodes: &[Node], ops: &[TreeOperation]) -> Result<(), String> {
        self.items(ops.len(), 16)?;
        let mut touched = HashSet::new();
        let mut removed = HashSet::new();
        for op in ops {
            if op.target as usize >= nodes.len() || !touched.insert(op.target) {
                return Err("unknown or conflicting tree target".into());
            }
            match &op.edit {
                Change::InsertBefore(_) | Change::Remove if op.target == 0 => {
                    return Err("would escape subtree".into());
                },
                Change::Remove => {
                    removed.insert(op.target as usize);
                },
                Change::SetText(s) | Change::InsertBefore(s) | Change::AppendChild(s) => {
                    self.bytes(s.len())?
                },
            }
        }
        for (i, n) in nodes.iter().enumerate() {
            if n.parent.is_some_and(|p| removed.contains(&(p as usize))) {
                if touched.contains(&(i as u32)) {
                    return Err("edit inside removed subtree".into());
                }
                removed.insert(i);
            }
        }
        Ok(())
    }
}

fn interval(span: &Interval, ticks: u64) -> Result<(), String> {
    if span.start_tick >= span.end_tick || span.end_tick > ticks {
        return Err("outside granted ticks".into());
    }
    Ok(())
}

fn disjoint(mut writes: Vec<Span>) -> Result<(), String> {
    writes.sort_unstable_by_key(|s| (s.window, s.start));
    if writes.windows(2).any(|pair| {
        let (a, b) = (pair[0], pair[1]);
        a.window == b.window && (a.start == b.start || a.end > b.start)
    }) {
        return Err("overlapping or ambiguous edits".into());
    }
    Ok(())
}

fn node(terms: &[Term], i: u32) -> Result<(), String> {
    if !matches!(terms.get(i as usize), Some(Term::Iri(_) | Term::Blank)) {
        return Err("invalid RDF node slot".into());
    }
    Ok(())
}

fn graph_changes(
    graph: &Statements,
    assertions: &[Quad],
    creates: &[u32],
    drops: &[u32],
    ops: &[StatementOperation],
) -> Result<(), String> {
    let key = |q: &Quad| (q.subject, q.predicate, q.object, q.graph);
    let writable: HashSet<_> = assertions.iter().map(key).collect();
    let selected: HashSet<_> = graph.quads.iter().map(key).collect();
    let mut rows = HashSet::new();
    let mut graphs = HashSet::new();
    for op in ops {
        let permitted = match op {
            StatementOperation::AssertQuad(q) => writable.contains(&key(q)) && rows.insert(key(q)),
            StatementOperation::Withdraw(q) => selected.contains(&key(q)) && rows.insert(key(q)),
            StatementOperation::CreateGraph(i) => creates.contains(i) && graphs.insert(*i),
            StatementOperation::DropGraph(i) => drops.contains(i) && graphs.insert(*i),
        };
        if !permitted {
            return Err("ungranted or conflicting statement or graph operation".into());
        }
    }
    Ok(())
}
