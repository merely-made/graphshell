// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A relay on real carriers: the fixture guest behind `WitServer` over OS
//! pipes, one guest channel per host session, and the relay itself behind a
//! second `WitServer` that its hosts reach through `WitCarrier`.
#![cfg(all(feature = "wit-testkit", feature = "relay", any(unix, windows)))]

use chirograph::{
    CapabilityProfile, Carrier, CarrierError, CarrierRequestBody, CarrierResponseBody, ContentHash,
    IntentInvocation, IntentResult, PresentationCapability, ProjectionRequest, ProjectionSnapshot,
    ProjectionSession, ProtocolVersion, ResourceRequest, Revision, SceneEpoch, SessionOpen,
    SessionStatus,
};
use graphshell_endpoint::relay::{GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::testkit::{CARD, CountdownGate, FixtureEndpoint};
use graphshell_endpoint::values::{Convert, projections};
use graphshell_endpoint::wit::{
    Calls, MAX_FRAME, SessionCalls, WitCarrier, WitServer, serve,
};
use sceno::{Arrangement, InstanceId, Score, Spiral};
use script_wire::Serve;

fn score() -> Score {
    Score::new(Arrangement::Spiral(Spiral::default()))
}

/// Serve the relay on one channel, its guest allowing `guest_calls` session
/// calls before it revokes. Returns the relay's open sessions once the
/// channel ends.
fn relay_on(
    end: impl Serve + Send + 'static,
    guest_calls: usize,
) -> std::thread::JoinHandle<usize> {
    gated_relay_on(end, guest_calls, usize::MAX)
}

/// [`relay_on`], with the relay's own door allowing `door_calls` rechecks.
fn gated_relay_on(
    end: impl Serve + Send + 'static,
    guest_calls: usize,
    door_calls: usize,
) -> std::thread::JoinHandle<usize> {
    std::thread::spawn(move || {
        let connect = move |_: Option<&HostSession>| {
            let (client, end) = script_wire::pipe::pair(MAX_FRAME)
                .map_err(|error| CarrierError::Disconnected(error.to_string()))?;
            std::thread::spawn(move || {
                let mut guest =
                    WitServer::new(FixtureEndpoint::default(), CountdownGate::new(guest_calls));
                let _ = serve(&mut guest, end);
            });
            Ok::<_, CarrierError>(WitCarrier::new(Calls::new(client)))
        };
        let shared = SharedRelay::new(Relay::discover("relay", connect).expect("discovery"));
        let gate = GatedRelay {
            relay: shared.clone(),
            door: CountdownGate::new(door_calls),
        };
        let mut server = WitServer::new(shared.clone(), gate);
        serve(&mut server, end).expect("the channel ends cleanly");
        shared.relay().borrow().open_sessions()
    })
}

fn open(capabilities: &[PresentationCapability]) -> CarrierRequestBody {
    CarrierRequestBody::Open(Box::new(SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new(capabilities.iter().copied()),
    }))
}

fn session_of(opened: CarrierResponseBody) -> ProjectionSession {
    match opened {
        CarrierResponseBody::Opened(opened) => {
            opened.descriptor.projections[0].request.session.clone()
        },
        other => panic!("expected an opened session, got {other:?}"),
    }
}

fn snapshot(session: &ProjectionSession) -> CarrierRequestBody {
    CarrierRequestBody::Snapshot(ProjectionRequest {
        version: ProtocolVersion::V1,
        session: session.clone(),
        score: score(),
    })
}

#[test]
fn a_host_reaches_the_guest_through_the_relay_on_wit_carriers() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let relay = relay_on(end, 100);
    let mut host = WitCarrier::new(Calls::new(client));

    let refused = host.request(open(&[])).unwrap_err();
    assert!(
        refused.message().contains("no presentation capability"),
        "the host's capabilities reached the guest: {refused}"
    );

    let session = session_of(
        host.request(open(&[PresentationCapability::PortableCard]))
            .unwrap(),
    );
    assert!(
        session.0.starts_with("fixture:admitted:"),
        "the relay's door minted the id: {}",
        session.0
    );
    match host.request(snapshot(&session)).unwrap() {
        CarrierResponseBody::Snapshot(snapshot) => assert_eq!(snapshot.session, session),
        other => panic!("expected a snapshot, got {other:?}"),
    }
    match host
        .request(CarrierRequestBody::Resource(ResourceRequest {
            session: session.clone(),
            resource: ContentHash::of(CARD),
        }))
        .unwrap()
    {
        CarrierResponseBody::Resource(card) => assert_eq!(card.bytes, CARD),
        other => panic!("expected the card, got {other:?}"),
    }
    let intent = CarrierRequestBody::Intent(IntentInvocation {
        session: session.clone(),
        target: InstanceId(0),
        observed_epoch: SceneEpoch(1),
        observed_revision: Revision(1),
        intent: "select".into(),
        payload: vec![7; 8],
    });
    assert!(matches!(
        host.request(intent).unwrap(),
        CarrierResponseBody::Intent(IntentResult::Accepted)
    ));
    let notice = host.wait_for_notice().unwrap();
    assert_eq!((notice.session, notice.revision), (session, Revision(2)));

    drop(host);
    assert_eq!(
        relay.join().unwrap(),
        0,
        "the channel's end closed the guest session"
    );
}

#[test]
fn two_hosts_on_one_relay_channel_keep_their_own_sessions() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let relay = relay_on(end, 100);
    let mut calls = Calls::new(client);
    let open: projections::SessionOpen = SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new([PresentationCapability::Image]),
    }
    .convert()
    .unwrap();
    let (a, _) = calls.open(open.clone()).unwrap();
    let (b, _) = calls.open(open).unwrap();
    let ask = projections::ProjectionAsk {
        version: ProtocolVersion::V1.convert().unwrap(),
        score: score().convert().unwrap(),
    };
    let session = |calls: &mut Calls<_>, handle| {
        let sealed = calls.snapshot(handle, ask.clone()).unwrap();
        let snapshot: ProjectionSnapshot = chirograph::envelope::open(&sealed).unwrap();
        snapshot.session
    };
    let (sa, sb) = (session(&mut calls, &a), session(&mut calls, &b));
    assert_ne!(sa, sb, "each host has its own guest session");
    calls.close(a).unwrap();
    calls.close(b).unwrap();
    drop(calls);
    assert_eq!(relay.join().unwrap(), 0);
}

#[test]
fn a_guest_revocation_reaches_the_host_as_a_lapse() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    // Open and one snapshot use the guest's allowance; the next call lapses.
    let relay = relay_on(end, 1);
    let mut host = WitCarrier::new(Calls::new(client));
    let session = session_of(
        host.request(open(&[PresentationCapability::PortableCard]))
            .unwrap(),
    );
    assert!(host.request(snapshot(&session)).is_ok());
    // The guest revokes on this call, and the lapse crosses on it (P2).
    let lapsed = host.request(snapshot(&session)).unwrap_err();
    assert_eq!(lapsed.lapse(), Some(SessionStatus::Revoked), "{lapsed:?}");
    let again = host.request(snapshot(&session)).unwrap_err();
    assert_eq!(again.lapse(), Some(SessionStatus::Revoked), "{again:?}");
    drop(host);
    relay.join().unwrap();
}

#[test]
fn the_relays_own_door_admits_and_revokes() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    // The guest would serve for ever; the relay's door allows open and one call.
    let relay = gated_relay_on(end, usize::MAX, 1);
    let mut host = WitCarrier::new(Calls::new(client));
    let refused = host.request(open(&[])).unwrap_err();
    assert!(
        refused.to_string().contains("no presentation capability"),
        "{refused}"
    );
    let session = session_of(
        host.request(open(&[PresentationCapability::PortableCard]))
            .unwrap(),
    );
    assert!(
        session.0.starts_with("fixture:admitted:"),
        "the door names the session: {session:?}"
    );
    assert!(host.request(snapshot(&session)).is_ok());
    let lapsed = host.request(snapshot(&session)).unwrap_err();
    assert_eq!(lapsed.lapse(), Some(SessionStatus::Revoked), "{lapsed:?}");
    drop(host);
    assert_eq!(
        relay.join().unwrap(),
        0,
        "the guest session closed with the channel"
    );
}

#[test]
fn an_inner_notice_wakes_the_outer_wait_with_no_polling() {
    use std::sync::{Arc, Mutex, mpsc};

    let (signal, signals) = mpsc::channel();
    let signals = Arc::new(Mutex::new(Some(signals)));
    let (polls_out, polls) = mpsc::channel::<u64>();
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let relay = std::thread::spawn(move || {
        let connect = move |host: Option<&HostSession>| {
            let (client, end) = script_wire::pipe::pair(MAX_FRAME)
                .map_err(|error| CarrierError::Disconnected(error.to_string()))?;
            // Discovery gets a plain fixture; the one host session gets the
            // fixture that blocks for a signal.
            let endpoint = match host {
                Some(_) => FixtureEndpoint::signalled(
                    signals.lock().unwrap().take().expect("one host session"),
                ),
                None => FixtureEndpoint::default(),
            };
            let polls = polls_out.clone();
            std::thread::spawn(move || {
                let mut guest = WitServer::new(endpoint, CountdownGate::new(usize::MAX));
                let _ = serve(&mut guest, end);
                let _ = polls.send(guest.notice_polls());
            });
            Ok::<_, CarrierError>(WitCarrier::new(Calls::new(client)))
        };
        let shared = SharedRelay::new(Relay::discover("relay", connect).expect("discovery"));
        let gate = GatedRelay {
            relay: shared.clone(),
            door: CountdownGate::new(usize::MAX),
        };
        let mut server = WitServer::new(shared, gate);
        serve(&mut server, end).expect("the channel ends cleanly");
        server.notice_polls()
    });
    let mut host = WitCarrier::new(Calls::new(client));
    let session = session_of(
        host.request(open(&[PresentationCapability::PortableCard]))
            .unwrap(),
    );
    let waker = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        signal.send((5, 9)).unwrap();
    });
    let notice = host.wait_for_notice().unwrap();
    assert_eq!(notice.session, session);
    assert_eq!(
        (notice.epoch, notice.revision),
        (SceneEpoch(5), Revision(9))
    );
    waker.join().unwrap();
    drop(host);
    assert_eq!(relay.join().unwrap(), 0, "the relay's server never slept");
    let guest_polls: Vec<u64> = polls.iter().collect();
    assert!(!guest_polls.is_empty());
    assert!(
        guest_polls.iter().all(|&p| p == 0),
        "a guest server slept: {guest_polls:?}"
    );
}
