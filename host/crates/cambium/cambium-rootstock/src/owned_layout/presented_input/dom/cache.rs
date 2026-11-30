// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::collections::HashSet;

use layout_dom_api::DomMutation;

use super::{DomStamp, FrozenDom, LayoutDom, Node, NodeId, WindowDom};

// A gap or a backlog beyond this limit takes the full capture route. Native
// input needs one current base, and never retains a sequence of old roots.
const MAX_DRAINED_MUTATIONS: usize = 4096;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FrozenDomWork {
    pub(crate) copied_nodes: usize,
    pub(crate) removed_nodes: usize,
    #[cfg(test)]
    pub(crate) full_capture: bool,
}

#[derive(Default)]
pub(crate) struct FrozenDomCapture {
    previous: Option<FrozenDom>,
    drained: Option<Vec<DomMutation<NodeId>>>,
}

impl FrozenDomCapture {
    /// Transfer the exact batch which layout drained, if it extends our base.
    pub(crate) fn record_mutations(
        &mut self,
        dom: &WindowDom<'_>,
        mutations: Vec<DomMutation<NodeId>>,
    ) {
        let (Some(previous), Some(drained)) = (&self.previous, self.drained.as_mut()) else {
            return;
        };
        let (base, _) = dom.dom().pending_mutations();
        let cursor = previous.stamp.sequence + drained.len() as u64;
        let contiguous = previous.stamp.same_root(DomStamp::read(dom))
            && base.checked_sub(mutations.len() as u64) == Some(cursor);
        if !contiguous || mutations.len() > MAX_DRAINED_MUTATIONS - drained.len() {
            self.drained = None;
        } else if drained.is_empty() {
            *drained = mutations;
        } else {
            drained.extend(mutations);
        }
    }

    pub(crate) fn capture(&mut self, dom: &WindowDom<'_>) -> (FrozenDom, FrozenDomWork) {
        let stamp = DomStamp::read(dom);
        let drained = self.drained.take();
        let candidate = self.previous.take().and_then(|previous| {
            if !previous.stamp.same_root(stamp)
                || !previous.is_live(stamp.root)
                || !dom.is_live(stamp.root)
                || !previous.shadow_roots.is_empty()
                || dom.has_shadow_trees()
            {
                return None;
            }
            if previous.stamp == stamp {
                return Some((previous, FrozenDomWork::default()));
            }
            let drained = drained?;
            let (base, pending) = dom.dom().pending_mutations();
            let cursor = previous.stamp.sequence + drained.len() as u64;
            let index = usize::try_from(cursor.checked_sub(base)?).ok()?;
            let pending = pending.get(index..)?;
            if pending.len() > MAX_DRAINED_MUTATIONS - drained.len() {
                return None;
            }
            let mutations = drained.iter().chain(pending);
            let mut edits = Edits::default();
            for mutation in mutations {
                edits.record(&previous, dom, mutation);
            }
            // Epoch-only structural edits are beyond the mutation replay
            // contract. Changes to quirks alone need only a fresh stamp.
            if previous.stamp.structure != stamp.structure && !edits.structural {
                return None;
            }
            Some(edits.apply(previous, dom, stamp))
        });
        let (snapshot, work) = candidate.unwrap_or_else(|| {
            let snapshot = FrozenDom::capture(dom);
            let work = FrozenDomWork {
                copied_nodes: snapshot.nodes.size(),
                #[cfg(test)]
                full_capture: true,
                ..Default::default()
            };
            (snapshot, work)
        });
        self.previous = Some(snapshot.clone());
        self.drained = Some(Vec::new());
        (snapshot, work)
    }
}

#[derive(Default)]
struct Edits {
    dirty: HashSet<NodeId>,
    branches: HashSet<NodeId>,
    structural: bool,
}

impl Edits {
    fn record(&mut self, old: &FrozenDom, dom: &WindowDom<'_>, mutation: &DomMutation<NodeId>) {
        match *mutation {
            DomMutation::Inserted { node, parent }
            | DomMutation::Removed {
                node,
                former_parent: parent,
            } => {
                self.dirty.insert(parent);
                self.branch(node, old, dom);
            },
            DomMutation::Moved {
                node,
                from_parent,
                to_parent,
            } => {
                self.dirty.extend([from_parent, to_parent]);
                self.branch(node, old, dom);
            },
            DomMutation::SubtreeReplaced { node } => {
                self.structural = true;
                self.dirty.insert(node);
                if old.is_live(node) {
                    self.branches.extend(old.dom_children(node));
                }
                if dom.contains(node) {
                    self.branches.extend(dom.dom_children(node));
                }
            },
            DomMutation::CharacterDataChanged { node } => {
                self.dirty.insert(node);
                // ScriptedDom also refreshes an uncontrolled textarea's
                // value when its direct text child changes.
                if dom.is_live(node)
                    && matches!(
                        dom.kind(node),
                        super::NodeKind::Text | super::NodeKind::CdataSection
                    )
                    && let Some(parent) = dom.parent(node)
                    && dom.element_name(parent).is_some_and(|name| {
                        name.local.as_str() == "textarea"
                            && name.ns.as_str() == "http://www.w3.org/1999/xhtml"
                    })
                {
                    self.dirty.insert(parent);
                }
            },
            DomMutation::AttributeChanged { node, .. }
            | DomMutation::FormControlStateChanged { node }
            | DomMutation::FormControlInteractionStateChanged { node }
            | DomMutation::OptionStateChanged { node }
            | DomMutation::FormControlCustomValidityChanged { node } => {
                self.dirty.insert(node);
            },
        }
    }

    fn branch(&mut self, id: NodeId, old: &FrozenDom, dom: &WindowDom<'_>) {
        self.structural = true;
        // SubtreeReplaced can already have queued this node for membership
        // reconciliation. A later reparent still affects both sibling edges.
        self.branches.insert(id);
        if let Some(node) = old.nodes.get(&id) {
            self.dirty.extend(node.previous);
            self.dirty.extend(node.next);
        }
        if dom.contains(id) {
            self.dirty.extend(dom.prev_sibling(id));
            self.dirty.extend(dom.next_sibling(id));
        }
    }

    fn apply(
        mut self,
        mut old: FrozenDom,
        dom: &WindowDom<'_>,
        stamp: DomStamp,
    ) -> (FrozenDom, FrozenDomWork) {
        // Walk whole branches only when membership of their root changed.
        // A move within the view changes the root, its parents and neighbors.
        let mut pending: Vec<_> = self.branches.iter().copied().collect();
        while let Some(id) = pending.pop() {
            self.dirty.insert(id);
            match (old.is_live(id), dom.contains(id)) {
                (true, false) => {
                    pending.extend(old.dom_children(id).filter(|id| self.branches.insert(*id)))
                },
                (false, true) => {
                    pending.extend(dom.dom_children(id).filter(|id| self.branches.insert(*id)))
                },
                _ => {},
            }
        }
        let mut work = FrozenDomWork::default();
        for id in self.dirty {
            if dom.contains(id) {
                old.nodes.insert_mut(id, Node::capture(dom, id));
                work.copied_nodes += 1;
            } else if old.nodes.contains_key(&id) {
                old.nodes.remove_mut(&id);
                work.removed_nodes += 1;
            }
        }
        old.stamp = stamp;
        (old, work)
    }
}
