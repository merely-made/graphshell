#![cfg(feature = "desktop")]

use cambium_genet_winit_host::Harness;
use graphshell_wasi_pane::{Budget, Element, Exit, Inputs, Pane, Workspace, desktop};
use std::cell::Cell;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use taproot::Selector;
use wasi_host::{Network, Sockets};

type Window = Harness<Pane, desktop::Logic, Element>;

fn window(pane: Pane) -> Window {
    let mut host = Harness::with_hooks(desktop::init(pane), desktop::hooks());
    host.layout_at(810., 620.);
    host
}

fn wait_for(host: &mut Window, ready: impl Fn(&Pane) -> bool) {
    let start = Instant::now();
    while !ready(host.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(35),
            "{}",
            host.state().notice()
        );
        host.prepare_frame();
        std::thread::sleep(Duration::from_millis(8));
    }
    host.relayout();
}

fn click(host: &mut Window, name: &str) {
    assert!(
        host.click_on(&Selector::role("button").containing(name)),
        "missing {name}"
    );
}

#[test]
fn inspecting_saving_and_resizing_use_the_real_controls_without_running() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("guest.wasm");
    let bytes = wat::parse_str(
        r#"(component
        (core module $m (func (export "run") (result i32) i32.const 0))
        (core instance $i (instantiate $m))
        (func $run (result (result)) (canon lift (core func $i "run")))
        (instance $cmd (export "run" (func $run)))
        (export "wasi:cli/run@0.2.0" (instance $cmd)))"#,
    )
    .unwrap();
    std::fs::write(&path, bytes).unwrap();
    let saved = Rc::new(Cell::new(None));
    let seen = saved.clone();
    let host = Workspace::new(Budget::interactive(), |_, _| true, |_| true);
    host.set_save(move |_, key| {
        seen.set(Some(key));
        Ok(())
    });
    let mut h = window(host.open(path, Inputs::default()));
    wait_for(&mut h, |s| !s.busy());
    assert!(h.state().binding().is_some());
    click(&mut h, "Show interfaces");
    click(&mut h, "Hide interfaces");
    click(&mut h, "Save binding");
    assert_eq!(saved.get(), h.state().binding());
    h.layout_at(420., 600.);
    assert!(host.runs().is_empty());
    click(&mut h, "Run");
    wait_for(&mut h, |s| !s.busy());
    let id = h.state().run_id().unwrap();
    assert_eq!(h.state().exit(), Some(&Exit::Code(0)));
    h.layout_at(930., 490.);
    click(&mut h, "Show interfaces");
    assert_eq!(host.runs(), vec![id]);
    click(&mut h, "New run");
    wait_for(&mut h, |s| !s.busy());
    assert_ne!(h.state().run_id(), Some(id));
}

fn shows(host: &Window, text: &str) -> bool {
    host.with_surfaces(|surfaces| taproot::text_present(surfaces, text))
}

#[test]
fn a_call_is_made_once_for_each_run_however_often_it_is_viewed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("command.wasm");
    let built = std::process::Command::new("rustc")
        .args(["--edition=2021", "--target", "wasm32-wasip2", "-O"])
        .arg("../../script/wasi-host/tests/guests/command.rs")
        .arg("-o")
        .arg(&path)
        .status()
        .unwrap();
    assert!(built.success(), "install the wasm32-wasip2 rust-std target");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = listener.local_addr().unwrap().to_string();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    std::thread::spawn(move || {
        for mut caller in listener.incoming().flatten() {
            caller.read_exact(&mut [0; 4]).unwrap();
            counted.fetch_add(1, Ordering::SeqCst);
            caller.write_all(b"pong").unwrap();
        }
    });

    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 6000;
    let host = Workspace::new(budget, |_, _| true, |_| true);
    let inputs = Inputs {
        args: vec!["command".into(), "call".into(), to.clone()],
        network: Network {
            tcp: Sockets {
                remote: vec![to.parse().unwrap()],
                ..Sockets::default()
            },
            ..Network::default()
        },
        ..Inputs::default()
    };
    let mut h = window(host.open(path, inputs));
    wait_for(&mut h, |s| !s.busy());
    assert!(shows(&h, &format!("TCP calls to {to}")));
    click(&mut h, "Show interfaces");
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    click(&mut h, "Run");
    wait_for(&mut h, |s| s.exit().is_some());
    assert_eq!(h.state().exit(), Some(&Exit::Code(0)));
    let id = h.state().run_id().unwrap();
    let mut twin = window(host.attach(id).unwrap());
    wait_for(&mut twin, |s| s.exit().is_some());
    h.layout_at(420., 600.);
    click(&mut h, "Close view");
    click(&mut h, "Reattach to run");
    wait_for(&mut h, |s| s.exit().is_some());
    for view in [&h, &twin] {
        assert_eq!(view.state().run_id(), Some(id));
        assert_eq!(view.state().stdout().0, b"pong");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    click(&mut h, "New run");
    wait_for(&mut h, |s| s.exit().is_some() && s.run_id() != Some(id));
    assert_eq!(h.state().exit(), Some(&Exit::Code(0)));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(twin.state().run_id(), Some(id));
}

#[test]
#[ignore = "requires WASI_P3_CASES with upstream cli-stdout-flush.wasm"]
fn live_prompt_uses_the_focused_text_field_and_send_button() {
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 6000;
    let host = Workspace::new(budget, |_, _| true, |_| true);
    let path = std::path::PathBuf::from(std::env::var_os("WASI_P3_CASES").unwrap())
        .join("cli-stdout-flush.wasm");
    let mut h = window(host.open(
        path,
        Inputs {
            live_stdin: true,
            ..Inputs::default()
        },
    ));
    wait_for(&mut h, |s| !s.busy());
    click(&mut h, "Run");
    wait_for(&mut h, |s| s.stdout().0.starts_with(b"READY"));
    let id = h.state().run_id().unwrap();
    click(&mut h, "Close view");
    click(&mut h, "Keep running locally");
    assert_eq!(host.runs(), vec![id]);
    assert!(h.state().run_id().is_none());
    click(&mut h, "Reattach to run");
    wait_for(&mut h, |s| s.stdout().0.starts_with(b"READY"));
    assert_eq!(h.state().run_id(), Some(id));
    assert!(h.click_on(&Selector::role("textbox").containing("Standard input")));
    h.key_char("x");
    assert_eq!(h.state().field().text(), "x");
    click(&mut h, "Send line");
    wait_for(&mut h, |s| !s.busy());
    assert_eq!(h.state().exit(), Some(&Exit::Code(0)));
}
