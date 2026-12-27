#[path = "../resident_harness/mod.rs"]
mod resident_harness;

use std::time::Duration;

use djinn_testkit::Bound;
use resident_harness::*;

const PASSPHRASE: &str = "djinn-device-directory-receipt";
const GRAPH: &str = "pairing-d1-receipt";
const POLL: Duration = Duration::from_secs(5);
const SLACK: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(120);

#[test]
#[ignore = "runs two real djinn residents that meet over mDNS on every interface; see the module note. Runs on the Linux host or an installed build (long-runs D1)"]
fn two_paired_residents_report_each_other_through_the_directory() {
    let run = begin(
        "pairing-d1",
        "two_paired_residents_report_each_other_through_the_directory",
    );
    println!("RECEIPT root {}", run.dir().display());
    let mut a = resident(&run, "a", "d1a", PASSPHRASE);
    let mut b = resident(&run, "b", "d1b", PASSPHRASE);

    configure(&a, "d1a", GRAPH);
    configure(&b, "d1b", GRAPH);
    let (a_node, a_root) = facts(&a);
    let (b_node, b_root) = facts(&b);
    pair(&a, &b_node, &b_root, "d1-b");
    pair(&b, &a_node, &a_root, "d1-a");
    println!("RECEIPT a {a_node}\nRECEIPT b {b_node}");

    a.start(&[]).unwrap();
    let a_ticket = ticket(&a.wait_ready(READY));
    let b_started = b.start(&["--sync-peer", &a_ticket]).unwrap();
    let b_ports = listening_ports(&b.wait_ready(READY));
    let (first, took) = run.wait_for("b connected in a's directory", PATIENCE, || {
        let device = sees(&a, &b_node)?;
        (device.connected && !active_direct_ports(&device).is_empty()).then_some(device)
    });
    println!(
        "RECEIPT connected after {:?} (b started {:?} ago); b listens on {b_ports:?}",
        took,
        b_started.elapsed()
    );
    assert_eq!(first.label, "d1-b");
    assert_eq!(first.root.as_deref(), Some(b_root.as_str()));
    assert!(first.pairing_id.is_some() && first.added_ms > 0);
    run.require(
        "a's live path to b is one of b's endpoints",
        Bound::State,
        &b_ports,
        active_direct_ports(&first),
        !active_direct_ports(&first).is_disjoint(&b_ports),
    );
    let (_, took) = run.wait_for("a connected in b's directory", PATIENCE, || {
        sees(&b, &a_node)?.connected.then_some(())
    });
    println!("RECEIPT b sees a connected after a further {took:?}");
    println!("RECEIPT human output from a:\n{}", human(&a));
    let (_, took) = run.wait_for("a's resident logging b connected", POLL + SLACK, || {
        let logged = std::fs::read_to_string(a.log_path()).ok()?;
        logged
            .contains(&format!("\"{b_node}\", true, true"))
            .then_some(())
    });
    println!("RECEIPT a's resident logged b connected {took:?} later");

    run.wait_for("hints saved on both sides", PATIENCE, || {
        let on_a = !hint_ports(&sees(&a, &b_node)?).is_empty();
        let on_b = !hint_ports(&sees(&b, &a_node)?).is_empty();
        (on_a && on_b).then_some(())
    });
    b.kill();
    let restarted = b.start(&[]).unwrap();
    let new_ports = listening_ports(&b.wait_ready(READY));
    let listening = restarted.elapsed();
    run.require(
        "b came back on new ports",
        Bound::State,
        &b_ports,
        &new_ports,
        new_ports.is_disjoint(&b_ports),
    );
    let (moved, path_took) = run.wait_for("b's new path in a's directory", PATIENCE, || {
        let device = sees(&a, &b_node)?;
        (device.connected && !active_direct_ports(&device).is_disjoint(&new_ports))
            .then_some(device)
    });
    let (hinted, hint_took) = run.wait_for("b's new hint in a's directory", PATIENCE, || {
        let device = sees(&a, &b_node)?;
        (!hint_ports(&device).is_disjoint(&new_ports)).then_some(device)
    });
    println!(
        "RECEIPT restart: b listening {listening:?} after spawn on {new_ports:?}; \
         new path {path_took:?} later; saved hint a further {hint_took:?}"
    );
    println!(
        "RECEIPT moved path {:?}\nRECEIPT moved hint {:?}",
        moved.path, hinted.hint
    );
    run.require(
        "the saved hint follows the live path within one poll",
        Bound::Relative,
        (POLL + SLACK).as_millis() as u64,
        hint_took.as_millis() as u64,
        hint_took <= POLL + SLACK,
    );

    b.kill();
    let (stopped, took) = run.wait_for("b disconnected in a's directory", PATIENCE, || {
        let device = sees(&a, &b_node)?;
        (!device.connected).then_some(device)
    });
    run.assertion(
        "a stopped peer reads not connected (after b's kill)",
        Bound::Relative,
        "about 10 to 18 s",
        took.as_millis() as u64,
        true,
    );
    println!("RECEIPT stopped: not connected after {took:?}; {stopped:?}");
    println!("RECEIPT human output from a:\n{}", human(&a));
    a.kill();
    run.finish();
}
