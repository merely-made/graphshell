// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A guest that hosts a guest (hosting relay P4): the relay component
//! imports a projection session, served here by the native `WitServer`, and
//! exports it again through graphshell-endpoint's `Relay`. The call script
//! run against its export through `WitCarrier` matches the native
//! transcript.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app_host::projection::{ProjectionGuest, Terms};
use app_host::{guarded_engine, watchdog};
use chirograph::{CapabilityProfile, PresentationCapability, ProtocolVersion, SessionOpen};
use graphshell_endpoint::values::Convert;
use graphshell_endpoint::wit::testkit::{
    CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint, assert_outcomes, run,
};
use graphshell_endpoint::wit::{
    Calls, Failure, MAX_FRAME, SessionCalls, WitCarrier, WitServer, serve,
};

fn relay_component() -> PathBuf {
    if let Some(path) = std::env::var_os("APP_HOST_RELAY_GUEST_WASM") {
        return PathBuf::from(path);
    }
    let path = PathBuf::from("guest-relay/target/wasm32-wasip2/release/relay_guest.wasm");
    assert!(
        path.exists(),
        "relay component missing at {}. Build it with:\n  \
         cd crates/script/app-host/guest-relay && cargo build --target wasm32-wasip2 --release",
        path.display()
    );
    path
}

#[test]
fn a_guest_hosting_a_guest_matches_the_native_transcript() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let native = std::thread::spawn(move || {
        let mut s = WitServer::new(
            FixtureEndpoint::default(),
            CountdownGate::new(CALLS_BEFORE_REVOCATION),
        );
        serve(&mut s, end).unwrap();
    });
    let reference = run(&mut WitCarrier::new(Calls::new(client)));
    native.join().unwrap();
    assert_outcomes(&reference);

    // The provider behind the relay never revokes: the relay's own door does, after the
    // script's allowance.
    let provider = WitServer::new(FixtureEndpoint::default(), CountdownGate::new(usize::MAX));
    let engine = guarded_engine().unwrap();
    let _dog = watchdog(&engine);
    let bytes = std::fs::read(relay_component()).unwrap();
    let mut terms = Terms::default();
    // This host is unoptimized.
    terms.budget.epoch_deadline_ticks = 12_000;
    let guest = ProjectionGuest::attach(&engine, &bytes, Some(Box::new(provider)), terms).unwrap();
    let mut carrier = WitCarrier::new(guest);
    let transcript = run(&mut carrier);
    assert_eq!(transcript, reference);
}

#[test]
fn a_relay_with_nothing_mounted_does_not_start() {
    let engine = guarded_engine().unwrap();
    let bytes = std::fs::read(relay_component()).unwrap();
    let error = ProjectionGuest::attach(&engine, &bytes, None, Terms::default())
        .err()
        .expect("refused");
    assert!(
        format!("{error:?}").contains("projection-session"),
        "{error:?}"
    );
}

/// The wait may outlast the budget's deadline, and the host still ends it.
#[test]
fn a_quiet_notice_wait_ends_at_its_own_limit() {
    let provider = WitServer::new(FixtureEndpoint::default(), CountdownGate::new(usize::MAX));
    let engine = guarded_engine().unwrap();
    let _dog = watchdog(&engine);
    let bytes = std::fs::read(relay_component()).unwrap();
    let mut terms = Terms {
        notice_wait: Duration::from_secs(3),
        ..Terms::default()
    };
    terms.budget.epoch_deadline_ticks = 12_000;
    let mut guest =
        ProjectionGuest::attach(&engine, &bytes, Some(Box::new(provider)), terms).unwrap();
    let open = SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
    };
    let (session, _) = guest.open(None, open.convert().unwrap()).unwrap();
    let started = Instant::now();
    let Err(Failure::Disconnected(why)) = guest.wait_notice(&session) else {
        panic!("a quiet session has no notice");
    };
    assert!(
        why.contains("still waiting") || why.contains("interrupt"),
        "{why}"
    );
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(2_900),
        "cut off early, at {waited:?}"
    );
    assert!(waited < Duration::from_secs(30), "{waited:?}");
}
