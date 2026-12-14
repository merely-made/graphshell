// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! An editable showing is a revocable route, not document identity. Capture
//! synchronously borrows the producer, then transfers immutable inputs to the
//! domain. Completion and history navigation never look up the active tile.
use mere::checkpoint::Context;
use pandect::document::Part;
use pandect::document::{
    Baseline, Binding, Capture, Source, Trigger, Triggers, restore::Historical,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Showing {
    pub binding: Binding,
    pub instance: String,
}

mod parts;
use parts::Witness;
pub use parts::{DocumentParts, FrozenParts, SourceLayout};

#[derive(Clone)]
pub struct Revision {
    pub showing: Showing,
    pub working: Source,
    pub baseline: Baseline,
    pub owned_facets: BTreeMap<String, Part>,
    pub assets: BTreeMap<String, Part>,
}

pub trait Producer {
    fn snapshot(&self) -> Result<Revision, String>;
    /// True for an unsaved owned facet or asset edit at the same generation.
    fn metadata_dirty(&self) -> bool {
        false
    }
    /// Interpret the frozen source only; never resolve effects on open.
    type ReadOnly;
    fn historical(&self, kept: &Historical) -> Result<Self::ReadOnly, String>;
}

pub trait Authority {
    /// Resolve every domain record at one revision, including evidence
    /// selection and leases. May not substitute a newer showing.
    fn select(&self, revision: Revision) -> Result<Capture, String>;
    fn current(&self, showing: &Showing) -> bool;
    type Ticket;
    /// Check authority and the exact route again while persisting the intent.
    fn admit(
        &mut self,
        showing: &Showing,
        reason: Trigger,
        capture: Capture,
    ) -> Result<Self::Ticket, String>;
}

pub fn capture<A: Authority>(
    producer: &impl Producer,
    owner: &mut A,
    showing: &Showing,
    reason: Trigger,
    triggers: &Triggers,
    elapsed_ms: u64,
) -> Result<Option<A::Ticket>, String> {
    if !owner.current(showing) {
        return Err("stale document showing".into());
    }
    let revision = producer.snapshot()?;
    if revision.showing != *showing {
        return Err("document changed before capture".into());
    }
    let dirty = producer.metadata_dirty() || !matches!(revision.baseline, Baseline::SameAsWorking);
    if !triggers.due(reason, dirty, elapsed_ms) {
        return Ok(None);
    }
    let witness = Witness::new(
        &revision.working,
        &revision.baseline,
        &revision.owned_facets,
        &revision.assets,
    )?;
    let selected = owner.select(revision)?;
    selected.validate()?;
    if selected.binding != showing.binding
        || Witness::new(
            &selected.working,
            &selected.baseline,
            &selected.owned_facets,
            &selected.assets,
        )? != witness
        || !owner.current(showing)
    {
        return Err("capture belongs to a different document revision".into());
    }
    owner.admit(showing, reason, selected).map(Some)
}

impl Revision {
    /// A producer with no eligible interpretations must still supply the
    /// actual context and profile, even when the selection has zero rows.
    pub fn with_context(self, context: Context, profile: String) -> Result<Capture, String> {
        let capture = Capture {
            binding: self.showing.binding,
            working: self.working,
            baseline: self.baseline,
            owned_facets: self.owned_facets,
            assets: self.assets,
            context,
            evidence_profile: profile,
            dependencies: BTreeMap::new(),
            evidence: BTreeMap::new(),
        };
        capture.validate()?;
        Ok(capture)
    }
}
#[cfg(all(test, feature = "native"))]
mod reopen;

#[cfg(test)]
mod tests {
    use super::*;
    use mere::checkpoint::Scope;
    use pandect::document::{Profile, profile::schema};
    use std::cell::Cell;

    struct Tile {
        showing: Showing,
        bytes: Vec<u8>,
    }
    impl Producer for Tile {
        type ReadOnly = Source;
        fn snapshot(&self) -> Result<Revision, String> {
            let mut working =
                Source::single(schema("application/octet-stream"), self.bytes.clone());
            working.parts.insert(
                "asset/a".into(),
                Part {
                    schema: schema("image/png"),
                    bytes: vec![0xff, 0, 1],
                },
            );
            Ok(Revision {
                showing: self.showing.clone(),
                working,
                baseline: Baseline::NeverSaved,
                assets: BTreeMap::new(),
                owned_facets: BTreeMap::new(),
            })
        }
        fn historical(&self, kept: &Historical) -> Result<Source, String> {
            Ok(kept.capture().working.clone())
        }
    }
    struct Domain {
        current: Cell<bool>,
        navigate: bool,
    }
    impl Authority for Domain {
        type Ticket = Capture;
        fn select(&self, revision: Revision) -> Result<Capture, String> {
            let context = Context::new(
                Scope {
                    domain: revision.showing.binding.domain.clone(),
                    revision: "committed/42".into(),
                    selection: "document".into(),
                    history: false,
                    vocabularies: Default::default(),
                },
                [],
                [],
            )?;
            if self.navigate {
                self.current.set(false)
            }
            revision.with_context(context, Profile::default().revision)
        }
        fn current(&self, _: &Showing) -> bool {
            self.current.get()
        }
        fn admit(&mut self, _: &Showing, _: Trigger, c: Capture) -> Result<Capture, String> {
            Ok(c)
        }
    }
    #[test]
    fn routed_snapshot_is_generation_bound_and_not_text_specific() {
        let showing = Showing {
            binding: Binding {
                domain: "file".into(),
                document: uuid::Uuid::new_v4(),
                generation: 7,
                format: "binary".into(),
                showing: "node".into(),
                resource: "resource".into(),
            },
            instance: "pane".into(),
        };
        let mut owner = Domain {
            current: Cell::new(true),
            navigate: false,
        };
        let mut tile = Tile {
            showing: showing.clone(),
            bytes: vec![0xff, 0, 13, 10],
        };
        let keep = |t: &Tile, o: &mut Domain| {
            capture(t, o, &showing, Trigger::Manual, &Triggers::default(), 0)
        };
        let ticket = keep(&tile, &mut owner).unwrap().unwrap();
        tile.bytes.clear();
        assert_eq!(ticket.working.parts["source"].bytes, [0xff, 0, 13, 10]);
        assert_eq!(ticket.working.parts.len(), 2);
        owner.navigate = true;
        assert!(keep(&tile, &mut owner).is_err());
        owner.current.set(true);
        tile.showing.binding.generation += 1;
        assert!(keep(&tile, &mut owner).is_err());
    }
}
