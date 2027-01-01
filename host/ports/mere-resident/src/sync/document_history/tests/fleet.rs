//! One side of kept-version exchange between two machines; `history_fleet.py` drives both.
use super::*;
use crate::reservoir_custody::ReservoirCustody;
use crate::sync::listed_device::{ListedDevice, tests::custody_for};
use crate::sync::paired_devices::GRAPH;
use crate::test_custody::list_both;
use castellan::custody::wallet::{load_persona_epoch_bridge, save_persona_epoch_bridge};
use personae::PersonaId;
use serde::{Serialize, de::DeserializeOwned};
use sporran::wallet_store::{load_persona_wallet, save_persona_wallet};
use std::net::Ipv4Addr;

pub(in crate::sync) fn send(label: &str, value: impl Serialize) {
    use std::io::Write;
    println!("HISTORY-FLEET {label} {}", serde_json::to_string(&value).unwrap());
    std::io::stdout().flush().unwrap();
}

/// Waits off the runtime, so the network keeps serving the other machine.
pub(in crate::sync) async fn receive<T: DeserializeOwned + Send + 'static>() -> T {
    tokio::task::spawn_blocking(|| {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
        serde_json::from_str(&line).expect("controller frame")
    })
    .await
    .unwrap()
}

fn lan(name: &str) -> Ipv4Addr {
    let ip: Ipv4Addr = std::env::var(name).unwrap().parse().unwrap();
    assert!(ip.is_private(), "use the designated private LAN interface");
    ip
}

pub(in crate::sync) async fn connect(owner: bool, person: &InMemoryProvider, root: &Path) -> Device {
    let (bind, peer_ip) = (lan("MERE_HISTORY_FLEET_BIND"), lan("MERE_HISTORY_FLEET_PEER"));
    let persona = PersonaId::for_master(&person.master_public_key().to_bytes());
    let (custody, wallet) = custody_for(&root.join("custody"), person);
    // Enrollment gives a person's second device the same persona wallet and epoch.
    if owner {
        let epoch = load_persona_epoch_bridge(&wallet, persona).unwrap().unwrap();
        let manifest = load_persona_wallet(&wallet, persona).unwrap().unwrap();
        send("wallet", (epoch, manifest));
    } else {
        let (epoch, manifest) = receive().await;
        save_persona_epoch_bridge(&wallet, &epoch).unwrap();
        save_persona_wallet(&wallet, &manifest).unwrap();
    }
    let listed = ListedDevice::open(custody.clone(), wallet.clone(), GRAPH).unwrap();
    let own = listed.documents().unwrap().persona;
    let listing = if owner {
        let other: String = receive().await;
        let listing = list_both(person.master_keypair(), &own, &other).unwrap();
        send("listing", &listing);
        listing
    } else {
        send("persona", own);
        receive().await
    };
    custody.take_persona_document(&wallet, &listing).unwrap();

    let tickets = if owner { vec![] } else { vec![receive().await] };
    let keys = ReservoirCustody::new(custody.clone(), wallet, persona);
    let device = Device::start(person, root, custody, keys, listed, tickets, Some(bind)).await;
    if owner {
        let ticket = device.host.ticket().await.unwrap();
        let (node, mut addrs) = transport::decode_peer_ticket(&ticket).unwrap();
        addrs.retain(|a| matches!(a, transport::PeerAddr::Direct(at) if at.ip() == bind));
        assert!(!addrs.is_empty(), "the ticket must name the private interface");
        send("ticket", transport::encode_peer_ticket(node, &addrs).unwrap());
    }
    send("node", device.host.node_id());
    let peer: [u8; 32] = receive().await;
    device.host.pair_node(peer).await.unwrap();
    if owner {
        device.host.enable_encryption().await.unwrap();
    }
    wait("keys over the expected private address", async || {
        device.host.key_paired_devices().await.unwrap();
        device.host.is_keyed().await
            && device.host.key_group_members().await.unwrap().len() == 2
            && device.host.peer_paths(peer).await.unwrap().iter().any(|path| {
                path.active
                    && matches!(path.addr, transport::PeerAddr::Direct(at) if at.ip() == peer_ip)
            })
    })
    .await;
    send("keyed", peer_ip);
    device
}

fn versions(list: &[Listed]) -> Vec<(Kept, Contents)> {
    list.iter()
        .filter_map(|listed| match &listed.entry {
            Entry::Kept { kept, contents, .. } => Some((kept.clone(), contents.clone())),
            Entry::Released(_) => None,
        })
        .collect()
}

/// Reads a version from the lane and reopens it from this machine's own store.
async fn adopt(
    lane: &PrivateHistory,
    person: [u8; 32],
    (kept, contents): &(Kept, Contents),
) -> BTreeMap<String, Part> {
    let mut received = Err(String::new());
    for _ in 0..50 {
        received = fetched(lane, contents).await;
        if received.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let parts = received.unwrap();
    let mut store = MemoryBackend::default();
    owner(&mut store, person)
        .adopt(&kept.event, parts.clone(), Default::default(), &mut Admit)
        .await
        .unwrap();
    let opened = owner(&mut store, person).open(kept.event.root).await.unwrap();
    assert!(matches!(opened.baseline, Baseline::Distinct(_)));
    parts
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires two isolated physical hosts and history_fleet.py"]
async fn kept_versions_cross_two_machines() {
    let origin = match std::env::var("MERE_HISTORY_FLEET_ROLE").as_deref() {
        Ok("origin") => true,
        Ok("sibling") => false,
        _ => panic!("use history_fleet.py"),
    };
    let temp = tempfile::tempdir().unwrap();
    let person = InMemoryProvider::from_seed(receive().await);
    let principal = person.master_public_key().to_bytes();
    let device = connect(origin, &person, temp.path()).await;
    let lane = open(&device, &temp.path().join("history")).await;
    if origin {
        let first = version(principal, b"# one").await;
        let second = version(principal, b"# two").await;
        offer(&lane, &first).await;
        offer(&lane, &second).await;
        send("offered", (first.0.event.request.id, second.0.event.request.id));
        assert_eq!(receive::<String>().await, "release");
        lane.command(release(&first.0)).await.unwrap();
        send("released", first.0.event.request.id);
        assert_eq!(receive::<String>().await, "stop");
    } else {
        let (first, second): (Uuid, Uuid) = receive().await;
        wait("both versions at the sibling", async || {
            lane.read().await.is_ok_and(|list| versions(&list).len() == 2)
        })
        .await;
        let list = lane.read().await.unwrap();
        assert!(list.iter().all(|listed| !listed.held_here));
        let held = versions(&list);
        let find = |id| held.iter().find(|(k, _)| k.event.request.id == id).unwrap();
        let mut roots = Vec::new();
        for id in [first, second] {
            let parts = adopt(&lane, principal, find(id)).await;
            for bytes in parts.values().flat_map(|part| part.bytes.chunks(history::PIECE)) {
                lane.command(Command::Body(bytes.to_vec())).await.unwrap();
            }
            let (kept, contents) = find(id).clone();
            roots.push(kept.event.root.0.to_hex());
            lane.command(Command::Keep { kept, contents }).await.unwrap();
        }
        send("adopted", roots);
        assert_eq!(receive::<String>().await, "released");
        wait("the release at the sibling", async || {
            lane.read().await.is_ok_and(|list| {
                list.iter().any(|l| matches!(&l.entry, Entry::Released(r) if r.request == first))
            })
        })
        .await;
        send("saw-release", first);
        assert_eq!(receive::<String>().await, "origin-gone");
        adopt(&lane, principal, find(second)).await;
        send("reopened-without-origin", second);
    }
    lane.close().await.unwrap();
    drop(lane);
    device.stop().await;
    send("closed", ());
}
