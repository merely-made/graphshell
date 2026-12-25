wit_bindgen::generate!({
    path: "../../wit",
    world: "document-core",
});

use crate::mere::script::caps::granted;
use crate::mere::script::document::{
    AppendArgs, Block, DocumentQuery, DocumentView, InsertArgs, Mutation, SetTextArgs, ViewNode,
};
use crate::mere::script::document_host::inspect;
use crate::mere::script::log::log;
use crate::mere::script::net::{fetch, Request, Response};

struct Component;

fn first<'a>(view: &'a DocumentView, kind: &str) -> Option<&'a ViewNode> {
    view.nodes.iter().find(|n| n.kind == kind)
}

fn element(tag: &str) -> Block {
    Block { kind: tag.to_string(), text: String::new() }
}

impl Guest for Component {
    fn activate() {
        let caps = granted();
        log(&format!("guest: activated; granted [{}]", caps.join(", ")));
    }

    fn deactivate() {
        log("guest: deactivated");
    }

    async fn handle_event(ev: Event) -> Result<ApplyBatch, TurnError> {
        let Event { kind, payload } = ev;
        let view = inspect(DocumentQuery::WholeDocument);
        log(&format!(
            "guest: turn '{kind}' at rev {} ({} nodes pulled)",
            view.revision,
            view.nodes.len()
        ));

        let changes = match kind.as_str() {
            "set" => {
                let t = first(&view, "#text")
                    .ok_or_else(|| TurnError::Refused("no text node".to_string()))?;
                vec![Mutation::SetText(SetTextArgs { node: t.id, text: payload })]
            }
            "append" => {
                let body =
                    first(&view, "body").ok_or_else(|| TurnError::Refused("no body".to_string()))?;
                vec![Mutation::AppendChild(AppendArgs { parent: body.id, new: element("p") })]
            }
            "fetch" => {
                let t = first(&view, "#text")
                    .ok_or_else(|| TurnError::Refused("no text node".to_string()))?;
                let resp = fetch(Request { url: payload })
                    .await
                    .map_err(|e| TurnError::Refused(format!("fetch failed: {e}")))?;
                vec![Mutation::SetText(SetTextArgs { node: t.id, text: resp.body })]
            }
            "fetch-twice" => {
                let t = first(&view, "#text")
                    .ok_or_else(|| TurnError::Refused("no text node".to_string()))?;
                let _ = fetch(Request { url: payload.clone() })
                    .await
                    .map_err(|e| TurnError::Refused(format!("fetch 1 failed: {e}")))?;
                let resp = fetch(Request { url: payload })
                    .await
                    .map_err(|e| TurnError::Refused(format!("fetch 2 failed: {e}")))?;
                vec![Mutation::SetText(SetTextArgs { node: t.id, text: resp.body })]
            }
            "fetch-both" => {
                let t = first(&view, "#text")
                    .ok_or_else(|| TurnError::Refused("no text node".to_string()))?;
                let (a, b) = payload
                    .split_once(' ')
                    .ok_or_else(|| TurnError::Refused("two URLs, please".to_string()))?;
                let (a, b) = (Request { url: a.into() }, Request { url: b.into() });
                let (a, b) = futures::join!(fetch(a), fetch(b));
                let body = |r: Result<Response, String>| {
                    r.map(|r| r.body)
                        .map_err(|e| TurnError::Refused(format!("fetch failed: {e}")))
                };
                let text = format!("{} {}", body(a)?, body(b)?);
                vec![Mutation::SetText(SetTextArgs { node: t.id, text })]
            }
            "fetch-and-spin" => {
                let mut open = std::pin::pin!(fetch(Request { url: payload }));
                let _ = futures::poll!(open.as_mut());
                let mut n = 0u64;
                loop {
                    n = std::hint::black_box(n.wrapping_add(1));
                }
            }
            "insert" => {
                let p = first(&view, "p")
                    .ok_or_else(|| TurnError::Refused("no paragraph".to_string()))?;
                vec![Mutation::InsertBefore(InsertArgs { reference: p.id, new: element("p") })]
            }
            "remove" => {
                let body =
                    first(&view, "body").ok_or_else(|| TurnError::Refused("no body".to_string()))?;
                let last = view
                    .nodes
                    .iter()
                    .filter(|n| n.parent == Some(body.id))
                    .next_back()
                    .ok_or_else(|| TurnError::Refused("body has no children".to_string()))?;
                vec![Mutation::Remove(last.id)]
            }
            "stale" => {
                let t = first(&view, "#text")
                    .ok_or_else(|| TurnError::Refused("no text node".to_string()))?;
                return Ok(ApplyBatch {
                    expected_revision: view.revision.saturating_sub(1),
                    changes: vec![Mutation::SetText(SetTextArgs {
                        node: t.id,
                        text: "stale edit".to_string(),
                    })],
                });
            }
            "bad-id" => vec![Mutation::SetText(SetTextArgs {
                node: u64::MAX,
                text: "ghost".to_string(),
            })],
            "subtree" => {
                if let Some(body) = first(&view, "body") {
                    let sub = inspect(DocumentQuery::Subtree(body.id));
                    log(&format!(
                        "  scoped inspect subtree({}) -> {} of {} nodes",
                        body.id,
                        sub.nodes.len(),
                        view.nodes.len()
                    ));
                }
                vec![]
            }
            other => return Err(TurnError::Refused(format!("unknown event kind: {other}"))),
        };

        Ok(ApplyBatch { expected_revision: view.revision, changes })
    }
}

export!(Component);
