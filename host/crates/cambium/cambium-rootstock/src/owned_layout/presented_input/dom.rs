// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Owned layout-DOM facts. No new identities or mutable-arena borrows survive.

use super::{LayoutDom, NodeId, WindowDom};
use layout_dom_api::{
    AttributeView, DoctypeView, FormControlState, LocalName, Namespace, NodeKind, QualName,
    QuirksMode, ShadowRootInit,
};
use rpds::HashTrieMap;

mod cache;
#[cfg(test)]
mod tests;
pub(crate) use cache::{FrozenDomCapture, FrozenDomWork};

#[derive(Debug)]
struct Node {
    parent: Option<NodeId>,
    previous: Option<NodeId>,
    next: Option<NodeId>,
    first_child: Option<NodeId>,
    flat_children: Option<Vec<NodeId>>,
    kind: NodeKind,
    name: Option<QualName>,
    attributes: Vec<(QualName, String)>,
    text: Option<String>,
    form: Option<FormControlState>,
    doctype: Option<(String, String, String)>,
    shadow_init: Option<ShadowRootInit>,
    shadow_root: Option<NodeId>,
    shadow_host: Option<NodeId>,
    assigned_slot: Option<NodeId>,
    assigned_nodes: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub(crate) struct FrozenDom {
    stamp: DomStamp,
    shadow_roots: Vec<NodeId>,
    nodes: HashTrieMap<NodeId, Node>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DomStamp {
    source: NodeId,
    root: NodeId,
    quirks: QuirksMode,
    structure: u64,
    sequence: u64,
}

impl DomStamp {
    fn read(dom: &WindowDom<'_>) -> Self {
        Self {
            source: dom.dom().document(),
            root: dom.document(),
            quirks: dom.quirks_mode(),
            structure: dom.dom().structure_epoch(),
            sequence: super::dom_sequence(dom),
        }
    }

    fn same_root(self, other: Self) -> bool {
        self.source == other.source && self.root == other.root
    }
}

impl Node {
    fn capture(dom: &WindowDom<'_>, id: NodeId) -> Self {
        Self::with_neighbors(dom, id, dom.prev_sibling(id), dom.next_sibling(id))
    }

    fn with_neighbors(
        dom: &WindowDom<'_>,
        id: NodeId,
        previous: Option<NodeId>,
        next: Option<NodeId>,
    ) -> Self {
        let shadow_root = dom.shadow_root(id);
        let assigned_nodes = dom.assigned_nodes(id);
        Self {
            parent: dom.parent(id),
            previous,
            next,
            first_child: dom.dom_children(id).next(),
            flat_children: (shadow_root.is_some() || !assigned_nodes.is_empty())
                .then(|| dom.flat_children(id).collect()),
            kind: dom.kind(id),
            name: dom.element_name(id).cloned(),
            attributes: dom
                .attributes(id)
                .map(|attr| (attr.name.clone(), attr.value.to_owned()))
                .collect(),
            text: dom.text(id).map(str::to_owned),
            form: dom.form_control_state(id),
            doctype: dom.doctype_data(id).map(|data| {
                (
                    data.name.to_owned(),
                    data.public_id.to_owned(),
                    data.system_id.to_owned(),
                )
            }),
            shadow_init: dom.shadow_init(id),
            shadow_root,
            shadow_host: dom.shadow_host(id),
            assigned_slot: dom.assigned_slot(id),
            assigned_nodes,
        }
    }
}

impl FrozenDom {
    pub(crate) fn capture(dom: &WindowDom<'_>) -> Self {
        let mut nodes = HashTrieMap::new();
        let mut pending = vec![(dom.document(), None, None)];
        // DOM children retain unslotted light children and inactive slot
        // fallback. Attached shadow roots add their separate node trees.
        // A flat-only traversal would lose both categories of input facts.
        while let Some((id, previous, next)) = pending.pop() {
            if nodes.contains_key(&id) || !dom.is_live(id) || !dom.contains(id) {
                continue;
            }
            let node = Node::with_neighbors(dom, id, previous, next);
            let mut children = dom.dom_children(id).peekable();
            let mut previous = None;
            while let Some(child) = children.next() {
                pending.push((child, previous, children.peek().copied()));
                previous = Some(child);
            }
            pending.extend(node.shadow_root.map(|root| (root, None, None)));
            nodes.insert_mut(id, node);
        }
        Self {
            stamp: DomStamp::read(dom),
            shadow_roots: dom
                .shadow_roots()
                .into_iter()
                .filter(|id| nodes.contains_key(id))
                .collect(),
            nodes,
        }
    }

    pub(crate) fn matches_dom(&self, dom: &WindowDom<'_>) -> bool {
        self.stamp == DomStamp::read(dom) && dom.is_live(dom.document())
    }

    fn scoped(&self, id: Option<NodeId>) -> Option<NodeId> {
        id.filter(|id| self.nodes.contains_key(id))
    }

    fn children_from(&self, first: Option<NodeId>) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.scoped(first), move |id| {
            self.scoped(self.nodes[id].next)
        })
    }
}

impl LayoutDom for FrozenDom {
    type NodeId = NodeId;

    fn document(&self) -> NodeId {
        self.stamp.root
    }
    fn is_live(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }
    fn quirks_mode(&self) -> QuirksMode {
        self.stamp.quirks
    }
    fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].parent)
    }
    fn prev_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].previous)
    }
    fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].next)
    }
    fn dom_children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children_from(self.nodes[&id].first_child)
    }
    fn flat_children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let node = &self.nodes[&id];
        let first = node
            .flat_children
            .is_none()
            .then_some(node.first_child)
            .flatten();
        let overrides = node.flat_children.as_deref().unwrap_or_default();
        self.children_from(first)
            .chain(overrides.iter().copied().filter(|id| self.is_live(*id)))
    }
    fn kind(&self, id: NodeId) -> NodeKind {
        self.nodes[&id].kind
    }
    fn opaque_id(&self, id: NodeId) -> u64 {
        id.raw()
    }
    fn element_name(&self, id: NodeId) -> Option<&QualName> {
        self.nodes[&id].name.as_ref()
    }
    fn attribute(&self, id: NodeId, ns: &Namespace, local: &LocalName) -> Option<&str> {
        self.nodes[&id]
            .attributes
            .iter()
            .find(|(name, _)| &name.ns == ns && &name.local == local)
            .map(|(_, value)| value.as_str())
    }
    fn attributes(&self, id: NodeId) -> impl Iterator<Item = AttributeView<'_>> + '_ {
        self.nodes[&id]
            .attributes
            .iter()
            .map(|(name, value)| AttributeView { name, value })
    }
    fn text(&self, id: NodeId) -> Option<&str> {
        self.nodes[&id].text.as_deref()
    }
    fn form_control_state(&self, id: NodeId) -> Option<FormControlState> {
        self.nodes[&id].form.clone()
    }
    fn doctype_data(&self, id: NodeId) -> Option<DoctypeView<'_>> {
        self.nodes[&id]
            .doctype
            .as_ref()
            .map(|(name, public_id, system_id)| DoctypeView {
                name,
                public_id,
                system_id,
            })
    }
    fn has_shadow_trees(&self) -> bool {
        !self.shadow_roots.is_empty()
    }
    fn shadow_init(&self, id: NodeId) -> Option<ShadowRootInit> {
        self.nodes[&id].shadow_init
    }
    fn shadow_root(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].shadow_root)
    }
    fn shadow_host(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].shadow_host)
    }
    fn shadow_roots(&self) -> Vec<NodeId> {
        self.shadow_roots.clone()
    }
    fn assigned_slot(&self, id: NodeId) -> Option<NodeId> {
        self.scoped(self.nodes[&id].assigned_slot)
    }
    fn assigned_nodes(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes[&id]
            .assigned_nodes
            .iter()
            .copied()
            .filter(|id| self.is_live(*id))
            .collect()
    }
}
