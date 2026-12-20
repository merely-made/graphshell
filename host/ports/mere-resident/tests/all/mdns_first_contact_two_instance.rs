#[path = "../resident_harness/mod.rs"]
mod resident_harness;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use mere_resident::settings::OwnerSettings;
use djinn_testkit::{Bound, Resident, Run};
use personae::ProfileId;
use resident_harness::*;

const PASSPHRASE: &str = "djinn-mdns-first-contact-receipt";
const GRAPH: &str = "pairing-d1b-receipt";
const PATIENCE: Duration = Duration::from_secs(90);

fn forget_hints(side: &Resident, profile: &str) -> usize {
    let path = mere_resident::settings::settings_path(&side.app_dir(), &ProfileId(profile.into()));
    let mut settings = OwnerSettings::load(&path).unwrap();
    let sync = settings.sync.as_mut().expect("sync is configured");
    let forgotten = sync
        .paired_devices
        .iter_mut()
        .filter_map(|device| device.last_endpoint.take())
        .count();
    settings.save(&path).unwrap();
    forgotten
}

fn contact(
    run: &Run,
    label: &str,
    (fresh, fresh_node, fresh_ports, spawned): (&Resident, &str, &BTreeSet<u16>, Instant),
    (other, other_node): (&Resident, &str),
) {
    let watching = Instant::now();
    let (_, took) = run.wait_for(&format!("{label}: contact"), PATIENCE, || {
        let mine = sees(fresh, other_node)?.connected;
        let theirs = sees(other, fresh_node)?;
        let on_new_path = !active_direct_ports(&theirs).is_disjoint(fresh_ports);
        (mine && theirs.connected && on_new_path).then_some(())
    });
    println!(
        "RECEIPT {label}: both connected {:?} after {} was spawned \
         (watched from {:?} after spawn, for {took:?}); {} listens on {fresh_ports:?}",
        spawned.elapsed(),
        fresh.name(),
        watching.duration_since(spawned),
        fresh.name()
    );
}

fn wait_for_hints(run: &Run, a: &Resident, a_node: &str, b: &Resident, b_node: &str) {
    let (_, took) = run.wait_for("hints saved on both sides", PATIENCE, || {
        let on_a = sees(a, b_node)?.hint.is_some();
        let on_b = sees(b, a_node)?.hint.is_some();
        (on_a && on_b).then_some(())
    });
    println!("RECEIPT hints saved on both sides after {took:?}");
}

fn restart_without_hints(
    run: &Run,
    side: &mut Resident,
    profile: &str,
) -> (BTreeSet<u16>, Instant) {
    side.kill();
    let forgotten = forget_hints(side, profile);
    run.require(
        &format!("{} held one saved hint", side.name()),
        Bound::State,
        1,
        forgotten,
        forgotten == 1,
    );
    let spawned = side.start(&[]).unwrap();
    let ports = listening_ports(&side.wait_ready(READY));
    println!(
        "RECEIPT {} restarted without its hint, listening {:?} after spawn",
        side.name(),
        spawned.elapsed()
    );
    (ports, spawned)
}

#[test]
#[ignore = "runs two real djinn residents that meet over mDNS on every interface; see the module note. Runs on the Linux host or an installed build (long-runs D1)"]
fn two_paired_residents_meet_by_mdns_alone_and_again_after_restarts() {
    let run = begin(
        "pairing-d1b",
        "two_paired_residents_meet_by_mdns_alone_and_again_after_restarts",
    );
    println!("RECEIPT root {}", run.dir().display());
    let mut a = resident(&run, "a", "d1ba", PASSPHRASE);
    let mut b = resident(&run, "b", "d1bb", PASSPHRASE);

    configure(&a, "d1ba", GRAPH);
    configure(&b, "d1bb", GRAPH);
    let (a_node, a_root) = facts(&a);
    let (b_node, b_root) = facts(&b);
    pair(&a, &b_node, &b_root, "d1b-b");
    pair(&b, &a_node, &a_root, "d1b-a");
    println!("RECEIPT a {a_node}\nRECEIPT b {b_node}");

    let a_spawned = a.start(&[]).unwrap();
    let a_ports = listening_ports(&a.wait_ready(READY));
    println!("RECEIPT a listening {:?} after spawn", a_spawned.elapsed());
    let b_spawned = b.start(&[]).unwrap();
    let b_ports = listening_ports(&b.wait_ready(READY));
    println!("RECEIPT b listening {:?} after spawn", b_spawned.elapsed());
    contact(
        &run,
        "first contact",
        (&b, &b_node, &b_ports, b_spawned),
        (&a, &a_node),
    );

    wait_for_hints(&run, &a, &a_node, &b, &b_node);
    let (b_ports, b_spawned) = restart_without_hints(&run, &mut b, "d1bb");
    contact(
        &run,
        "b restarted",
        (&b, &b_node, &b_ports, b_spawned),
        (&a, &a_node),
    );

    wait_for_hints(&run, &a, &a_node, &b, &b_node);
    let (a_ports_now, a_spawned) = restart_without_hints(&run, &mut a, "d1ba");
    run.require(
        "a came back on new ports",
        Bound::State,
        &a_ports,
        &a_ports_now,
        a_ports_now.is_disjoint(&a_ports),
    );
    contact(
        &run,
        "a restarted",
        (&a, &a_node, &a_ports_now, a_spawned),
        (&b, &b_node),
    );

    a.kill();
    b.kill();
    run.finish();
}
