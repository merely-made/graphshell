//! One party of host/scripts/coop_fleet.py. The controller carries contacts,
//! invitations and barriers. All graph and live changes go through Co-op.
use chirograph::ProjectionSession;
use graphshell_host::coop::{network::*, *};
use mere::model::author::Author;
use pandect::SessionId;
use personae::IdentityProvider;
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};
use transport::BindIps;
use uuid::Uuid;
#[path = "coop_viewers/window.rs"]
mod window;

use graphshell_host::coop::shared_view::{Change, Position};
use incipit_session::IncipitSessions;
use muniment::DirectoryBackend;
use personae::InMemoryProvider;
use std::{
    io::Write,
    net::{Ipv4Addr, Ipv6Addr},
    time::Instant,
};
use tokio::runtime::Runtime;
use transport::{PeerAddr, PeerID};

fn send(label: &str, value: impl Serialize) {
    println!(
        "COOP-FLEET {label} {}",
        serde_json::to_string(&value).unwrap()
    );
    std::io::stdout().flush().unwrap();
}

fn receive<T: serde::de::DeserializeOwned>() -> T {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    serde_json::from_str(&line).expect("controller frame")
}

fn lan(name: &str) -> Ipv4Addr {
    let ip: Ipv4Addr = std::env::var(name).unwrap().parse().unwrap();
    assert!(ip.is_private());
    ip
}

fn barrier(stage: &str, peer: Ipv4Addr) {
    send(stage, peer);
    assert_eq!(receive::<String>(), stage);
}

fn until(what: &str, mut arrived: impl FnMut() -> bool) {
    let start = Instant::now();
    while !arrived() {
        assert!(
            start.elapsed() < Duration::from_secs(50),
            "waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn direct(paths: &[transport::PeerPath], peer: Ipv4Addr) -> bool {
    paths
        .iter()
        .any(|p| p.active && matches!(p.addr, PeerAddr::Direct(at) if at.ip() == peer))
}

fn scoped(data: &Data) {
    assert_eq!(data.access, "reader");
    assert!(data.live.items_only && data.authors.is_empty());
    assert!(data.parts.is_none() && data.record_actions.is_empty());
    assert_eq!(data.nodes.len(), 6);
    assert!(!serde_json::to_string(data).unwrap().contains("private"));
}

fn item(data: &Data, title: &str) -> Uuid {
    data.nodes.iter().find(|n| n.title == title).unwrap().id
}

fn renamed(data: &Data) -> bool {
    data.nodes.iter().any(|n| n.title == "Reviewed")
}

fn position(id: Uuid) -> Position {
    Position {
        cursor: Some((id, 6500, 7500)),
        selected: Some(id),
        top: None,
    }
}

fn pushed(guest: &mut Guest, stage: &str, check: impl Fn(&Data) -> bool) {
    until(stage, || {
        guest.poll().expect("push from owner");
        let data = guest.data.as_ref().unwrap();
        scoped(data);
        check(data)
    })
}

// The supervisor never opens the database. On restart it waits for the
// viewer to exit and runs a second native process with the same disposable
// identity and path. It does not forward projections, presence, or proposals.
fn supervise() {
    let dir = tempfile::tempdir().unwrap();
    let seed = [*Uuid::new_v4().as_bytes(), *Uuid::new_v4().as_bytes()].concat();
    std::fs::write(dir.path().join("seed"), seed).unwrap();
    for phase in ["new", "resume"] {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .arg("--holder")
            .env("COOP_FLEET_DIR", dir.path())
            .env("COOP_FLEET_PHASE", phase);
        if phase == "resume" {
            command.env_remove("COOP_FLEET_CAPTURE");
        }
        assert!(
            command.status().unwrap().success(),
            "viewer failed at {phase}"
        );
    }
    send("closed", true);
}

fn owner(rt: &Runtime, bind: Ipv4Addr, peer: Ipv4Addr) {
    let dir = std::path::PathBuf::from(std::env::var_os("COOP_FLEET_DIR").unwrap());
    let seed = std::fs::read(dir.join("seed")).unwrap().try_into().unwrap();
    let person = &InMemoryProvider::from_seed(seed);
    let root = person.master_public_key().to_bytes();
    let db = DirectoryBackend::open(dir.join("graph")).unwrap();
    let path = dir.join("context");
    let restart = std::env::var("COOP_FLEET_PHASE").unwrap() == "resume";
    let (id, contact): (SessionId, Contact) = if restart {
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
    } else {
        let sessions = pandect::MereSessions::<_, kernel::graph::Graph>::new(db.clone());
        let mut graph = sessions.begin(Author::person("host"), None);
        rt.block_on(graph.flush(SystemTime::now())).unwrap();
        let context = (graph.id(), receive::<Contact>());
        std::fs::write(path, serde_json::to_vec(&context).unwrap()).unwrap();
        context
    };
    let who = contact.peer();
    let guest_root = contact.root();
    let mut owner = rt.block_on(Owner::open(db.clone(), id, root)).unwrap();
    let until_ms = now_ms() + 600000;
    let invite = if restart {
        let data = owner.guest_data(who).unwrap();
        scoped(&data);
        assert!(renamed(&data) && owner.owner_data().live.empty());
        assert!(data.live.people.is_empty() && data.live.suggestions.is_empty());
        assert!(
            window::drive(
                &owner.owner_data(),
                &[
                    "see:Reviewed",
                    "absent:Unconfirmed",
                    "absent:Peer",
                    "capture"
                ]
            )
            .is_empty()
        );
        None
    } else {
        let mut items = shared_view::Items::new();
        for title in [
            "First", "Second", "Third", "Fourth", "Fifth", "Last", "private",
        ] {
            let id = Uuid::new_v4();
            let edit = owner.owner_data().edit(Operation::Add {
                id,
                address: format!("https://example.test/{title}"),
                title: title.into(),
            });
            rt.block_on(owner.edit_owner(edit)).unwrap();
            if title != "private" {
                items.insert(id);
            }
        }
        Some(
            rt.block_on(owner.invite_items(person, contact.clone(), items, until_ms))
                .unwrap(),
        )
    };
    // An invitation limited to current items cannot disclose a new import.
    let readers = || {
        rt.block_on(read_session_readers(db.clone(), id, root, now_ms()))
            .unwrap()
    };
    assert!(readers().is_empty());
    let transport = rt
        .block_on(bind_with_relays(
            person,
            &[],
            BindIps {
                v4: bind,
                v6: Ipv6Addr::LOCALHOST,
            },
        ))
        .unwrap();
    let mut ticket = rt.block_on(card(person, id, &transport)).unwrap();
    let (node, mut addrs) = transport::decode_peer_ticket(&ticket.ticket).unwrap();
    addrs.retain(|a| matches!(a, PeerAddr::Direct(at) if at.ip() == bind));
    assert!(!addrs.is_empty());
    ticket.ticket = transport::encode_peer_ticket(node, &addrs).unwrap();
    let shared = Arc::new(Mutex::new(owner));
    let mut service = host(shared.clone()).unwrap();
    let ledger = service.revocations().clone();
    let active = transport.clone();
    let served = rt.spawn(async move {
        loop {
            match service.accept_one(&*active, now_ms).await {
                Ok(Ok(session)) => {
                    tokio::spawn(async move {
                        let _ = session.finished().await;
                    });
                },
                Ok(Err(_)) => {},
                Err(_) => break,
            }
        }
    });
    if let Some(invite) = invite {
        send("invite", (invite, ticket));
    } else {
        send("resumed", ticket);
    }
    let check_path = || {
        let remote = PeerID::from_bytes(&who).unwrap();
        until("guest on private interface", || {
            rt.block_on(transport.peer_paths(remote))
                .is_ok_and(|paths| direct(&paths, peer))
        });
    };
    let data = || shared.lock().unwrap().owner_data();
    let change = |c| {
        let mut owner = shared.lock().unwrap();
        let rev = owner.revision();
        rt.block_on(owner.owner_view_change(ProjectionSession("holder".into()), rev, c))
            .unwrap();
    };
    let stage = |label| barrier(label, peer);
    check_path();
    assert_eq!(data().nodes.len(), 7);
    if !restart {
        let revision = data().revision;
        stage("scoped");
        change(Change::Show(Some(position(item(&data(), "private")))));
        stage("hidden");
        stage("private");
        assert!(data().live.people.is_empty());
        let first = item(&data(), "First");
        let drive = |steps| {
            let changes = window::drive(&data(), steps);
            assert!(!changes.is_empty());
            for c in changes {
                change(c)
            }
        };
        drive(&["First", "Share cursor and selection", "move:First"]);
        stage("cursor");
        drive(&["Next items", "Share my viewport"]);
        assert!(data().live.people.is_empty());
        stage("following");
        until("guest selection", || {
            data().live.people == [(guest_root, position(first))]
        });
        stage("selection");
        until("proposal", || data().live.suggestions.len() == 1);
        let suggestion = data().live.suggestions[0].clone();
        assert_eq!(suggestion.from, guest_root);
        assert_eq!(suggestion.item, first);
        assert_eq!(suggestion.title, "Reviewed");
        assert_eq!(data().revision, revision);
        assert_eq!(item(&data(), "First"), first);
        stage("suggestion");
        drive(&[
            "Stop sharing viewport",
            "Previous items",
            "see:First · selected by Peer",
            "see:↖ Peer",
            "see:Approve: First to Reviewed",
            "capture",
        ]);
        drive(&["Approve: First to Reviewed"]);
        stage("confirmed");
        drive(&["Stop sharing cursor and selection"]);
        until("withdrawal", || data().live.empty());
        stage("withdrawn");
        stage("reconnected");
        check_path();
        until("pending review and live cursor", || {
            let d = data();
            !d.live.suggestions.is_empty() && !d.live.people.is_empty()
        });
        stage("pending");
        served.abort();
        rt.block_on(transport.close()).unwrap();
        return;
    }
    assert!(data().live.empty());
    stage("restarted");
    let rev = rt
        .block_on(shared.lock().unwrap().revoke_guest(person, guest_root))
        .unwrap();
    ledger.write().unwrap().fold(rev.check().unwrap());
    stage("retired");
    stage("revoked");
    let invite = rt
        .block_on(
            shared
                .lock()
                .unwrap()
                .invite(person, contact, true, until_ms),
        )
        .unwrap();
    assert_eq!(
        readers(),
        [GraphGuestAccess {
            identity: guest_root,
            can_edit: true
        }]
    );
    send("session", invite);
    until("whole session write", || {
        data().nodes.iter().any(|n| n.title == "Editor")
    });
    check_path();
    stage("whole");
    served.abort();
    rt.block_on(transport.close()).unwrap();
}

fn guest(rt: &Runtime, person: &InMemoryProvider, peer: Ipv4Addr) {
    let stage = |name| barrier(name, peer);
    send("contact", Contact::create(person, &TERMS).unwrap());
    let (invite, ticket): (Invitation, Card) = receive();
    let connect = || Guest::connect(rt, person, invite.clone(), ticket.clone());
    let root = invite.owner.root();
    let mut guest = connect().unwrap();
    let data = guest.data.as_ref().unwrap();
    scoped(data);
    let first = item(data, "First");
    let last = item(data, "Last");
    let base = data.revision;
    let edit = data.edit(Operation::Rename {
        id: first,
        title: "Forbidden".into(),
    });
    assert!(guest.edit(edit).is_err());
    assert!(direct(&guest.peer_paths().unwrap(), peer));
    stage("scoped");
    stage("hidden");
    guest.refresh().unwrap();
    let data = guest.data.as_ref().unwrap();
    scoped(data);
    assert!(data.live.people.is_empty());
    assert_eq!(data.revision, base);
    assert!(window::drive(data, &["absent:private", "First", "absent:Follow Peer"]).is_empty());
    stage("private");
    pushed(&mut guest, "cursor", |d| {
        d.live.people == [(root, position(first))]
    });
    assert!(
        window::drive(
            guest.data.as_ref().unwrap(),
            &[
                "see:First · selected by Peer",
                "see:↖ Peer",
                "absent:Follow Peer",
                "capture"
            ]
        )
        .is_empty()
    );
    stage("cursor");
    pushed(&mut guest, "viewport", |d| {
        d.live.people
            == [(
                root,
                Position {
                    top: Some(last),
                    ..position(first)
                },
            )]
    });
    assert!(
        window::drive(
            guest.data.as_ref().unwrap(),
            &[
                "see:First",
                "Follow Peer",
                "see:Stop following Peer",
                "see:Last",
                "absent:First",
                "Stop following Peer",
                "Previous items",
                "see:First"
            ]
        )
        .is_empty()
    );
    stage("following");
    let drive = |g: &mut Guest, actions| {
        let changes = window::drive(g.data.as_ref().unwrap(), actions);
        assert!(!changes.is_empty());
        for change in changes {
            g.view_change(change).unwrap()
        }
    };
    drive(&mut guest, &["Share cursor and selection", "move:First"]);
    stage("selection");
    drive(&mut guest, &["Suggest title: Reviewed"]);
    let data = guest.data.as_ref().unwrap();
    assert_eq!(data.revision, base);
    assert_eq!(item(data, "First"), first);
    assert_eq!(data.live.suggestions.len(), 1);
    stage("suggestion");
    pushed(&mut guest, "decision", |d| {
        renamed(d) && d.live.suggestions.is_empty()
    });
    stage("confirmed");
    drive(
        &mut guest,
        &["see:Reviewed", "Stop sharing cursor and selection"],
    );
    pushed(&mut guest, "withdrawal", |d| d.live.people.is_empty());
    stage("withdrawn");
    drop(guest);
    let mut guest = connect().unwrap();
    let data = guest.data.as_ref().unwrap();
    scoped(data);
    assert!(direct(&guest.peer_paths().unwrap(), peer));
    assert!(renamed(data) && data.live.people.is_empty());
    stage("reconnected");
    guest
        .view_change(Change::Show(Some(position(first))))
        .unwrap();
    guest
        .view_change(Change::Suggest {
            item: first,
            title: "Unconfirmed".into(),
        })
        .unwrap();
    stage("pending");
    drop(guest);
    let ticket: Card = receive();
    let connect = || Guest::connect(rt, person, invite.clone(), ticket.clone());
    let mut guest = connect().unwrap();
    assert!(direct(&guest.peer_paths().unwrap(), peer));
    let restored = guest.data.as_ref().unwrap();
    scoped(restored);
    assert!(
        renamed(restored)
            && restored.live.people.is_empty()
            && restored.live.suggestions.is_empty()
    );
    assert!(
        window::drive(
            restored,
            &["see:Reviewed", "absent:Unconfirmed", "absent:Peer"]
        )
        .is_empty()
    );
    stage("restarted");
    stage("retired");
    assert!(guest.refresh().is_err());
    assert!(guest.data.is_none());
    drop(guest);
    assert!(connect().is_err());
    stage("revoked");
    let full: Invitation = receive();
    assert!(
        connect().is_err(),
        "a retired grant cannot inherit new access"
    );
    let mut guest = Guest::connect(rt, person, full, ticket).unwrap();
    let data = guest.data.as_ref().unwrap();
    assert_eq!(data.access, "editor");
    assert!(data.live.empty() && !data.authors.is_empty());
    assert_eq!(data.nodes.len(), 7);
    let edit = data.edit(Operation::Rename {
        id: item(data, "private"),
        title: "Editor".into(),
    });
    guest.edit(edit).unwrap();
    assert!(direct(&guest.peer_paths().unwrap(), peer));
    stage("whole");
}

fn live_viewers() {
    let (bind, peer) = (lan("COOP_FLEET_BIND"), lan("COOP_FLEET_PEER"));
    assert_ne!(bind, peer);
    let rt = Runtime::new().unwrap();
    let identity = InMemoryProvider::random();
    match std::env::var("COOP_FLEET_ROLE").unwrap().as_str() {
        "owner" => return owner(&rt, bind, peer),
        "guest" => guest(&rt, &identity, peer),
        _ => panic!("expected owner or guest"),
    }
    send("closed", true);
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--live") if std::env::var("COOP_FLEET_ROLE").as_deref() == Ok("owner") => supervise(),
        Some("--holder") => window::run(live_viewers),
        Some("--live") => window::run(live_viewers),
        _ => println!("Use host/scripts/coop_fleet.py to run two physical viewers."),
    }
}
