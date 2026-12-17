// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! One relay component over several component guests (wasm components W5): the host names
//! the guest it opens, and a lapse or a trap in one leaves the others served.
//!
//! host, relay component, native relay, then one component per session at each route, each
//! over its own native fixture.

mod common;

use std::sync::Arc;

use app_host::projection::ProjectionGuest;
use app_host::{Watchdog, guarded_engine, watchdog};
use chirograph::{CarrierError, EndpointDescriptor};
use common::{Revocable, Woken, open_request, relay_component, snapshot, terms};
use graphshell_endpoint::relay::{GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::testkit::{Bell, CountdownGate, FixtureEndpoint};
use graphshell_endpoint::wit::{Failure, SessionCalls, WitCarrier, WitServer};

/// The relay component, the bell in the guest at `steady`, and the door of the guest at
/// `lapsing`. A session on `frail` opens, and its next call traps.
fn rig() -> (ProjectionGuest, Bell, Revocable, Watchdog) {
    let engine = guarded_engine().unwrap();
    let dog = watchdog(&engine);
    let bytes = relay_component();
    let (bell, gate) = (Bell::default(), Revocable::new());

    let connect = {
        let (engine, bytes) = (engine.clone(), bytes.clone());
        let (bell, gate) = (bell.clone(), gate.clone());
        move |mount: Option<&str>, _: Option<&HostSession>| {
            let mut rung = Bell::default();
            let mut door = Revocable::new();
            let mut inner = None;
            match mount {
                Some("steady") => rung = bell.clone(),
                Some("lapsing") => door = gate.clone(),
                Some("frail") => inner = Some("trap".to_string()),
                _ => return Err(CarrierError::Refused("name a mount".into())),
            }
            let mut fixture = FixtureEndpoint::belled(rung);
            fixture.mounts.extend(inner.clone());
            let service = Some(Box::new(WitServer::new(fixture, door)) as _);
            let guest = ProjectionGuest::attach(&engine, &bytes, service, terms())
                .map_err(|error| CarrierError::Disconnected(format!("{error:#}")))?;
            Ok(WitCarrier::to_mount(guest, inner))
        }
    };
    let own = EndpointDescriptor {
        label: "host".into(),
        projections: Vec::new(),
    };
    let mut relay = Relay::new("host", own, connect);
    for route in ["steady", "lapsing", "frail"] {
        relay.mount(route).unwrap();
    }
    let relay = SharedRelay::new(relay);
    let gate_in_front = GatedRelay {
        relay: relay.clone(),
        door: CountdownGate::new(usize::MAX),
    };
    let service = Some(Box::new(WitServer::new(relay, gate_in_front)) as _);
    let guest = ProjectionGuest::attach(&engine, &bytes, service, terms()).unwrap();
    (guest, bell, gate, dog)
}

#[test]
fn a_host_names_the_guest_it_opens() {
    let (mut host, ..) = rig();
    assert_eq!(host.mounts().unwrap(), ["frail", "lapsing", "steady"]);
    assert_eq!(host.discover(None).unwrap().label, "host");
    assert_eq!(host.discover(Some("steady")).unwrap().label, "fixture");
    assert_eq!(
        host.discover(Some("frail")).unwrap().label,
        "fixture at trap"
    );
    for refused in [
        host.discover(Some("elsewhere")).map(drop),
        host.open(Some("elsewhere"), open_request()).map(drop),
        host.open(None, open_request()).map(drop),
    ] {
        assert!(matches!(refused, Err(Failure::Refused(_))), "{refused:?}");
    }
}

#[test]
fn a_lapse_or_a_trap_in_one_guest_leaves_the_others_served() {
    let (mut host, bell, gate, _dog) = rig();
    let mut open = |mount| host.open(Some(mount), open_request()).unwrap().0;
    let (steady, lapsing, frail) = (open("steady"), open("lapsing"), open("frail"));

    let (ours, theirs) = (Arc::new(Woken::default()), Arc::new(Woken::default()));
    let waits = ours.poll(&mut host, &steady);
    assert!(waits.is_pending(), "{waits:?}");
    let waits = theirs.poll(&mut host, &lapsing);
    assert!(waits.is_pending(), "{waits:?}");

    let trapped = snapshot(&mut host, &frail).unwrap_err();
    assert!(
        matches!(&trapped, Failure::Disconnected(why) if why.contains("unreachable")),
        "{trapped:?}"
    );
    assert!(snapshot(&mut host, &steady).is_ok());

    gate.revoke();
    let lapsed = theirs.until_ready(&mut host, &lapsing);
    assert!(matches!(lapsed, Err(Failure::Revoked)), "{lapsed:?}");

    bell.ring(5, 9);
    let notice = ours.until_ready(&mut host, &steady).unwrap();
    assert_eq!((notice.epoch, notice.revision), (5, 9));
    assert!(
        host.open(Some("frail"), open_request()).is_ok(),
        "a trapped guest is started again for the next session"
    );
}
