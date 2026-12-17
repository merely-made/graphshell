// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection session to a component (capability door C0, D18): the
//! guest runs the shared call script through its imports, served by the same
//! `WitServer` a native channel uses, and its transcript is the native one.
//! Values cross Wasmtime unchanged.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use app_host::projection::{Imports, link};
use app_host::{Budget, guarded_engine, watchdog};
use chirograph::{ProjectionSession, SessionOpen, SessionOpened};
use graphshell_endpoint::wit::testkit::{
    CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint, assert_outcomes, run,
};
use graphshell_endpoint::wit::{self, Calls, MAX_FRAME, SessionGate, WitCarrier, WitServer, serve};
use guest_sandbox::{Floor, GuestStore};
use wasmtime::Engine;
use wasmtime::component::{Component, Linker};

wasmtime::component::bindgen!({
    path: ["../wit", "guest-projection/wit"],
    world: "mere:projection-test/projection-consumer",
    exports: { default: async },
    with: {
        "mere:script/projection-session": app_host::projection::session,
        "mere:script/projections": app_host::projection::projections,
        "mere:script/scores": app_host::projection::scores,
        "mere:script/scenes": app_host::projection::scenes,
    },
});

use app_host::projection::session as ps;

type Server = WitServer<FixtureEndpoint, CountdownGate>;

fn server() -> Server {
    WitServer::new(
        FixtureEndpoint::default(),
        CountdownGate::new(CALLS_BEFORE_REVOCATION),
    )
}

fn guest_component() -> PathBuf {
    if let Some(path) = std::env::var_os("APP_HOST_PROJECTION_GUEST_WASM") {
        return PathBuf::from(path);
    }
    let path = PathBuf::from("guest-projection/target/wasm32-wasip2/release/projection_guest.wasm");
    assert!(
        path.exists(),
        "guest component missing at {}. Build it with:\n  \
         cd crates/script/app-host/guest-projection && cargo build --target wasm32-wasip2 --release",
        path.display()
    );
    path
}

/// The fixture's gate, readable after the guest has used it.
#[derive(Clone)]
struct Watched(Arc<Mutex<CountdownGate>>);

impl SessionGate for Watched {
    fn open(
        &mut self,
        open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), wit::Failure> {
        self.0.lock().unwrap().open(open)
    }
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), wit::Failure> {
        self.0.lock().unwrap().recheck(session)
    }
    fn wake_on_lapse(&mut self, session: &ProjectionSession, waker: &std::task::Waker) -> bool {
        self.0.lock().unwrap().wake_on_lapse(session, waker)
    }
    fn closed(&mut self, session: &ProjectionSession) {
        self.0.lock().unwrap().closed(session);
    }
}

struct Guest {
    store: GuestStore<Imports>,
    bindings: ProjectionConsumer,
    gate: Watched,
}

fn load_on(engine: &Engine, component: &Component) -> Guest {
    let gate = Watched(Arc::new(Mutex::new(CountdownGate::new(
        CALLS_BEFORE_REVOCATION,
    ))));
    let server = WitServer::new(FixtureEndpoint::default(), gate.clone());
    let imports = Imports::new(Box::new(server));
    let mut linker = Linker::new(engine);
    guest_sandbox::link_wasi(&mut linker, Floor::Interactive).unwrap();
    link(&mut linker).unwrap();
    // The script's payloads are large and this host is unoptimized.
    let budget = Budget {
        epoch_deadline_ticks: 12_000,
        ..Budget::interactive()
    };
    let mut store =
        GuestStore::new(engine, Floor::Interactive, budget, Vec::new(), imports).unwrap();
    let bindings = store
        .run(|store| ProjectionConsumer::instantiate_async(store, component, &linker))
        .unwrap();
    Guest {
        store,
        bindings,
        gate,
    }
}

async fn run_script(
    bindings: &ProjectionConsumer,
    store: &mut wasmtime::Store<guest_sandbox::Guest<Imports>>,
) -> wasmtime::Result<Vec<(String, String)>> {
    store
        .run_concurrent(async |accessor| bindings.call_run(accessor).await)
        .await?
}

fn load(engine: &Engine) -> Guest {
    load_on(
        engine,
        &Component::from_file(engine, guest_component()).expect("guest loads"),
    )
}

#[test]
fn the_guest_matches_the_native_transcript() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let native = std::thread::spawn(move || {
        let mut s = server();
        serve(&mut s, end).unwrap();
    });
    let reference = run(&mut WitCarrier::new(Calls::new(client)));
    native.join().unwrap();
    assert_outcomes(&reference);

    let engine = guarded_engine().unwrap();
    let _dog = watchdog(&engine);
    let mut guest = load(&engine);
    let bindings = &guest.bindings;
    let transcript = guest
        .store
        .run(|store| run_script(bindings, store))
        .unwrap();
    assert_eq!(transcript, reference);
    // The guest's Close dropped its resource, which reached the server.
    assert_eq!(guest.gate.0.lock().unwrap().closed.len(), 1);
}

#[test]
fn values_cross_wasmtime_unchanged() {
    let engine = guarded_engine().unwrap();
    let _dog = watchdog(&engine);
    let Guest {
        mut store,
        bindings,
        ..
    } = load(&engine);
    let failures = [
        ps::Failure::Revoked,
        ps::Failure::Expired,
        ps::Failure::TooLarge(u64::MAX),
        ps::Failure::Refused("ä — ✓".into()),
        ps::Failure::Malformed("x".repeat(200)),
        ps::Failure::Disconnected("guest gone".into()),
    ];
    for f in failures {
        let back = store
            .run(|store| bindings.call_echo_failure(store, &f))
            .unwrap();
        assert_eq!(format!("{back:?}"), format!("{f:?}"));
    }
    let notices = [
        None,
        Some(ps::Notice {
            epoch: u64::MAX,
            revision: 1 << 35,
        }),
    ];
    for n in notices {
        let back = store
            .run(|store| bindings.call_echo_notice(store, n))
            .unwrap();
        assert_eq!(
            back.map(|n| (n.epoch, n.revision)),
            n.map(|n| (n.epoch, n.revision))
        );
    }
}

/// A reading for the guest runtime plan, not a check: which backend ran, and how long compiling,
/// instantiating and one run of the script take. Run it with `--ignored --nocapture`.
#[test]
#[ignore = "a timing reading for the guest runtime plan"]
fn timing_of_compile_instantiate_and_run() {
    use std::time::Instant;

    const ROUNDS: usize = 15;

    fn median_ms(mut samples: Vec<f64>) -> f64 {
        samples.sort_by(f64::total_cmp);
        samples[samples.len() / 2]
    }

    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let native = std::thread::spawn(move || {
        let mut s = server();
        serve(&mut s, end).unwrap();
    });
    let reference = run(&mut WitCarrier::new(Calls::new(client)));
    native.join().unwrap();

    let (mut compile, mut instantiate, mut call) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..ROUNDS {
        let engine = guarded_engine().unwrap();
        let _dog = watchdog(&engine);
        let started = Instant::now();
        let component = Component::from_file(&engine, guest_component()).expect("guest loads");
        compile.push(started.elapsed().as_secs_f64() * 1e3);

        let started = Instant::now();
        let mut guest = load_on(&engine, &component);
        instantiate.push(started.elapsed().as_secs_f64() * 1e3);

        let started = Instant::now();
        let bindings = &guest.bindings;
        let transcript = guest
            .store
            .run(|store| run_script(bindings, store))
            .unwrap();
        call.push(started.elapsed().as_secs_f64() * 1e3);
        // The run timed is the run the other test checks.
        assert_eq!(transcript, reference);
    }
    println!(
        "projection timing: backend={} rounds={ROUNDS} compile_ms={:.2} instantiate_ms={:.3} run_ms={:.3} (medians)",
        if Engine::new(&app_host::engine_config()).unwrap().is_pulley() {
            "pulley"
        } else {
            "compiler"
        },
        median_ms(compile),
        median_ms(instantiate),
        median_ms(call),
    );
}
