// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A guest hosted twice: a fixture behind an in-process carrier, relayed by
//! [`CarrierEndpoint`], behind a second in-process carrier. What the outer
//! host sees must be what a direct host sees.

use chirograph::{
    CachePolicy, ContentHash, IntentInvocation, PresentationManifest, ProjectionOffer,
    ProtocolVersion, ProjectionSession, Revision, SceneEpoch, SceneSnapshot,
};
use sceno::{Arrangement, InstanceId, Scene, Score, Spiral};

use super::*;
use crate::local::LocalCarrier;

const CARD: &[u8] = b"a card the guest serves";

fn session() -> ProjectionSession {
    ProjectionSession("guest".into())
}

fn request() -> ProjectionRequest {
    ProjectionRequest {
        version: ProtocolVersion::V1,
        session: session(),
        score: Score::new(Arrangement::Spiral(Spiral::default())),
    }
}

/// One projection, one resource, and an intent that advances the scene and
/// raises a notice.
#[derive(Default)]
struct Guest {
    notices: Vec<CarrierNotice>,
}

impl ProjectionCatalog for Guest {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "guest".into(),
            projections: vec![ProjectionOffer {
                label: "spiral".into(),
                request: request(),
            }],
        }
    }
}

impl ProjectionSource for Guest {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        Ok(ProjectionSnapshot {
            version: request.version,
            session: request.session,
            scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), Scene::new())
                .map_err(|error| format!("{error:?}"))?,
            presentation: PresentationManifest::default(),
            cache_policy: CachePolicy::default(),
        })
    }
}

impl PresentationSource for Guest {
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        if request.resource == ContentHash::of(CARD) {
            Ok(ResourceResponse::new(request.session, CARD.to_vec()))
        } else {
            Err("unknown resource".into())
        }
    }
}

impl IntentSink for Guest {
    type Error = String;
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        if intent.observed_revision != Revision(1) {
            return Ok(IntentResult::stale(SceneEpoch(1), Revision(2)));
        }
        self.notices.push(CarrierNotice {
            session: intent.session,
            epoch: SceneEpoch(1),
            revision: Revision(2),
        });
        Ok(IntentResult::Accepted)
    }
}

impl ProjectionNoticeSource for Guest {
    type Error = String;
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
        Ok(self.notices.pop())
    }
}

impl ResumableProjectionSource for Guest {
    type Error = String;
    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, String> {
        Ok(ResumeReply::Current(chirograph::ProjectionAck {
            session: request.session,
            epoch: request.epoch,
            revision: request.revision,
        }))
    }
}

fn direct() -> impl Carrier {
    LocalCarrier::new(Guest::default(), |guest: &mut Guest, request| {
        guest.resume(request)
    })
}

/// The guest seen through one relay: the inner carrier wrapped as an
/// endpoint, served again over an outer carrier.
fn relayed() -> impl Carrier {
    let relay = CarrierEndpoint::discover(direct()).expect("the guest answers discovery");
    LocalCarrier::new(relay, |relay: &mut CarrierEndpoint<_>, request| {
        relay.resume(request).map_err(|error| error.to_string())
    })
}

fn intent(revision: u64) -> CarrierRequestBody {
    CarrierRequestBody::Intent(IntentInvocation {
        session: session(),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(1),
        observed_revision: Revision(revision),
        intent: "select".into(),
        payload: Vec::new(),
    })
}

fn fetch(bytes: &[u8]) -> CarrierRequestBody {
    CarrierRequestBody::Resource(ResourceRequest {
        session: session(),
        resource: ContentHash::of(bytes),
    })
}

/// The verbs a host uses, in order, each answer written down.
fn transcript(carrier: &mut impl Carrier) -> Vec<String> {
    let mut lines = Vec::new();
    let mut ask = |carrier: &mut dyn Carrier, body| {
        lines.push(format!("{:?}", carrier.request(body)));
    };
    ask(carrier, CarrierRequestBody::Discover);
    ask(carrier, CarrierRequestBody::Snapshot(request()));
    ask(carrier, fetch(CARD));
    ask(carrier, fetch(b"absent"));
    ask(carrier, intent(1));
    ask(carrier, intent(7));
    ask(
        carrier,
        CarrierRequestBody::Resume(ResumeRequest::new(session(), SceneEpoch(1), Revision(2))),
    );
    lines.push(format!("{:?}", carrier.take_notice()));
    lines.push(format!("{:?}", carrier.take_notice()));
    lines
}

#[test]
fn a_relayed_guest_answers_as_the_guest_does() {
    let direct = transcript(&mut direct());
    let relayed = transcript(&mut relayed());
    assert_eq!(direct, relayed);
    assert!(direct[1].starts_with("Ok(Snapshot("), "{}", direct[1]);
    assert!(direct[7].contains("Revision(2)"), "the notice crossed: {}", direct[7]);
    assert_eq!(direct[8], "None", "a notice is delivered once");
}

#[test]
fn a_guest_relayed_twice_still_answers_as_the_guest_does() {
    let twice = CarrierEndpoint::discover(relayed()).expect("the relay answers discovery");
    let mut outer = LocalCarrier::new(twice, |relay: &mut CarrierEndpoint<_>, request| {
        relay.resume(request).map_err(|error| error.to_string())
    });
    assert_eq!(transcript(&mut direct()), transcript(&mut outer));
}

#[test]
fn a_refusal_behind_a_relay_stays_a_refusal() {
    let error = relayed().request(fetch(b"absent")).unwrap_err();
    assert!(error.message().contains("unknown resource"), "{error}");
    assert!(!error.is_disconnected(), "a guest saying no leaves the session intact");
}

#[test]
fn the_relay_offers_what_the_guest_offers() {
    let relay = CarrierEndpoint::discover(direct()).unwrap();
    assert_eq!(relay.describe(), Guest::default().describe());
}

#[test]
fn a_relayed_refusal_of_a_query_is_passed_on_not_swallowed() {
    let error = relayed()
        .request(CarrierRequestBody::Query(QueryRequest::first(session(), "ASK {}")))
        .unwrap_err();
    assert!(error.message().contains("holds no dataset"), "{error}");
}
