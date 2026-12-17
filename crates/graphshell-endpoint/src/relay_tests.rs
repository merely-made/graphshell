// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A guest behind carriers that, like the WIT carrier, adopt one session and
//! refuse any other, relayed to several hosts and through a second relay.

use std::cell::RefCell;
use std::rc::Rc;

use chirograph::{
    CachePolicy, CapabilityProfile, CarrierRequest, ContentHash, FailureKind,
    PresentationCapability, PresentationManifest, ProjectionAck, ProjectionOffer, ProtocolVersion,
    Revision, SceneEpoch, SceneSnapshot, SessionStatus,
};
use sceno::{Arrangement, InstanceId, Scene, Score, Spiral};

use chirograph::*;

use super::*;
use crate::dispatch_common;
use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

const CARD: &[u8] = b"a card the guest serves";

fn score() -> Score {
    Score::new(Arrangement::Spiral(Spiral::default()))
}

fn offer(session: &ProjectionSession) -> EndpointDescriptor {
    EndpointDescriptor {
        label: "guest".into(),
        projections: vec![ProjectionOffer {
            label: "spiral".into(),
            request: ProjectionRequest {
                version: ProtocolVersion::V1,
                session: session.clone(),
                score: score(),
            },
        }],
    }
}

/// One projection, one resource, and an intent that raises a notice on the
/// session it was sent on.
#[derive(Default)]
struct Guest {
    notices: Vec<CarrierNotice>,
}

impl ProjectionCatalog for Guest {
    fn describe(&self) -> EndpointDescriptor {
        offer(&ProjectionSession("guest:unopened".into()))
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
        Ok(ResumeReply::Current(ProjectionAck {
            session: request.session,
            epoch: request.epoch,
            revision: request.revision,
        }))
    }
}

/// What a test can see of, and do to, one carrier it handed out.
#[derive(Default)]
struct Probe {
    /// Set to make every later request fail this way.
    fate: Option<CarrierError>,
    capabilities: Vec<CapabilityProfile>,
    closed: bool,
    requests: usize,
}

type OpenFn<E> = Box<dyn FnMut(&mut E, SessionOpen) -> Result<SessionOpened, CarrierError>>;

/// An endpoint served over a carrier with a session plane. Like
/// `WitCarrier::same`, it adopts the session it opened and refuses any other.
struct Served<E> {
    endpoint: Rc<RefCell<E>>,
    open: OpenFn<E>,
    session: Option<ProjectionSession>,
    probe: Rc<RefCell<Probe>>,
}

fn session_of(body: &CarrierRequestBody) -> Option<&ProjectionSession> {
    match body {
        CarrierRequestBody::Snapshot(request) => Some(&request.session),
        CarrierRequestBody::Resource(request) => Some(&request.session),
        CarrierRequestBody::ResourceChunk(request) => Some(&request.session),
        CarrierRequestBody::Resume(request) => Some(&request.session),
        CarrierRequestBody::Intent(intent) => Some(&intent.session),
        CarrierRequestBody::Query(request) => Some(&request.session),
        CarrierRequestBody::RetainedPages(request) => Some(&request.session),
        _ => None,
    }
}

impl<E> Carrier for Served<E>
where
    E: crate::CompleteEndpoint + ResumableProjectionSource + ProjectionNoticeSource,
    <E as ProjectionSource>::Error: std::fmt::Display,
    <E as PresentationSource>::Error: std::fmt::Display,
    <E as IntentSink>::Error: std::fmt::Display,
    <E as ResumableProjectionSource>::Error: std::fmt::Display,
{
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError> {
        let mut probe = self.probe.borrow_mut();
        probe.requests += 1;
        if let Some(fate) = &probe.fate {
            return Err(fate.clone());
        }
        match body {
            CarrierRequestBody::Open(open) => {
                probe.capabilities.push(open.capabilities.clone());
                let opened = (self.open)(&mut *self.endpoint.borrow_mut(), *open)?;
                self.session = Some(opened.descriptor.projections[0].request.session.clone());
                Ok(CarrierResponseBody::Opened(Box::new(opened)))
            },
            CarrierRequestBody::Close => {
                probe.closed = true;
                Ok(CarrierResponseBody::Closed)
            },
            body => {
                if session_of(&body) != self.session.as_ref() {
                    return Err(CarrierError::Refused(format!(
                        "session {:?} is not this carrier's {:?}",
                        session_of(&body),
                        self.session
                    )));
                }
                let response = dispatch_common(
                    &mut *self.endpoint.borrow_mut(),
                    CarrierRequest { id: 1, body },
                    &mut |endpoint: &mut E, request| {
                        endpoint.resume(request).map_err(|error| error.to_string())
                    },
                )
                .map_err(|_| CarrierError::Refused("session plane".into()))?;
                response.body.map_err(CarrierFailure::into_error)
            },
        }
    }

    fn take_notice(&mut self) -> Option<CarrierNotice> {
        // A shared endpoint's notice for another carrier's session is
        // dropped here; the tests that share one raise a single notice.
        let notice = self.endpoint.borrow_mut().poll_notice().ok().flatten()?;
        (Some(&notice.session) == self.session.as_ref()).then_some(notice)
    }

    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
        self.take_notice()
            .ok_or_else(|| CarrierError::Refused("no pending notice".into()))
    }

    fn shutdown(&mut self) -> Result<(), CarrierError> {
        Ok(())
    }
}

type Probes = Rc<RefCell<Vec<Rc<RefCell<Probe>>>>>;

/// A guest whose sessions are `guest:<n>`, one carrier per session, each
/// with its own guest state so notices cannot cross between carriers.
fn guest_connect(
    probes: Probes,
) -> impl FnMut(Option<&str>, Option<&HostSession>) -> Result<Served<Guest>, CarrierError> {
    let minted = Rc::new(RefCell::new(0_u64));
    move |_: Option<&str>, _: Option<&HostSession>| {
        let probe = Rc::new(RefCell::new(Probe::default()));
        probes.borrow_mut().push(probe.clone());
        let minted = minted.clone();
        Ok(Served {
            endpoint: Rc::new(RefCell::new(Guest::default())),
            open: Box::new(move |_: &mut Guest, open: SessionOpen| {
                *minted.borrow_mut() += 1;
                let id = ProjectionSession(format!("guest:{}", minted.borrow()));
                Ok(SessionOpened {
                    version: open.version,
                    descriptor: offer(&id),
                    status: SessionStatus::Live,
                    expires_at_ms: None,
                })
            }),
            session: None,
            probe,
        })
    }
}

fn open(capabilities: &[PresentationCapability]) -> SessionOpen {
    SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new(capabilities.iter().copied()),
    }
}

fn snapshot(session: &ProjectionSession) -> ProjectionRequest {
    ProjectionRequest {
        version: ProtocolVersion::V1,
        session: session.clone(),
        score: score(),
    }
}

fn intent(session: &ProjectionSession) -> IntentInvocation {
    IntentInvocation {
        session: session.clone(),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(1),
        observed_revision: Revision(1),
        intent: "select".into(),
        payload: Vec::new(),
    }
}

fn relay() -> (Relay<impl Connect<Carrier = Served<Guest>>>, Probes) {
    let probes = Probes::default();
    let relay = Relay::discover("relay", guest_connect(probes.clone())).unwrap();
    (relay, probes)
}

#[test]
fn two_hosts_get_their_own_sessions_and_their_own_answers() {
    let (mut relay, _) = relay();
    let (a, opened_a) = relay
        .open(open(&[PresentationCapability::PortableCard]))
        .unwrap();
    let (b, _) = relay
        .open(open(&[PresentationCapability::PortableCard]))
        .unwrap();
    assert_ne!(a, b);
    assert_eq!(
        opened_a.descriptor.projections[0].request.session, a,
        "the offer names the outer id"
    );
    assert_eq!(relay.snapshot(snapshot(&a)).unwrap().session, a);
    assert_eq!(relay.snapshot(snapshot(&b)).unwrap().session, b);
    let card = relay
        .resource(ResourceRequest {
            session: b.clone(),
            resource: ContentHash::of(CARD),
        })
        .unwrap();
    assert_eq!((card.session, card.bytes.as_slice()), (b, CARD));
}

#[test]
fn a_notice_reaches_the_host_whose_session_raised_it() {
    let (mut relay, _) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    let (b, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    assert!(matches!(
        relay.invoke(intent(&b)).unwrap(),
        IntentResult::Accepted
    ));
    let notice = relay.poll_notice().unwrap().expect("the notice crossed");
    assert_eq!(notice.session, b);
    assert_eq!(notice.revision, Revision(2));
    assert_eq!(relay.poll_notice().unwrap(), None, "delivered once");
    assert_ne!(notice.session, a);
}

#[test]
fn the_hosts_capabilities_reach_the_guest() {
    let (mut relay, probes) = relay();
    relay
        .open(open(&[PresentationCapability::EditableText]))
        .unwrap();
    let probes = probes.borrow();
    let seen = &probes.last().unwrap().borrow().capabilities;
    assert_eq!(
        seen,
        &vec![CapabilityProfile::new([
            PresentationCapability::EditableText
        ])]
    );
}

#[test]
fn a_guest_refusal_stays_a_refusal_and_the_session_goes_on() {
    let (mut relay, _) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    let refused = relay
        .resource(ResourceRequest {
            session: a.clone(),
            resource: ContentHash::of(b"absent"),
        })
        .unwrap_err();
    assert_eq!(
        refused,
        RelayError(CarrierError::Refused("unknown resource".into()), true)
    );
    assert!(
        relay.snapshot(snapshot(&a)).is_ok(),
        "a refusal leaves the session live"
    );
}

#[test]
fn a_guest_disconnection_ends_that_session_only() {
    let (mut relay, probes) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    let (b, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    let probe_a = probes.borrow()[1].clone();
    probe_a.borrow_mut().fate = Some(CarrierError::Disconnected("guest gone".into()));
    let error = relay.snapshot(snapshot(&a)).unwrap_err();
    assert!(error.carrier_error().is_disconnected(), "{error:?}");
    let asked = probe_a.borrow().requests;
    let again = relay.invoke(intent(&a)).unwrap_err();
    assert!(
        again.carrier_error().is_disconnected(),
        "repeated: {again:?}"
    );
    assert_eq!(
        probe_a.borrow().requests,
        asked,
        "an ended session is not asked again"
    );
    assert!(
        relay.snapshot(snapshot(&b)).is_ok(),
        "the other host is untouched"
    );
}

#[test]
fn a_guest_lapse_reaches_the_host_as_a_lapse() {
    let (mut relay, probes) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    probes.borrow()[1].borrow_mut().fate = Some(CarrierError::Lapsed(SessionStatus::Revoked));
    let error = relay.snapshot(snapshot(&a)).unwrap_err();
    assert_eq!(error.carrier_error().lapse(), Some(SessionStatus::Revoked));
    let again = relay
        .resume(ResumeRequest::new(a, SceneEpoch(1), Revision(1)))
        .unwrap_err();
    assert_eq!(again.carrier_error().lapse(), Some(SessionStatus::Revoked));
}

#[test]
fn a_session_the_relay_never_opened_is_refused() {
    let (mut relay, _) = relay();
    let error = relay
        .snapshot(snapshot(&ProjectionSession("relay:9".into())))
        .unwrap_err();
    assert!(
        matches!(error.carrier_error(), CarrierError::Refused(_)),
        "{error:?}"
    );
}

#[test]
fn resume_answers_under_the_outer_session() {
    let (mut relay, _) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    match relay
        .resume(ResumeRequest::new(a.clone(), SceneEpoch(1), Revision(1)))
        .unwrap()
    {
        ResumeReply::Current(ack) => assert_eq!(ack.session, a),
        other => panic!("expected current, got {other:?}"),
    }
}

#[test]
fn a_newer_host_is_answered_in_the_relays_version() {
    let (mut relay, _) = relay();
    let newer = SessionOpen {
        version: ProtocolVersion { major: 1, minor: 9 },
        capabilities: CapabilityProfile::new([PresentationCapability::Image]),
    };
    let (_, opened) = relay.open(newer).unwrap();
    assert_eq!(opened.version, ProtocolVersion::V1);
}

#[test]
fn closing_closes_the_guest_session() {
    let (mut relay, probes) = relay();
    let (a, _) = relay.open(open(&[PresentationCapability::Image])).unwrap();
    relay.close(&a);
    assert!(probes.borrow()[1].borrow().closed);
    assert_eq!(relay.open_sessions(), 0);
}

#[test]
fn a_relay_of_a_relay_keeps_hosts_apart() {
    let (inner, _) = relay();
    let inner = Rc::new(RefCell::new(inner));
    let connect = {
        let inner = inner.clone();
        move |_: Option<&str>, _: Option<&HostSession>| {
            Ok(Served {
                endpoint: inner.clone(),
                open: Box::new(|relay: &mut Relay<_>, open| {
                    relay
                        .open(open)
                        .map(|(_, opened)| opened)
                        .map_err(|error| error.0)
                }),
                session: None,
                probe: Rc::default(),
            })
        }
    };
    let mut outer = Relay::discover("outer", connect).unwrap();
    let (a, _) = outer.open(open(&[PresentationCapability::Image])).unwrap();
    let (b, _) = outer.open(open(&[PresentationCapability::Image])).unwrap();
    assert_eq!(
        inner.borrow().open_sessions(),
        2,
        "one inner session per outer one"
    );
    assert_eq!(outer.snapshot(snapshot(&a)).unwrap().session, a);
    outer.invoke(intent(&a)).unwrap();
    assert_eq!(outer.poll_notice().unwrap().map(|n| n.session), Some(a));
    assert!(outer.snapshot(snapshot(&b)).is_ok());
}

#[test]
fn a_disconnect_two_levels_down_reaches_the_top_as_a_disconnect() {
    let (inner, probes) = relay();
    let inner = Rc::new(RefCell::new(inner));
    let connect = {
        let inner = inner.clone();
        move |_: Option<&str>, _: Option<&HostSession>| {
            Ok(Served {
                endpoint: inner.clone(),
                open: Box::new(|relay: &mut Relay<_>, open| {
                    relay
                        .open(open)
                        .map(|(_, opened)| opened)
                        .map_err(|error| error.0)
                }),
                session: None,
                probe: Rc::default(),
            })
        }
    };
    let mut outer = Relay::discover("outer", connect).unwrap();
    let (a, _) = outer.open(open(&[PresentationCapability::Image])).unwrap();
    probes.borrow()[1].borrow_mut().fate = Some(CarrierError::Disconnected("guest gone".into()));
    let error = outer.snapshot(snapshot(&a)).unwrap_err();
    assert!(error.carrier_error().is_disconnected(), "{error:?}");
    assert_eq!(error.to_string(), "guest gone", "one message, no prefixes");
    assert!(error.failure().beyond);

    probes.borrow()[1].borrow_mut().fate = None;
    let (b, _) = outer.open(open(&[PresentationCapability::Image])).unwrap();
    probes.borrow()[2].borrow_mut().fate = Some(CarrierError::Lapsed(SessionStatus::Expired));
    let lapse = outer.snapshot(snapshot(&b)).unwrap_err();
    assert_eq!(lapse.carrier_error().lapse(), Some(SessionStatus::Expired));
}

#[test]
fn only_the_relays_own_refusal_is_not_from_beyond() {
    let (mut relay, _) = relay();
    let unheld = relay
        .snapshot(snapshot(&ProjectionSession("nobody".into())))
        .unwrap_err();
    assert!(!unheld.failure().beyond);
    assert_eq!(unheld.failure().kind, FailureKind::Refused);
}

#[test]
fn each_mount_is_its_own_guest() {
    let probes = Probes::default();
    let mut at = std::collections::BTreeMap::from([
        (None, guest_connect(probes.clone())),
        (Some("a".to_string()), guest_connect(probes.clone())),
        (Some("b".to_string()), guest_connect(probes.clone())),
    ]);
    let connect = move |mount: Option<&str>, host: Option<&HostSession>| {
        let route = mount.map(str::to_string);
        let connect = at
            .get_mut(&route)
            .ok_or_else(|| CarrierError::Disconnected(format!("no guest at {route:?}")))?;
        connect(mount, host)
    };
    let mut relay = Relay::discover("relay", connect).unwrap();
    relay.mount("a").unwrap();
    relay.mount("b").unwrap();
    assert!(relay.mount("down").is_err());
    assert_eq!(
        relay.mounts(),
        ["a", "b"],
        "a guest that is down is not offered"
    );

    let image = || open(&[PresentationCapability::Image]);
    let session = |name: &str| ProjectionSession(name.into());
    relay.open_as(session("one"), Some("a"), image()).unwrap();
    let on_a = probes.borrow().len() - 1;
    relay.open_as(session("two"), Some("b"), image()).unwrap();
    probes.borrow()[on_a].borrow_mut().fate = Some(CarrierError::Disconnected("gone".into()));
    assert!(relay.snapshot(snapshot(&session("one"))).is_err());
    assert!(relay.snapshot(snapshot(&session("two"))).is_ok());

    relay.unmount("b");
    let refused = relay
        .open_as(session("three"), Some("b"), image())
        .unwrap_err();
    assert!(!refused.failure().beyond, "the relay's own refusal");
    assert!(
        relay.snapshot(snapshot(&session("two"))).is_ok(),
        "an open session goes on"
    );
}
