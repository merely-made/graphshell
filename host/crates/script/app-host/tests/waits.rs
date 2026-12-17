// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Waiting for a notice through a relay component: `wait-notice` is a WIT async function on
//! both its sides (wasm components D1, W4). Nothing polls, the session's other calls go on,
//! and a lapse ends the wait.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use app_host::projection::{ProjectionGuest, Terms};
use app_host::{Watchdog, guarded_engine, watchdog};
use chirograph::{
    CapabilityProfile, PresentationCapability, ProjectionSession, ProtocolVersion, SessionOpen,
    SessionOpened,
};
use graphshell_endpoint::values::{Convert, projections as w};
use graphshell_endpoint::wit::testkit::{Bell, CountdownGate, FixtureEndpoint};
use graphshell_endpoint::wit::{Failure, SessionCalls, SessionGate, WitServer};
use sceno::{Arrangement, Score, Spiral};
use wasmtime::component::ResourceAny;

/// Admits as the fixture does, until it is revoked from outside.
#[derive(Clone)]
struct Revocable(Arc<Mutex<(CountdownGate, bool, Option<Waker>)>>);

impl Revocable {
    fn new() -> Self {
        Self(Arc::new(Mutex::new((
            CountdownGate::new(usize::MAX),
            false,
            None,
        ))))
    }
    fn revoke(&self) {
        let mut gate = self.0.lock().unwrap();
        gate.1 = true;
        if let Some(waker) = gate.2.take() {
            waker.wake();
        }
    }
}

impl SessionGate for Revocable {
    fn open(&mut self, open: SessionOpen) -> Result<(ProjectionSession, SessionOpened), Failure> {
        self.0.lock().unwrap().0.open(open)
    }
    fn recheck(&mut self, _: &ProjectionSession) -> Result<(), Failure> {
        if self.0.lock().unwrap().1 {
            Err(Failure::Revoked)
        } else {
            Ok(())
        }
    }
    fn wake_on_lapse(&mut self, _: &ProjectionSession, waker: &Waker) -> bool {
        let mut gate = self.0.lock().unwrap();
        gate.2 = Some(waker.clone());
        if gate.1 {
            waker.wake_by_ref();
        }
        true
    }
}

/// Counts its wakeups.
#[derive(Default)]
struct Woken(AtomicUsize);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

struct Rig {
    guest: ProjectionGuest,
    bell: Bell,
    gate: Revocable,
    woken: Arc<Woken>,
    _dog: Watchdog,
}

impl Rig {
    fn new() -> Self {
        let path = std::env::var_os("APP_HOST_RELAY_GUEST_WASM").map_or_else(
            || PathBuf::from("guest-relay/target/wasm32-wasip2/release/relay_guest.wasm"),
            PathBuf::from,
        );
        let (bell, gate) = (Bell::default(), Revocable::new());
        let mut provider = WitServer::new(FixtureEndpoint::belled(bell.clone()), gate.clone());
        // A wait that needed the timer would not end within this test.
        provider.notice_poll = Duration::from_secs(3600);
        let engine = guarded_engine().unwrap();
        let dog = watchdog(&engine);
        let mut terms = Terms::default();
        // This host is unoptimized.
        terms.budget.epoch_deadline_ticks = 12_000;
        let bytes = std::fs::read(path).expect("the relay component is built");
        let guest =
            ProjectionGuest::attach(&engine, &bytes, Some(Box::new(provider)), terms).unwrap();
        Self {
            guest,
            bell,
            gate,
            woken: Arc::default(),
            _dog: dog,
        }
    }

    fn open(&mut self) -> ResourceAny {
        let open = SessionOpen {
            version: ProtocolVersion::V1,
            capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
        };
        self.guest.open(open.convert().unwrap()).unwrap().0
    }

    fn snapshot(&mut self, session: &ResourceAny) -> Result<w::Envelope, Failure> {
        let ask = w::ProjectionAsk {
            version: ProtocolVersion::V1.convert().unwrap(),
            score: Score::new(Arrangement::Spiral(Spiral::default()))
                .convert()
                .unwrap(),
        };
        self.guest.snapshot(session, ask)
    }

    fn poll(&mut self, session: &ResourceAny) -> Poll<Option<Result<w::Notice, Failure>>> {
        let waker = Waker::from(self.woken.clone());
        self.guest
            .poll_wait(session, &mut Context::from_waker(&waker))
    }

    /// Poll as an executor would, only when woken.
    fn until_ready(&mut self, session: &ResourceAny) -> Result<w::Notice, Failure> {
        for _ in 0..400 {
            if self.woken.0.swap(0, Ordering::SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(25));
                continue;
            }
            if let Poll::Ready(answer) = self.poll(session) {
                return answer.expect("a guest can wake its host");
            }
        }
        panic!("never woken");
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
