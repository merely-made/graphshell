// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::collections::HashSet;

use layout_dom_api::{DomMutation, LayoutDom};

use crate::{NodeId, WindowDom, owned_layout::has_custom_leaf_tag};

#[cfg(test)]
thread_local! {
    static DISCOVERY_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn take_discovery_visits() -> usize {
    DISCOVERY_VISITS.with(|visits| visits.replace(0))
}

/// Leaf tags in this window's light and shadow DOM, including hidden and
/// unassigned nodes. Only the flat-tree geometry pass decides which keys render.
#[derive(Default)]
pub(crate) struct LeafPresence {
    scanned: Option<Snapshot>,
    nodes: HashSet<NodeId>,
    shadow_roots: HashSet<NodeId>,
}

struct Snapshot {
    document: NodeId,
    mount: NodeId,
    structure_epoch: u64,
    mutation_end: u64,
}

impl LeafPresence {
    pub(crate) fn refresh(
        &mut self,
        dom: &WindowDom<'_>,
        mutations: &[DomMutation<NodeId>],
    ) -> bool {
        let arena = dom.dom();
        let (base, pending) = arena.pending_mutations();
        let current = Snapshot {
            document: arena.document(),
            mount: dom.document(),
            structure_epoch: arena.structure_epoch(),
            mutation_end: base + pending.len() as u64,
        };
        match self.scanned.as_ref().filter(|previous| {
            previous.document == current.document && previous.mount == current.mount
        }) {
            Some(previous) if previous.structure_epoch == current.structure_epoch => {},
            Some(previous)
                if current.mutation_end.checked_sub(previous.mutation_end)
                    == Some(mutations.len() as u64) =>
            {
                self.patch(dom, mutations);
            },
            // A new mount or an incomplete batch requires a fresh observation.
            _ => {
                self.nodes.clear();
                self.shadow_roots.clear();
                self.scan(dom, [dom.document()]);
            },
        }
        self.scanned = Some(current);
        !self.nodes.is_empty()
    }

    fn patch(&mut self, dom: &WindowDom<'_>, mutations: &[DomMutation<NodeId>]) {
        self.nodes.retain(|&node| in_window(dom, node));
        // Declarative realization can attach a new shadow root and its contents
        // without routing any layout mutation. Revisit only newly seen roots.
        let shadows: HashSet<_> = dom
            .shadow_roots()
            .into_iter()
            .filter(|&root| in_window(dom, root))
            .collect();
        let changed: HashSet<_> = mutations
            .iter()
            .filter_map(|mutation| match *mutation {
                DomMutation::Inserted { node, .. }
                | DomMutation::Moved { node, .. }
                | DomMutation::SubtreeReplaced { node } => Some(node),
                _ => None,
            })
            .filter(|&node| in_window(dom, node))
            .chain(shadows.difference(&self.shadow_roots).copied())
            .collect();
        self.shadow_roots = shadows;
        // An inserted parent and its separately recorded inserted children
        // share a single scan of their final subtree.
        let roots = changed.iter().copied().filter(|&node| {
            !std::iter::successors(physical_parent(dom, node), |&parent| {
                physical_parent(dom, parent)
            })
            .any(|ancestor| changed.contains(&ancestor))
        });
        self.scan(dom, roots);
    }

    fn scan(&mut self, dom: &WindowDom<'_>, roots: impl IntoIterator<Item = NodeId>) {
        let mut pending: Vec<_> = roots.into_iter().collect();
        while let Some(node) = pending.pop() {
            #[cfg(test)]
            DISCOVERY_VISITS.with(|visits| visits.set(visits.get() + 1));
            if has_custom_leaf_tag(dom, node) {
                self.nodes.insert(node);
            }
            pending.extend(dom.dom_children(node));
            if let Some(shadow) = dom.shadow_root(node) {
                self.shadow_roots.insert(shadow);
                pending.push(shadow);
            }
        }
    }
}

fn in_window(dom: &WindowDom<'_>, node: NodeId) -> bool {
    dom.is_live(node)
        && std::iter::successors(Some(node), |&node| physical_parent(dom, node))
            .any(|node| node == dom.document())
}

fn physical_parent(dom: &WindowDom<'_>, node: NodeId) -> Option<NodeId> {
    if node == dom.document() {
        return None;
    }
    dom.parent(node).or_else(|| {
        dom.shadow_host(node)
            .filter(|&host| dom.shadow_root(host) == Some(node))
    })
}

#[cfg(test)]
mod tests;
