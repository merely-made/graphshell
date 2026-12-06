// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The owner route over the pipe: Djinn opens it on one session of a mere and
//! answers each carrier request this window's route session sends. The
//! graph view is a projection of the graph the route hydrates.

use super::{State, graph};
use chirograph::{CapabilityProfile, EndpointDescriptor, PresentationCapability};
use mere_overmap::owner_window::{Focus, OWNER_APPLICATION, Request};
use mere_overmap::route_session::MereRouteSession;
use mere_view::ViewStatus;

pub(super) struct Route {
    generation: u64,
    focus: Focus,
    session: MereRouteSession,
    /// The source stamp the graph view was last built from.
    shown: Option<u64>,
}

fn open(descriptor: Result<Vec<u8>, String>) -> Result<MereRouteSession, String> {
    let descriptor: EndpointDescriptor =
        chirograph::wire::decode(&descriptor?).map_err(|e| e.to_string())?;
    Ok(MereRouteSession::from_descriptor(
        descriptor,
        CapabilityProfile::new([PresentationCapability::PortableCard]),
        OWNER_APPLICATION,
    )?
    .reader())
}

impl State {
    pub(super) fn open_route(
        &mut self,
        focus: Focus,
        generation: u64,
        descriptor: Result<Vec<u8>, String>,
    ) {
        if self
            .route
            .as_ref()
            .is_some_and(|r| r.generation == generation && descriptor.is_ok())
        {
            return;
        }
        if self.remote.origin.take().is_some() {
            self.graph = None;
        }
        self.frame = None;
        self.notice = None;
        self.route = None;
        match open(descriptor) {
            Ok(session) => {
                self.route = Some(Route {
                    generation,
                    focus,
                    session,
                    shown: None,
                });
                self.pump();
            },
            Err(message) => self.show(focus, Err(message)),
        }
    }

    pub(super) fn route_item(&mut self, generation: u64, item: &[u8]) {
        let Some(route) = &mut self.route else { return };
        if route.generation != generation {
            return;
        }
        route.session.on_item(item);
        self.pump();
    }

    /// Send what the session asks next, then show what it has read.
    fn pump(&mut self) {
        let Some(route) = &mut self.route else { return };
        let generation = route.generation;
        for item in route.session.take_outgoing() {
            self.request(Request::Route { generation, item });
        }
        let Some(route) = &mut self.route else { return };
        if route.session.status() == "unavailable" {
            let message = match &route.session.model().status {
                ViewStatus::Unavailable(note) => note.message.clone(),
                _ => "The mere's route closed.".into(),
            };
            let focus = route.focus.clone();
            self.route = None;
            self.show(focus, Err(message));
            return;
        }
        let stamp = route.session.source().map(|source| source.stamp);
        if stamp.is_none() || stamp == route.shown {
            return;
        }
        route.shown = stamp;
        let focus = route.focus.clone();
        let reading = graph::Reading::route(&route.session, focus.graph);
        if let Some(reading) = reading {
            self.show(focus, Ok(reading));
        }
    }

    fn show(&mut self, focus: Focus, reading: Result<graph::Reading, String>) {
        let ok = reading.is_ok();
        graph::Browser::receive(&mut self.graph, focus, reading);
        if ok {
            self.arrived();
        } else {
            self.nav = Default::default();
        }
    }
}
