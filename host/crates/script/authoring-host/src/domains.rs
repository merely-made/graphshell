//! The owner projects granted objects into local tables. Keep the original
//! request (including its slot mapping and revision) on this side. The reply
//! can replace only the operation field. Semantic validation and mutation
//! remain with the domain owner.
use super::*;
use arrangement::exports::mere::authoring::arrangement as music;
use bytes::exports::mere::authoring::bytes as raw;
use statements::exports::mere::authoring::statements as rdf;
use std::sync::atomic::{AtomicU64, Ordering};
use tree::exports::mere::authoring::tree as dom;

static NEXT: AtomicU64 = AtomicU64::new(1);

fn replace<T, V, A, B>(r: Request<T, V, A>, operations: B) -> Request<T, V, B> {
    Request {
        request_id: r.request_id,
        author: r.author,
        owner: r.owner,
        target: r.target,
        expected: r.expected,
        schema: r.schema,
        operations,
    }
}

macro_rules! call {
    ($host:expr, $component:expr, $budget:expr, $role:ident, $world:ident, $access:ident, $($args:expr),+) => {{
        let invocation=NEXT.try_update(Ordering::Relaxed,Ordering::Relaxed,|i|i.checked_add(1))
            .map_err(|_|wasmtime::format_err!("invocation space exhausted"))?;
        let context=$role::mere::authoring::protocol::Request {invocation};
        let (mut store,component,linker)=$host.prepare($component,$budget)?;
        let bindings=store.run(|s|$role::$world::instantiate_async(s,&component,&linker))?;
        let tool=bindings.$access();
        let reply=store.run(|s|tool.call_propose(s,context,$($args),+))?
            .map_err(|why|wasmtime::format_err!("tool refused: {why:?}"))?;
        if reply.invocation!=invocation { wasmtime::bail!("expired authoring invocation"); }
        reply.operations
    }};
}

fn slot(index: u32, len: usize) -> wasmtime::Result<usize> {
    if index as usize >= len {
        wasmtime::bail!("outside authoring grant");
    }
    Ok(index as usize)
}

impl Host {
    /// Byte windows remain byte arrays. The host can recover the exact
    /// preimage even if the selected bytes aren't a valid UTF-8 string.
    ///
    /// # Errors
    /// Refuse a failed invocation or an ambiguous or out-of-window splice.
    pub fn propose_bytes<T, V>(
        &self,
        component: &[u8],
        budget: Budget,
        request: Request<T, V, Vec<Vec<u8>>>,
    ) -> wasmtime::Result<Request<T, V, Vec<raw::Splice>>> {
        let windows = &request.operations;
        let mut ops = call!(
            self,
            component,
            budget,
            bytes,
            ByteTool,
            mere_authoring_bytes,
            windows
        );
        ops.sort_by_key(|op| (op.target.window, op.target.start));
        let mut previous = None;
        for op in &ops {
            let r = op.target;
            let window = &windows[slot(r.window, windows.len())?];
            if r.start > r.end
                || r.end > window.len() as u64
                || previous.is_some_and(|(w, s, e)| w == r.window && (r.start < e || r.start == s))
            {
                wasmtime::bail!("invalid byte splice");
            }
            previous = Some((r.window, r.start, r.end));
        }
        Ok(replace(request, ops))
    }

    /// # Errors
    /// Refuse a failed invocation, invalid parent or unknown slot.
    pub fn propose_tree<T, V>(
        &self,
        component: &[u8],
        budget: Budget,
        request: Request<T, V, Vec<dom::Node>>,
    ) -> wasmtime::Result<Request<T, V, Vec<dom::Operation>>> {
        let nodes = &request.operations;
        for node in nodes {
            if let Some(parent) = node.parent {
                slot(parent, nodes.len())?;
            }
        }
        let ops = call!(
            self,
            component,
            budget,
            tree,
            TreeTool,
            mere_authoring_tree,
            nodes
        );
        for op in &ops {
            slot(op.target, nodes.len())?;
        }
        Ok(replace(request, ops))
    }

    /// # Errors
    /// Refuse a failed invocation or a reference outside the granted term table.
    pub fn propose_statements<T, V>(
        &self,
        component: &[u8],
        budget: Budget,
        request: Request<T, V, (Vec<rdf::Term>, Vec<rdf::Quad>)>,
    ) -> wasmtime::Result<Request<T, V, Vec<rdf::Operation>>> {
        let (terms, quads) = &request.operations;
        let check = |q: &rdf::Quad| -> wasmtime::Result<()> {
            for i in [q.subject, q.predicate, q.object] {
                slot(i, terms.len())?;
            }
            if let Some(graph) = q.graph {
                slot(graph, terms.len())?;
            }
            Ok(())
        };
        for q in quads {
            check(q)?;
        }
        let ops = call!(
            self,
            component,
            budget,
            statements,
            StatementTool,
            mere_authoring_statements,
            terms,
            quads
        );
        for op in &ops {
            match op {
                rdf::Operation::AssertQuad(q) | rdf::Operation::Withdraw(q) => check(q)?,
                rdf::Operation::CreateGraph(i) | rdf::Operation::DropGraph(i) => {
                    slot(*i, terms.len())?;
                },
            }
        }
        Ok(replace(request, ops))
    }

    /// # Errors
    /// Refuse a failed invocation, invalid timing or out-of-grant span.
    pub fn propose_arrangement<T, V>(
        &self,
        component: &[u8],
        budget: Budget,
        request: Request<T, V, Vec<music::Interval>>,
        granted_ticks: u64,
    ) -> wasmtime::Result<Request<T, V, Vec<music::Operation>>> {
        let spans = &request.operations;
        let invalid =
            |s: &music::Interval| s.start_tick >= s.end_tick || s.end_tick > granted_ticks;
        if spans.iter().any(invalid) {
            wasmtime::bail!("invalid arrangement grant");
        }
        let ops = call!(
            self,
            component,
            budget,
            arrangement,
            ArrangementTool,
            mere_authoring_arrangement,
            spans
        );
        for op in &ops {
            slot(op.target, spans.len())?;
            if invalid(&op.timing) {
                wasmtime::bail!("outside granted tick range");
            }
        }
        Ok(replace(request, ops))
    }
}
