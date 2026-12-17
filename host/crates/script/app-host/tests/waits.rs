// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Waiting for a notice through a relay component: `wait-notice` is a WIT async function on
//! both its sides (wasm components D1, W4). Nothing polls, the session's other calls go on,
//! and a lapse ends the wait.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::task::Poll;
use std::time::Duration;

use app_host::projection::ProjectionGuest;
use app_host::{Watchdog, guarded_engine, watchdog};
use common::{Revocable, Woken, open_request, relay_component, terms};
use graphshell_endpoint::values::projections as w;
use graphshell_endpoint::wit::testkit::{Bell, FixtureEndpoint};
use graphshell_endpoint::wit::{Failure, SessionCalls, WitServer};
use wasmtime::component::ResourceAny;

struct Rig {
    guest: ProjectionGuest,
    bell: Bell,
    gate: Revocable,
    woken: Arc<Woken>,
    _dog: Watchdog,
}

impl Rig {
    fn new() -> Self {
        let (bell, gate) = (Bell::default(), Revocable::new());
        let mut provider = WitServer::new(FixtureEndpoint::belled(bell.clone()), gate.clone());
        // A wait that needed the timer would not end within this test.
        provider.notice_poll = Duration::from_secs(3600);
        let engine = guarded_engine().unwrap();
        let dog = watchdog(&engine);
        let service = Some(Box::new(provider) as _);
        let guest = ProjectionGuest::attach(&engine, &relay_component(), service, terms()).unwrap();
        Self {
            guest,
            bell,
            gate,
            woken: Arc::default(),
            _dog: dog,
        }
    }

    fn open(&mut self) -> ResourceAny {
        self.guest.open(None, open_request()).unwrap().0
    }

    fn snapshot(&mut self, session: &ResourceAny) -> Result<w::Envelope, Failure> {
        common::snapshot(&mut self.guest, session)
    }

    fn poll(&mut self, session: &ResourceAny) -> Poll<Option<Result<w::Notice, Failure>>> {
        self.woken.poll(&mut self.guest, session)
    }

    fn until_ready(&mut self, session: &ResourceAny) -> Result<w::Notice, Failure> {
        self.woken.until_ready(&mut self.guest, session)
    }
}

#[test]
fn a_quiet_wait_wakes_nobody_until_the_bell_rings() {
    let mut rig = Rig::new();
    let session = rig.open();
    // Starting the wait may ask for a second look or two.
    for _ in 0..8 {
        rig.woken.0.store(0, Ordering::SeqCst);
        assert!(rig.poll(&session).is_pending());
    }
    rig.woken.0.store(0, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(rig.woken.0.load(Ordering::SeqCst), 0, "something polled");
    rig.bell.ring(5, 9);
    let notice = rig.until_ready(&session).unwrap();
    assert_eq!((notice.epoch, notice.revision), (5, 9));
}

#[test]
fn the_sessions_other_calls_go_on_during_a_wait() {
    let mut rig = Rig::new();
    let (session, other) = (rig.open(), rig.open());
    assert!(rig.poll(&session).is_pending());
    assert!(rig.snapshot(&session).is_ok());
    assert!(rig.snapshot(&other).is_ok());
    rig.bell.ring(5, 9);
    assert!(rig.until_ready(&session).is_ok());
    // And the next wait starts afresh, blocking this time.
    rig.bell.ring(5, 10);
    assert_eq!(rig.guest.wait_notice(&session).unwrap().revision, 10);
}

#[test]
fn a_lapse_ends_the_wait() {
    let mut rig = Rig::new();
    let session = rig.open();
    assert!(rig.poll(&session).is_pending());
    rig.gate.revoke();
    let ended = rig.until_ready(&session);
    assert!(matches!(ended, Err(Failure::Revoked)), "{ended:?}");
}

#[test]
fn a_session_closes_during_its_wait_and_the_guest_lives() {
    let mut rig = Rig::new();
    let (session, other) = (rig.open(), rig.open());
    assert!(rig.poll(&session).is_pending());
    rig.guest.close(session).unwrap();
    assert!(rig.snapshot(&other).is_ok());
    assert!(rig.poll(&other).is_pending());
    rig.bell.ring(6, 1);
    assert!(rig.until_ready(&other).is_ok());
}
