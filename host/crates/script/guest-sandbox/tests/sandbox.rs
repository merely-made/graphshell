use std::time::{Duration, Instant};

use guest_sandbox::wasmtime::component::{
    Component, ComponentNamedList, Instance, Lift, Linker, Lower,
};
use guest_sandbox::{Budget, Floor, GuestStore, guarded_engine, watchdog};

struct Run {
    store: GuestStore<()>,
    instance: Instance,
}

fn start(wat: &str, floor: Floor, budget: Budget) -> wasmtime::Result<Run> {
    let engine = guarded_engine()?;
    let component = Component::new(&engine, wat)?;
    let mut linker = Linker::new(&engine);
    guest_sandbox::link_wasi(&mut linker, floor)?;
    guest_sandbox::link_log(&mut linker)?;
    guest_sandbox::link_caps(&mut linker)?;
    let mut store = GuestStore::new(&engine, floor, budget, vec![], ())?;
    let instance = store.run(|store| linker.instantiate_async(store, &component))?;
    Ok(Run { store, instance })
}

impl Run {
    fn call<P, R>(&mut self, name: &str, params: P) -> wasmtime::Result<R>
    where
        P: ComponentNamedList + Lower + Send + Sync + 'static,
        R: ComponentNamedList + Lift + Send + Sync + 'static,
    {
        let _dog = watchdog(self.store.engine());
        let func = self
            .instance
            .get_typed_func::<P, R>(self.store.armed(), name)?;
        self.store.run(|store| func.call_async(store, params))
    }
}

const READER: &str = r#"(component
  (import "wasi:clocks/monotonic-clock@0.2.0" (instance $clock
    (export "now" (func (result u64)))))
  (import "wasi:random/insecure@0.2.0" (instance $random
    (export "get-insecure-random-u64" (func (result u64)))))
  (import "wasi:random/insecure-seed@0.2.0" (instance $seed
    (export "insecure-seed" (func (result (tuple u64 u64))))))
  (core module $mem (memory (export "mem") 1))
  (core instance $mem (instantiate $mem))
  (core func $now (canon lower (func $clock "now")))
  (core func $get (canon lower (func $random "get-insecure-random-u64")))
  (core func $seed (canon lower (func $seed "insecure-seed") (memory (core memory $mem "mem"))))
  (core module $m
    (import "" "now" (func $now (result i64)))
    (import "" "get" (func $get (result i64)))
    (import "" "seed" (func $seed (param i32)))
    (func (export "now") (result i64) call $now)
    (func (export "seed") (result i32) i32.const 0 call $seed i32.const 0)
    (func (export "random") (result i64) call $get))
  (core instance $i (instantiate $m (with "" (instance
    (export "now" (func $now)) (export "get" (func $get)) (export "seed" (func $seed))))))
  (func (export "now") (result u64) (canon lift (core func $i "now")))
  (func (export "seed") (result (tuple u64 u64))
    (canon lift (core func $i "seed") (memory (core memory $mem "mem"))))
  (func (export "random") (result u64) (canon lift (core func $i "random"))))"#;

const SECURE_READER: &str = r#"(component
  (import "wasi:random/random@0.2.0" (instance $random
    (export "get-random-u64" (func (result u64)))))
  (core func $get (canon lower (func $random "get-random-u64")))
  (core module $m
    (import "" "get" (func $get (result i64)))
    (func (export "random") (result i64) call $get))
  (core instance $i (instantiate $m (with "" (instance (export "get" (func $get))))))
  (func (export "random") (result u64) (canon lift (core func $i "random"))))"#;

const SLEEPER: &str = r#"(component
  (import "wasi:io/poll@0.2.0" (instance $poll
    (export "pollable" (type $p (sub resource)))
    (export "[method]pollable.block" (func (param "self" (borrow $p))))))
  (alias export $poll "pollable" (type $pollable))
  (import "wasi:clocks/monotonic-clock@0.2.0" (instance $clock
    (alias outer 1 $pollable (type $outer))
    (export "pollable" (type $q (eq $outer)))
    (export "subscribe-duration" (func (param "when" u64) (result (own $q))))))
  (core func $sub (canon lower (func $clock "subscribe-duration")))
  (core func $block (canon lower (func $poll "[method]pollable.block")))
  (core module $m
    (import "" "sub" (func $sub (param i64) (result i32)))
    (import "" "block" (func $block (param i32)))
    (func (export "sleep") (param i64) (call $block (call $sub (local.get 0))))
    (func (export "hoard") (param i64)
      (loop $again
        (drop (call $sub (i64.const 0)))
        (local.set 0 (i64.sub (local.get 0) (i64.const 1)))
        (br_if $again (i64.ne (local.get 0) (i64.const 0))))))
  (core instance $i (instantiate $m (with "" (instance
    (export "sub" (func $sub)) (export "block" (func $block))))))
  (func (export "sleep") (param "nanos" u64) (canon lift (core func $i "sleep")))
  (func (export "hoard") (param "timers" u64) (canon lift (core func $i "hoard"))))"#;

const SHOUTER: &str = r#"(component
  (import "mere:script/log@0.1.0" (instance $log
    (export "log" (func (param "message" string)))))
  (core module $mem (memory (export "mem") 1))
  (core instance $mem (instantiate $mem))
  (core func $line (canon lower (func $log "log") (memory (core memory $mem "mem"))))
  (core module $m
    (import "" "line" (func $line (param i32 i32)))
    (func (export "shout") (param i64)
      (loop $again
        (call $line (i32.const 0) (i32.const 2000))
        (local.set 0 (i64.sub (local.get 0) (i64.const 1)))
        (br_if $again (i64.ne (local.get 0) (i64.const 0)))))
    (func (export "burn") (param i64)
      (loop $again
        (local.set 0 (i64.sub (local.get 0) (i64.const 1)))
        (br_if $again (i64.ne (local.get 0) (i64.const 0))))))
  (core instance $i (instantiate $m (with "" (instance (export "line" (func $line))))))
  (func (export "shout") (param "n" u64) (canon lift (core func $i "shout")))
  (func (export "burn") (param "n" u64) (canon lift (core func $i "burn"))))"#;

#[test]
fn a_pure_guest_reads_the_hosts_tick_and_seeded_randomness() {
    assert!(Floor::Pure.offers("wasi:random/insecure"));
    assert!(Floor::Pure.offers("wasi:random/insecure-seed"));
    let mut one = start(READER, Floor::Pure, Budget::pure()).unwrap();
    let mut two = start(READER, Floor::Pure, Budget::pure()).unwrap();
    assert_eq!(one.call::<(), (u64,)>("now", ()).unwrap().0, 0);
    one.store.set_tick(Duration::from_millis(16));
    assert_eq!(one.call::<(), (u64,)>("now", ()).unwrap().0, 16_000_000);

    let seed = |run: &mut Run| run.call::<(), ((u64, u64),)>("seed", ()).unwrap().0;
    let first = seed(&mut one);
    assert_eq!(first, seed(&mut two));
    let draw = |run: &mut Run| run.call::<(), (u64,)>("random", ()).unwrap().0;
    let (a, b) = (draw(&mut one), draw(&mut one));
    assert_ne!(a, b, "a sequence, not a constant");
    assert_eq!(first, seed(&mut one));
    assert_eq!(
        (a, b),
        (draw(&mut two), draw(&mut two)),
        "the same on every instance"
    );

    one.store.set_seed(7);
    two.store.set_seed(7);
    assert_ne!(first, seed(&mut one));
    assert_eq!(seed(&mut one), seed(&mut two));
    let seeded = draw(&mut one);
    assert_eq!(seeded, draw(&mut two));
    assert_ne!(seeded, a, "another activation draws its own");
}

#[test]
fn a_pure_guest_cannot_import_secure_random() {
    assert!(!Floor::Pure.offers("wasi:random/random"));
    let error = start(SECURE_READER, Floor::Pure, Budget::pure())
        .err()
        .expect("refused");
    assert!(
        format!("{error:?}").contains("wasi:random/random"),
        "{error:?}"
    );
}

#[test]
fn an_interactive_guest_reads_real_time_and_randomness() {
    let mut clock = start(READER, Floor::Interactive, Budget::interactive()).unwrap();
    let before = clock.call::<(), (u64,)>("now", ()).unwrap().0;
    std::thread::sleep(Duration::from_millis(2));
    assert!(clock.call::<(), (u64,)>("now", ()).unwrap().0 > before);
    assert!(Floor::Interactive.offers("wasi:random/random"));
    let mut one = start(SECURE_READER, Floor::Interactive, Budget::interactive()).unwrap();
    let mut two = start(SECURE_READER, Floor::Interactive, Budget::interactive()).unwrap();
    let draw = |run: &mut Run| run.call::<(), (u64,)>("random", ()).unwrap().0;
    assert_ne!(draw(&mut one), draw(&mut two));
}

#[test]
fn a_sleep_works_within_the_deadline_and_is_cut_off_past_it() {
    let mut guest = start(SLEEPER, Floor::Interactive, Budget::interactive()).unwrap();
    let millis = |n: u64| (n * 1_000_000,);
    guest.call::<_, ()>("sleep", millis(20)).unwrap();

    let started = Instant::now();
    let error = guest.call::<_, ()>("sleep", millis(60_000)).unwrap_err();
    assert!(error.to_string().contains("still waiting"), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_pure_guest_cannot_wait() {
    let mut guest = start(SLEEPER, Floor::Pure, Budget::pure()).unwrap();
    let error = guest.call::<_, ()>("sleep", (1u64,)).unwrap_err();
    assert!(format!("{error:?}").contains("cannot wait"), "{error:?}");
}

#[test]
fn a_flood_of_logs_is_kept_to_the_budget() {
    let budget = Budget {
        log_lines: 5,
        log_chars: 10,
        ..Budget::pure()
    };
    let mut guest = start(SHOUTER, Floor::Pure, budget).unwrap();
    guest.call::<_, ()>("shout", (1_000u64,)).unwrap();
    assert_eq!(guest.store.logs().len(), 5);
    assert!(
        guest
            .store
            .logs()
            .iter()
            .all(|line| line.chars().count() == 10)
    );
}

#[test]
fn a_call_hands_over_no_more_than_the_budget() {
    let budget = Budget {
        transfer_bytes: 3_000,
        ..Budget::pure()
    };
    let mut run = start(SHOUTER, Floor::Pure, budget).unwrap();
    run.call::<_, ()>("shout", (3u64,)).unwrap();
    let budget = Budget {
        transfer_bytes: 1_000,
        ..Budget::pure()
    };
    let mut run = start(SHOUTER, Floor::Pure, budget).unwrap();
    let error = run.call::<_, ()>("shout", (1u64,)).unwrap_err();
    assert!(format!("{error:?}").contains("too much data"), "{error:?}");
}

#[test]
fn a_guest_holds_no_more_handles_than_the_budget() {
    let budget = Budget {
        handles: 16,
        ..Budget::interactive()
    };
    let mut guest = start(SLEEPER, Floor::Interactive, budget).unwrap();
    guest.call::<_, ()>("hoard", (4u64,)).unwrap();
    let error = guest.call::<_, ()>("hoard", (100u64,)).unwrap_err();
    assert!(format!("{error:?}").contains("resource table"), "{error:?}");
}

#[test]
fn every_call_gets_a_full_tank_and_a_fresh_deadline() {
    let budget = Budget {
        fuel: 1_000_000,
        epoch_deadline_ticks: 200,
        ..Budget::pure()
    };
    let mut guest = start(SHOUTER, Floor::Pure, budget).unwrap();
    for _ in 0..5 {
        guest.call::<_, ()>("burn", (100_000u64,)).unwrap();
        assert!(
            guest.store.fuel_used() > 250_000,
            "five of these overrun one tank"
        );
        std::thread::sleep(Duration::from_millis(300));
    }
    let error = guest.call::<_, ()>("burn", (10_000_000u64,)).unwrap_err();
    assert!(format!("{error:?}").contains("fuel"), "{error:?}");
}

#[test]
fn two_memories_share_one_cap() {
    let wat = r#"(component
      (core module $m (memory 600))
      (core instance (instantiate $m))
      (core instance (instantiate $m)))"#;
    assert!(start(wat, Floor::Pure, Budget::pure()).is_err());
    let room = Budget {
        mem_bytes: 128 * 1024 * 1024,
        ..Budget::pure()
    };
    start(wat, Floor::Pure, room).unwrap();
}

#[test]
fn no_floor_has_sockets() {
    let wat = r#"(component (import "wasi:sockets/tcp@0.2.0" (instance
      (export "probe" (func)))))"#;
    for floor in [Floor::Pure, Floor::Interactive] {
        assert!(!floor.offers("wasi:sockets/tcp"));
        let error = start(wat, floor, Budget::pure()).err().expect("refused");
        assert!(
            format!("{error:?}").contains("wasi:sockets/tcp"),
            "{error:?}"
        );
    }
}
