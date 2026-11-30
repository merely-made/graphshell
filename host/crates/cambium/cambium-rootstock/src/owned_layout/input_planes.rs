// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A published packet keeps immutable layout and style planes. On a retained
//! scroll the UI writes the other pair. After presentation the retired pair
//! can accept the same local row splice, ready for the following scroll.

use super::*;
use std::{cell::Cell, collections::HashSet};

type Planes = (Rc<StylePlane<NodeId>>, Rc<LiveryLayout<NodeId>>);

#[derive(Default)]
pub(super) struct InputPlanes {
    started: Cell<bool>,
    full_copies: Cell<usize>,
    writable: Option<Planes>,
    batch: Option<RowBatch>,
}

struct RowBatch {
    previous_generation: u64,
    mutations: Vec<DomMutation<NodeId>>,
    restyled: HashSet<NodeId>,
}

impl InputPlanes {
    pub(super) fn reset(&mut self) {
        self.started.set(false);
        self.writable = None;
        self.batch = None;
    }
}

impl OwnedLayout {
    fn copy_input_planes(&self) -> Planes {
        let copies = &self.input_planes.full_copies;
        copies.set(copies.get() + 1);
        (
            Rc::new((*self.styles).clone()),
            Rc::new((*self.fragments).clone()),
        )
    }

    pub(crate) fn take_input_full_plane_copies(&self) -> usize {
        self.input_planes.full_copies.replace(0)
    }

    pub(super) fn capture_input_planes(&self) -> Planes {
        if self.input_planes.started.replace(true) {
            (self.styles.clone(), self.fragments.clone())
        } else {
            // Seed both buffers on the first capture, before the first row enters.
            self.copy_input_planes()
        }
    }

    pub(super) fn prepare_writable_planes(&mut self) {
        if Rc::strong_count(&self.fragments) > 1 || Rc::strong_count(&self.styles) > 1 {
            (self.styles, self.fragments) = self
                .input_planes
                .writable
                .take()
                .unwrap_or_else(|| self.copy_input_planes());
        }
        self.input_planes.writable = None;
    }

    pub(super) fn record_input_plane_batch(&mut self, mutations: &[DomMutation<NodeId>]) {
        self.input_planes.batch = (self.input_planes.started.get()
            && self.borrowed_work.route == genet_livery::BorrowedLayoutRoute::ScrollBatch)
            .then(|| {
                self.style.restyled_elements().map(|restyled| RowBatch {
                    previous_generation: self.generation,
                    mutations: mutations.to_vec(),
                    restyled: restyled.clone(),
                })
            })
            .flatten();
    }

    /// The caller has published the successor and verified its DOM and layout
    /// stamps. Only the immediately preceding, exclusively owned pair qualifies.
    pub(crate) fn recycle_input_planes(
        &mut self,
        dom: &crate::WindowDom<'_>,
        previous: PresentedInput,
    ) -> usize {
        if !std::sync::Arc::ptr_eq(&previous.layout_lifetime, &self.input_lifetime) {
            return 0;
        }
        let generation = previous.layout_generation();
        if generation == self.generation {
            // A scroll-offset-only publication may retire the independent cold
            // pair before the first structural change. It is already current.
            if Rc::strong_count(&previous.styles) == 1 && Rc::strong_count(&previous.fragments) == 1
            {
                self.input_planes.writable = Some((previous.styles, previous.fragments));
            }
            return 0;
        }
        let Some(batch) = self.input_planes.batch.as_ref() else {
            return 0;
        };
        if generation != batch.previous_generation || dom.has_shadow_trees() {
            return 0;
        }
        let (Ok(mut styles), Ok(mut fragments)) = (
            Rc::try_unwrap(previous.styles),
            Rc::try_unwrap(previous.fragments),
        ) else {
            return 0;
        };
        let mut work = genet_livery::BorrowedLayoutWork::default();
        let retained = fragments
            .relayout_borrowed_dom_profiled(
                dom,
                &self.style_set,
                self.style.styles(),
                &mut styles,
                Some(&batch.restyled),
                self.device.viewport_sizes,
                &batch.mutations,
                &mut self.text,
                &HostImageLookup {
                    bytes: &self.images,
                    vectors: self.vectors.as_ref(),
                },
                &mut work,
            )
            .unwrap_or(false);
        if retained && work.route == genet_livery::BorrowedLayoutRoute::ScrollBatch {
            self.input_planes.writable = Some((Rc::new(styles), Rc::new(fragments)));
        }
        work.formatted_fragments
    }
}
