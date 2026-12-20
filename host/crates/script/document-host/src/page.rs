use std::collections::HashMap;
use std::path::Path;

use genet_scripted_dom::{NodeId, ScriptedDom};
use inker::session_engine::{HostMutation, HostMutationOp, HostMutationReport, HostNewNode};
use layout_dom_api::{LayoutDom, NodeKind};

use crate::mere::script::document::{AppendArgs, InsertArgs, Mutation, SetTextArgs};
use crate::mod_loader::InstallRecord;
use crate::{
    ApplyBatch, DocumentScript, Grant, NetFetcher, Quota, ReloadError, TurnError, TurnOutcome,
    mod_loader,
};

pub trait PageSurface {
    fn dom(&self) -> &ScriptedDom;
    fn apply(&mut self, mutations: &[HostMutation]) -> Result<HostMutationReport, String>;
}

#[must_use]
pub fn page_mutation_count(dom: &ScriptedDom) -> u64 {
    let (base, pending) = dom.pending_mutations();
    base + pending.len() as u64
}

fn label(dom: &ScriptedDom, node: NodeId) -> String {
    match dom.kind(node) {
        NodeKind::Element => dom
            .element_name(node)
            .map_or_else(|| "element".into(), |q| format!("<{}>", q.local)),
        other => format!("{other:?}").to_lowercase(),
    }
}

pub struct PageLink {
    map: HashMap<u64, u64>,
    page_count: u64,
}

impl PageLink {
    pub fn copy(page: &ScriptedDom) -> Result<(ScriptedDom, Self), String> {
        let html = page.inner_html(page.document());
        let copy = ScriptedDom::from_serialized_document(&html);
        let mut link = Self {
            map: HashMap::new(),
            page_count: page_mutation_count(page),
        };
        link.resync(&copy, page)?;
        Ok((copy, link))
    }

    fn resync(&mut self, copy: &ScriptedDom, page: &ScriptedDom) -> Result<(), String> {
        let mut map = HashMap::new();
        walk(copy, copy.document(), page, page.document(), "document", &mut map)?;
        self.map = map;
        Ok(())
    }

    fn page_node(&self, copy_node: u64) -> Option<u64> {
        self.map.get(&copy_node).copied()
    }

    #[must_use]
    pub fn moved(&self, page: &ScriptedDom) -> bool {
        page_mutation_count(page) != self.page_count
    }
}

fn walk(
    copy: &ScriptedDom,
    c: NodeId,
    page: &ScriptedDom,
    p: NodeId,
    at: &str,
    map: &mut HashMap<u64, u64>,
) -> Result<(), String> {
    let ck = copy.kind(c);
    if ck != page.kind(p) || label(copy, c) != label(page, p) {
        return Err(format!(
            "the page copy differs at {at}: the page has {} where the copy has {}",
            label(page, p),
            label(copy, c)
        ));
    }
    if matches!(ck, NodeKind::Text | NodeKind::Comment) && copy.text(c) != page.text(p) {
        return Err(format!("the page copy differs at {at}: text differs"));
    }
    let cc: Vec<NodeId> = copy.dom_children(c).collect();
    let pc: Vec<NodeId> = page.dom_children(p).collect();
    if cc.len() != pc.len() {
        return Err(format!(
            "the page copy differs under {at}: the page has {} children where the copy has {}",
            pc.len(),
            cc.len()
        ));
    }
    map.insert(copy.opaque_id(c), page.opaque_id(p));
    for (i, (c, p)) in cc.into_iter().zip(pc).enumerate() {
        let name = format!("{at}/{}[{i}]", label(page, p));
        walk(copy, c, page, p, &name, map)?;
    }
    Ok(())
}

fn to_host_mutations(
    link: &PageLink,
    copy: &ScriptedDom,
    batch: &ApplyBatch,
) -> Result<Vec<HostMutation>, String> {
    let target = |raw: u64| {
        link.page_node(raw)
            .ok_or_else(|| format!("node {raw} has no counterpart on the page"))
    };
    let mut out = Vec::with_capacity(batch.changes.len());
    for change in &batch.changes {
        out.push(match change {
            Mutation::SetText(SetTextArgs { node, text }) => {
                let page_node = target(*node)?;
                if !matches!(
                    copy.kind(NodeId::from_raw(*node)),
                    NodeKind::Text | NodeKind::Comment
                ) {
                    return Err(format!("set-text targets node {node}, which is not text"));
                }
                HostMutation::node(page_node, HostMutationOp::SetText { text: text.clone() })
            },
            Mutation::Remove(node) => HostMutation::node(target(*node)?, HostMutationOp::Remove),
            Mutation::InsertBefore(InsertArgs { reference, new }) => HostMutation::node(
                target(*reference)?,
                HostMutationOp::InsertBefore {
                    node: new_node(&new.kind, &new.text),
                },
            ),
            Mutation::AppendChild(AppendArgs { parent, new }) => HostMutation::node(
                target(*parent)?,
                HostMutationOp::AppendNode {
                    node: new_node(&new.kind, &new.text),
                },
            ),
        });
    }
    Ok(out)
}

fn new_node(kind: &str, text: &str) -> HostNewNode {
    if kind == "#text" {
        HostNewNode::Text(text.to_owned())
    } else {
        HostNewNode::Element {
            tag: kind.to_owned(),
            class: None,
            text: None,
        }
    }
}

pub struct PageTurn(Result<ApplyBatch, TurnError>);

pub struct PageScript {
    script: DocumentScript,
    link: PageLink,
}

impl PageScript {
    pub fn attach(
        component_path: &Path,
        page: &ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> Result<Self, String> {
        let (copy, link) = PageLink::copy(page)?;
        let script = DocumentScript::attach(component_path, copy, grant, quota, fetcher, net_origins)
            .map_err(|e| format!("{e:#}"))?;
        Ok(Self { script, link })
    }

    pub fn attach_pinned(
        component_path: &Path,
        record: &InstallRecord,
        page: &ScriptedDom,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
    ) -> Result<Self, String> {
        let (copy, link) = PageLink::copy(page)?;
        let script = DocumentScript::attach_pinned(
            component_path,
            record,
            copy,
            grant,
            quota,
            fetcher,
            net_origins,
        )
        .map_err(|e| format!("{e:#}"))?;
        Ok(Self { script, link })
    }

    pub fn deliver_event(
        &mut self,
        page: &mut dyn PageSurface,
        kind: &str,
        payload: &str,
    ) -> wasmtime::Result<TurnOutcome> {
        if self.link.moved(page.dom()) {
            return Ok(TurnOutcome::PageMoved);
        }
        let turn = self.run_turn(kind, payload)?;
        Ok(self.replay(turn, page))
    }

    pub fn run_turn(&mut self, kind: &str, payload: &str) -> wasmtime::Result<PageTurn> {
        self.script.call_event(kind, payload).map(PageTurn)
    }

    pub fn replay(&mut self, turn: PageTurn, page: &mut dyn PageSurface) -> TurnOutcome {
        let batch = match turn.0 {
            Ok(batch) => batch,
            Err(e) => return DocumentScript::turn_error(e),
        };
        if self.link.moved(page.dom()) {
            return TurnOutcome::PageMoved;
        }
        if batch.expected_revision != self.script.revision() {
            return TurnOutcome::Conflict(self.script.revision());
        }
        let mutations = match to_host_mutations(&self.link, self.script.dom(), &batch) {
            Ok(m) => m,
            Err(why) => return TurnOutcome::Refused(why),
        };
        if mutations.is_empty() {
            return self.script.commit_batch(batch);
        }
        match page.apply(&mutations) {
            Ok(report) if report.missed == 0 && report.applied == mutations.len() => {},
            Ok(report) => {
                return TurnOutcome::Refused(format!(
                    "the page took {} of {} changes; detach the mod",
                    report.applied,
                    mutations.len()
                ));
            },
            Err(why) => {
                return TurnOutcome::Refused(format!("the page refused the turn: {why}"));
            },
        }
        self.link.page_count = page_mutation_count(page.dom());
        let landed = match self.script.commit_batch(batch) {
            TurnOutcome::Applied(rev) => rev,
            other => return other,
        };
        if let Err(why) = self.link.resync(self.script.dom(), page.dom()) {
            return TurnOutcome::Refused(format!("the copy and the page diverged: {why}"));
        }
        TurnOutcome::Applied(landed)
    }

    #[must_use]
    pub fn dom(&self) -> &ScriptedDom {
        self.script.dom()
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.script.revision()
    }

    #[must_use]
    pub fn guest_logs(&self) -> &[String] {
        self.script.guest_logs()
    }

    #[must_use]
    pub fn page_moved(&self, page: &ScriptedDom) -> bool {
        self.link.moved(page)
    }

    pub fn reload(
        &mut self,
        component_path: &Path,
        grant: &Grant,
        quota: Quota,
        fetcher: Option<std::sync::Arc<dyn NetFetcher>>,
        net_origins: Vec<String>,
        record: Option<&mut mod_loader::InstallRecord>,
    ) -> Result<(), ReloadError> {
        self.script
            .reload(component_path, grant, quota, fetcher, net_origins, record)
    }

    pub fn detach(self) -> wasmtime::Result<()> {
        self.script.detach().map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mere::script::document::Block;

    #[test]
    fn append_child_maps_every_node_kind_to_append_node() {
        let page = ScriptedDom::from_serialized_document("<html><head></head><body><p>x</p></body></html>");
        let (copy, link) = PageLink::copy(&page).unwrap();
        let body = copy
            .dom_children(copy.dom_children(copy.document()).next().unwrap())
            .nth(1)
            .unwrap();
        let parent = copy.opaque_id(body);
        let block = |kind: &str, text: &str| Block {
            kind: kind.into(),
            text: text.into(),
        };
        let batch = ApplyBatch {
            expected_revision: 0,
            changes: vec![
                Mutation::AppendChild(AppendArgs { parent, new: block("p", "") }),
                Mutation::AppendChild(AppendArgs { parent, new: block("#text", "tail") }),
            ],
        };
        let out = to_host_mutations(&link, &copy, &batch).expect("both kinds translate");
        let ops: Vec<_> = out.iter().map(|m| m.op.clone()).collect();
        assert_eq!(
            ops,
            [
                HostMutationOp::AppendNode {
                    node: HostNewNode::Element { tag: "p".into(), class: None, text: None }
                },
                HostMutationOp::AppendNode { node: HostNewNode::Text("tail".into()) },
            ]
        );
        assert!(out.iter().all(|m| matches!(m.target, inker::session_engine::HostTarget::Node(_))));
    }
}
