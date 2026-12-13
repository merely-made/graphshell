// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use std::cell::RefCell;
use std::rc::Rc;

use genet_scripted_dom::{NodeId, ScriptedDom};
use mere_surface_api::{
    ProviderId, SourceKindId, SurfaceAvailability, SurfaceDescriptor, SurfaceId,
    SurfaceSourceShape,
};

use super::*;
use crate::surface::{ResolvedSurfaceEvent, SurfaceEffect, SurfaceViewport};
use crate::{DomHandle, El, GenetAppRunner, SessionFailure, el};

fn query(revision: &str) -> SurfaceSearchQuery {
    SurfaceSearchQuery { revision: revision.into(), text: "page".into(), limit: 10 }
}

fn activation(revision: &str, id: &str) -> SurfaceSearchActivation {
    SurfaceSearchActivation { revision: revision.into(), id: id.into() }
}

fn rows() -> SurfaceSearchRows {
    SurfaceSearchRows {
        revision: "r2".into(),
        rows: vec![
            SurfaceSearchRow { id: "a".into(), title: "Alpha".into(), detail: None },
            SurfaceSearchRow { id: "b".into(), title: "Beta".into(), detail: Some("kept".into()) },
        ],
        summary: "2 matches".into(),
    }
}

fn offer() -> SurfaceSearch {
    SurfaceSearch {
        revision: "r1".into(),
        label: "Kept pages".into(),
        prompt: "Search kept pages".into(),
    }
}

#[test]
fn a_current_query_and_activation_are_admitted() {
    assert_eq!(offer().admit(&query("r1")), Ok(()));
    let rows = rows();
    let row = rows.admit(&activation("r2", "b")).expect("a current row is admitted");
    assert_eq!(row.title, "Beta");
}

#[test]
fn a_stale_revision_is_refused() {
    assert_eq!(offer().admit(&query("r0")), Err(STALE_SEARCH.to_owned()));
    assert_eq!(rows().admit(&activation("r1", "a")), Err(STALE_SEARCH.to_owned()));
}

#[test]
fn a_row_that_is_not_offered_is_refused() {
    assert_eq!(
        rows().admit(&activation("r2", "missing")),
        Err("That result is no longer offered.".to_owned())
    );
}

type View = El<String, (), ()>;

fn view(_: &()) -> View {
    el::<_, (), ()>("div", "search".to_owned())
}

fn descriptor() -> SurfaceDescriptor {
    SurfaceDescriptor {
        provider_id: ProviderId::from("example"),
        surface_id: SurfaceId::from("example.search"),
        label: "example.search".to_owned(),
        accepted_source: SurfaceSourceShape::One(SourceKindId::from("example.source")),
    }
}

fn dom() -> DomHandle {
    Rc::new(RefCell::new(ScriptedDom::new()))
}

fn bare() -> impl RetainedSurfaceSession {
    crate::RunnerSurfaceSession::new(
        descriptor(),
        GenetAppRunner::new(dom(), view as fn(&()) -> View, ()),
        |_: &()| SurfaceAvailability::Available,
        |_: &mut (), _viewport| {},
        |_action: ()| Vec::new(),
    )
}

/// A session that answers a search, and panics when asked for the query text
/// `boom` or the row id `boom`. Everything else is the bare session's.
struct Searching {
    inner: Box<dyn RetainedSurfaceSession>,
}

fn searching() -> Searching {
    Searching { inner: Box::new(bare()) }
}

impl RetainedSurfaceSession for Searching {
    fn descriptor(&self) -> &SurfaceDescriptor {
        self.inner.descriptor()
    }
    fn availability(&self) -> SurfaceAvailability {
        self.inner.availability()
    }
    fn dom(&self) -> DomHandle {
        self.inner.dom()
    }
    fn root(&self) -> NodeId {
        self.inner.root()
    }
    fn focus(&self) -> Option<NodeId> {
        self.inner.focus()
    }
    fn set_focus(&mut self, node: Option<NodeId>) -> Vec<SurfaceEffect> {
        self.inner.set_focus(node)
    }
    fn focus_traverse(&mut self, forward: bool) -> Vec<SurfaceEffect> {
        self.inner.focus_traverse(forward)
    }
    fn focusables(&self) -> Vec<NodeId> {
        self.inner.focusables()
    }
    fn pointer_capture(&self) -> Option<NodeId> {
        self.inner.pointer_capture()
    }
    fn pointer_target(&self, hit: NodeId) -> Option<NodeId> {
        self.inner.pointer_target(hit)
    }
    fn hover_target(&self, hit: NodeId) -> Option<NodeId> {
        self.inner.hover_target(hit)
    }
    fn wheel_target(&self, hit: NodeId) -> Option<NodeId> {
        self.inner.wheel_target(hit)
    }
    fn sync_viewport(&mut self, viewport: SurfaceViewport) -> Vec<SurfaceEffect> {
        self.inner.sync_viewport(viewport)
    }
    fn dispatch(&mut self, event: ResolvedSurfaceEvent) -> Vec<SurfaceEffect> {
        self.inner.dispatch(event)
    }

    fn published_search(&self) -> Option<SurfaceSearch> {
        Some(offer())
    }

    fn search(&mut self, query: SurfaceSearchQuery) -> Result<SurfaceSearchRows, String> {
        offer().admit(&query)?;
        if query.text == "boom" {
            panic!("search bug");
        }
        Ok(rows())
    }

    fn activate_search_row(&mut self, activation: SurfaceSearchActivation) -> Result<(), String> {
        if activation.id == "boom" {
            panic!("activation bug");
        }
        rows().admit(&activation).map(|_| ())
    }
}

#[test]
fn a_session_that_does_not_override_publishes_no_search_and_refuses_both_calls() {
    let mut plain = bare();
    assert_eq!(plain.published_search(), None);
    assert_eq!(plain.search(query("r1")), Err("This surface offers no search.".to_owned()));
    assert!(plain.activate_search_row(activation("r2", "a")).is_err());

    let mut contained = ContainedSession::new(bare());
    assert_eq!(contained.published_search(), None);
    assert!(contained.search(query("r1")).is_err());
    assert!(contained.activate_search_row(activation("r2", "a")).is_err());
    assert_eq!(contained.failure(), None, "a refusal is not a failure");
}

#[test]
fn a_contained_session_forwards_the_search() {
    let mut contained = ContainedSession::new(searching());
    assert_eq!(contained.published_search(), Some(offer()));
    assert_eq!(contained.search(query("r1")), Ok(rows()));
    assert_eq!(contained.search(query("r0")), Err(STALE_SEARCH.to_owned()));
    assert_eq!(contained.activate_search_row(activation("r2", "a")), Ok(()));
    assert_eq!(contained.activate_search_row(activation("r1", "a")), Err(STALE_SEARCH.to_owned()));
    assert_eq!(contained.failure(), None);
}

#[test]
fn a_panic_inside_search_retires_the_session() {
    let mut contained = ContainedSession::new(searching());
    let mut boom = query("r1");
    boom.text = "boom".into();
    assert_eq!(contained.search(boom), Err("The surface is unavailable.".to_owned()));
    assert_eq!(
        contained.failure(),
        Some(SessionFailure { call: "search", message: Some("search bug".to_owned()) })
    );
    assert_eq!(contained.published_search(), None);
    assert_eq!(contained.search(query("r1")), Err("The surface is unavailable.".to_owned()));
}

#[test]
fn a_panic_inside_an_activation_retires_the_session() {
    let mut contained = ContainedSession::new(searching());
    assert_eq!(
        contained.activate_search_row(activation("r2", "boom")),
        Err("The surface is unavailable.".to_owned())
    );
    assert_eq!(
        contained.failure(),
        Some(SessionFailure { call: "activate_search_row", message: Some("activation bug".to_owned()) })
    );
    assert_eq!(contained.published_search(), None);
    assert_eq!(
        contained.activate_search_row(activation("r2", "a")),
        Err("The surface is unavailable.".to_owned())
    );
}
