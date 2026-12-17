// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What the relay component's tests share: its bytes, a gate revoked from outside, and a
//! host that polls only when it is woken.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use app_host::projection::{ProjectionGuest, Terms};
use chirograph::{
    CapabilityProfile, PresentationCapability, ProjectionSession, ProtocolVersion, SessionOpen,
    SessionOpened,
};
use graphshell_endpoint::values::{Convert, projections as w};
use graphshell_endpoint::wit::testkit::CountdownGate;
use graphshell_endpoint::wit::{Failure, SessionCalls, SessionGate};
use sceno::{Arrangement, Score, Spiral};
use wasmtime::component::ResourceAny;

pub fn relay_component() -> Vec<u8> {
    let path = std::env::var_os("APP_HOST_RELAY_GUEST_WASM").map_or_else(
        || PathBuf::from("guest-relay/target/wasm32-wasip2/release/relay_guest.wasm"),
        PathBuf::from,
    );
    std::fs::read(path).expect("the relay component is built")
}

/// This host is unoptimized.
pub fn terms() -> Terms {
    let mut terms = Terms::default();
    terms.budget.epoch_deadline_ticks = 12_000;
    terms
}

pub fn open_request() -> w::SessionOpen {
    let open = SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
    };
    open.convert().unwrap()
}

pub fn snapshot(
    guest: &mut ProjectionGuest,
    session: &ResourceAny,
) -> Result<w::Envelope, Failure> {
    let score = Score::new(Arrangement::Spiral(Spiral::default()));
    let ask = w::ProjectionAsk {
        version: ProtocolVersion::V1.convert().unwrap(),
        score: score.convert().unwrap(),
    };
    guest.snapshot(session, ask)
}

/// Admits as the fixture does, until it is revoked from outside.
#[derive(Clone)]
pub struct Revocable(Arc<Mutex<(CountdownGate, bool, Option<Waker>)>>);

impl Revocable {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new((
            CountdownGate::new(usize::MAX),
            false,
            None,
        ))))
    }
    pub fn revoke(&self) {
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
    fn open_mount(
        &mut self,
        _: &str,
        open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), Failure> {
        self.open(open)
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
pub struct Woken(pub AtomicUsize);

impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Woken {
    pub fn poll(
        self: &Arc<Self>,
        guest: &mut ProjectionGuest,
        session: &ResourceAny,
    ) -> Poll<Option<Result<w::Notice, Failure>>> {
        let waker = Waker::from(self.clone());
        guest.poll_wait(session, &mut Context::from_waker(&waker))
    }

    /// Poll as an executor would, only when woken.
    pub fn until_ready(
        self: &Arc<Self>,
        guest: &mut ProjectionGuest,
        session: &ResourceAny,
    ) -> Result<w::Notice, Failure> {
        for _ in 0..400 {
            if self.0.swap(0, Ordering::SeqCst) == 0 {
                std::thread::sleep(Duration::from_millis(25));
                continue;
            }
            if let Poll::Ready(answer) = self.poll(guest, session) {
                return answer.expect("a guest can wake its host");
            }
        }
        panic!("never woken");
    }
}
