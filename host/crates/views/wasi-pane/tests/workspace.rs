use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use graphshell_wasi_pane::{Budget, Close, ClosePolicy, Exit, Inputs, Pane, Workspace};

fn write(path: &Path, body: &str) {
    std::fs::write(
        path,
        wat::parse_str(format!(
            r#"(component
      (core module $m (func (export "run") (result i32) {body}))
      (core instance $i (instantiate $m))
      (func $run (result (result)) (canon lift (core func $i "run")))
      (instance $cmd (export "run" (func $run)))
      (export "wasi:cli/run@0.2.0" (instance $cmd)))"#
        ))
        .unwrap(),
    )
    .unwrap();
}

fn settle(pane: &mut Pane, until: impl Fn(&Pane) -> bool) {
    let start = Instant::now();
    while !until(pane) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{}",
            pane.notice()
        );
        pane.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn idle(pane: &mut Pane) {
    settle(pane, |p| !p.busy());
}

#[test]
fn a_path_is_not_consent_and_the_worker_cannot_launch_on_its_own() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("current.wasm");
    write(&path, "i32.const 0");
    let checks = Rc::new(Cell::new(0));
    let observed = checks.clone();
    let host = Workspace::new(
        Budget::interactive(),
        move |_, _| {
            observed.set(observed.get() + 1);
            true
        },
        |_| true,
    );
    let mut pane = host.open(path.clone(), Inputs::default());
    idle(&mut pane);
    let key = pane.binding().unwrap();
    assert!(host.runs().is_empty());
    write(&path, "i32.const 1");
    pane.run();
    idle(&mut pane);
    assert!(pane.notice().contains("inspect again"), "{}", pane.notice());
    assert_ne!(pane.binding(), Some(key));
    assert!(host.runs().is_empty());
    let mut saved = host.launch_saved(path.clone(), Inputs::default(), key);
    idle(&mut saved);
    assert_eq!(checks.get(), 0);
    assert!(saved.notice().contains("inspect again"));
    let mut abandoned =
        host.launch_saved(path.clone(), Inputs::default(), saved.binding().unwrap());
    assert_eq!(abandoned.close(ClosePolicy::Ask), Close::Closed);
    assert!(!abandoned.poll());
    let mut revoked = host.launch_saved(path, Inputs::default(), saved.binding().unwrap());
    revoked.stop();
    assert!(!revoked.poll());
    assert!(host.runs().is_empty());
    assert_eq!(checks.get(), 0);
    saved.run();
    idle(&mut saved);
    assert_eq!(saved.exit(), Some(&Exit::Code(1)));
    assert_eq!(checks.get(), 1);
}

#[test]
fn a_saved_activation_rechecks_the_host_at_dispatch() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("command.wasm");
    write(&path, "i32.const 0");
    let play = Rc::new(Cell::new(true));
    let allowed = play.clone();
    let host = Workspace::new(Budget::interactive(), move |_, _| allowed.get(), |_| true);
    let mut first = host.open(path.clone(), Inputs::default());
    idle(&mut first);
    let key = first.binding().unwrap();
    let mut saved = host.launch_saved(path.clone(), Inputs::default(), key);
    play.set(false);
    idle(&mut saved);
    assert!(host.runs().is_empty());
    assert!(saved.notice().contains("denied"));
    play.set(true);
    let mut next = host.launch_saved(path, Inputs::default(), key);
    idle(&mut next);
    let id = next.run_id().unwrap();
    assert_eq!(next.exit(), Some(&Exit::Code(0)));
    assert_eq!(next.close(ClosePolicy::Ask), Close::Closed);
    let mut restored = host.attach(id).unwrap();
    idle(&mut restored);
    restored.run();
    assert_eq!(restored.run_id(), Some(id));
    assert_eq!(host.runs(), vec![id]);
    assert!(
        Workspace::new(Budget::interactive(), |_, _| true, |_| true)
            .attach(id)
            .is_none()
    );
}

#[test]
fn closing_a_view_does_not_repeat_or_stop_another_views_work() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("loop.wasm");
    write(&path, "(loop br 0) unreachable");
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 4000;
    let host = Workspace::new(budget, |_, _| true, |_| true);
    let mut pane = host.open(path, Inputs::default());
    idle(&mut pane);
    pane.run();
    settle(&mut pane, |p| p.run_id().is_some());
    let run = pane.run_id().unwrap();
    assert_eq!(pane.close(ClosePolicy::Ask), Close::Choose);
    let mut second = host.attach(run).unwrap();
    assert_eq!(pane.close(ClosePolicy::Stop), Close::Closed);
    assert_eq!(second.close(ClosePolicy::KeepLocal), Close::Closed);
    let mut again = host.attach(run).unwrap();
    assert!(again.busy());
    again.stop();
    idle(&mut again);
    assert_eq!(again.exit(), Some(&Exit::Cancelled));
    drop(again);
    assert!(host.forget(run));
    assert!(host.attach(run).is_none());
}

#[test]
fn an_unavailable_source_explains_why_without_becoming_runnable() {
    let temp = tempfile::tempdir().unwrap();
    let host = Workspace::new(Budget::interactive(), |_, _| true, |_| true);
    let path = temp.path().join("library.wasm");
    std::fs::write(&path, wat::parse_str("(component)").unwrap()).unwrap();
    let mut pane = host.open(path.clone(), Inputs::default());
    idle(&mut pane);
    assert!(pane.report().unwrap().unavailable.is_some());
    assert!(pane.binding().is_none());
    pane.run();
    assert!(!pane.busy());
    std::fs::remove_file(&path).unwrap();
    let mut missing = host.open(path, Inputs::default());
    idle(&mut missing);
    assert!(missing.report().is_none());
    assert!(!missing.notice().is_empty());
    assert!(host.runs().is_empty());
}
