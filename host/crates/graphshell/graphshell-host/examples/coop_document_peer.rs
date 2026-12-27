//! Cooperating native qualification process for Turnstone's graphshell-coop
//! driver. Ephemeral identities and store only. Stdio carries commands,
//! contacts and offers; accountable actions and readings traverse Iroh.
#[cfg(all(feature = "coop", feature = "test-signer", not(target_arch = "wasm32")))]
mod peer {
    use chirograph::document::{Edition, Part, Reading, Target};
    use graphshell_host::coop::{self, Contact, Owner, TERMS, network, parts::*};
    use incipit_session::IncipitSessions;
    use mere::model::author::Author;
    use personae::{IdentityProvider, InMemoryProvider};
    use serde_json::{Value, json};
    use std::{
        io::BufRead,
        sync::{Arc, Mutex},
        time::SystemTime,
    };
    use tokio::runtime::Runtime;

    fn identity() -> InMemoryProvider {
        let mut seed = [0; 32];
        getrandom::fill(&mut seed).expect("system entropy");
        InMemoryProvider::from_seed(seed)
    }

    fn serve(mut handle: impl FnMut(&Value) -> Result<Value, String>) {
        use std::io::Write;
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let cmd: Value = serde_json::from_str(&line).expect("JSON command");
            if cmd["do"] == "quit" {
                break;
            }
            let result = match handle(&cmd) {
                Ok(value) => json!({"ok":value}),
                Err(reason) => json!({"error":reason}),
            };
            println!("{result}");
            std::io::stdout().flush().unwrap();
        }
    }

    // Long-running UI exercises can explicitly extend these disposable
    // fixture invitations. Real graph grants are never involved.
    fn expiry() -> Result<u64, String> {
        let secs = match std::env::var("COOP_FIXTURE_SECONDS") {
            Ok(s) => s
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=1800).contains(n))
                .ok_or("Expected 1–1800 seconds for the fixture")?,
            Err(std::env::VarError::NotPresent) => 300,
            Err(_) => return Err("Invalid fixture lifetime".into()),
        };
        Ok(coop::now_ms() + secs * 1000)
    }

    fn owner(runtime: &Runtime, local: bool) -> Result<(), String> {
        let id = identity();
        let root = id.master_public_key().to_bytes();
        let backend = muniment::MemoryBackend::new();
        let mut session = pandect::MereSessions::<_, kernel::graph::Graph>::new(backend.clone())
            .begin(Author::person("fixture"), None);
        runtime
            .block_on(session.flush(SystemTime::now()))
            .map_err(|e| e.to_string())?;
        let graph = session.id();
        drop(session);
        let shared = Arc::new(Mutex::new(runtime.block_on(Owner::open(
            backend.clone(),
            graph,
            root,
        ))?));
        // Optional port of the harness's loopback-only private relay. Never
        // accept arbitrary URLs, credentials or ambient production settings.
        let mut relays = Vec::new();
        if !local && let Some(port) = std::env::args().nth(2) {
            let port = port
                .parse::<std::num::NonZeroU16>()
                .map_err(|_| "Expected a nonzero local test relay port")?;
            let relay: transport::RelayUrl = format!("http://127.0.0.1:{port}/")
                .parse()
                .map_err(|_| "invalid local relay")?;
            relays.push(relay);
        }
        let transport = runtime.block_on(network::bind_with_relays(
            &id,
            &relays,
            if local {
                transport::BindIps::LOOPBACK
            } else {
                transport::BindIps::WILDCARD
            },
        ))?;
        let card = runtime.block_on(network::card(&id, graph, &transport))?;
        let mut host = network::host(shared.clone())?;
        let listener = runtime.spawn(async move {
            loop {
                match host.accept_one(&*transport, coop::now_ms).await {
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
        #[cfg(feature = "webrtc-session")]
        let mut browser = None;
        serve(|cmd| {
            let mut owner = shared.lock().map_err(|_| "owner lock")?;
            match cmd["do"].as_str() {
                #[cfg(feature = "webrtc-session")]
                Some("browser") if browser.is_none() => {
                    browser = Some(runtime.block_on(coop::browser::temporary(
                        shared.clone(),
                        graph,
                        cmd["editor"] == true,
                        expiry()?,
                    ))?);
                    Ok(json!(browser.as_ref().unwrap().fragment))
                },
                #[cfg(feature = "webrtc-session")]
                Some("resident") if local && browser.is_none() => {
                    let actor = identity();
                    let contact = Contact::create(&actor, &TERMS)?;
                    let invite = runtime.block_on(owner.invite(
                        &id,
                        contact,
                        cmd["editor"] == true,
                        expiry()?,
                    ))?;
                    drop(owner);
                    let admitted = network::Guest::connect(runtime, &actor, invite, card.clone())?;
                    browser = Some(runtime.block_on(coop::browser::resident(admitted))?);
                    Ok(json!(browser.as_ref().unwrap().fragment))
                },
                #[cfg(feature = "webrtc-session")]
                Some("end-browser") => {
                    browser = None;
                    owner.end_browsers();
                    summary(&owner.owner_data())
                },
                #[cfg(feature = "webrtc-session")]
                Some("grant-browser") if local && browser.is_some() => {
                    let data = owner.owner_data();
                    let [member] = data.parts()?.participants.as_slice() else {
                        return Err("Expected one isolated browser identity".into());
                    };
                    let rights = if member.editor {
                        Permissions::OWNER
                    } else {
                        Permissions {
                            point: true,
                            retain: true,
                            ..Permissions::default()
                        }
                    };
                    runtime.block_on(owner.set_permissions(&id, member.person, rights))?;
                    let data = owner.owner_data();
                    let terms = Terms {
                        mode: Mode::Deposit,
                        point: true,
                        retain: true,
                        export: false,
                    };
                    let deposit = data
                        .preview(selection(), terms, [root, member.person].into(), None)?
                        .confirm(&data)?;
                    runtime.block_on(owner.owner_parts(deposit))?;
                    summary(&owner.owner_data())
                },
                Some("invite") => {
                    let user: Contact = serde_json::from_value(cmd["contact"].clone())
                        .map_err(|e| e.to_string())?;
                    let writer = cmd["editor"] == true;
                    let invited =
                        runtime.block_on(owner.invite(&id, user.clone(), writer, expiry()?))?;
                    let grants = Permissions {
                        point: true,
                        retain: true,
                        export: true,
                        annotate: writer,
                        contribute: writer,
                        ..Default::default()
                    };
                    runtime.block_on(owner.set_permissions(&id, user.root(), grants))?;
                    Ok(json!({"invitation":invited,"card":card}))
                },
                // Explicit per-participant grants for the mixed browser/physical
                // harness. Never manufacture items or attribute actions here.
                Some("permissions") => {
                    let actor: Person =
                        serde_json::from_value(cmd["person"].clone()).map_err(|e| e.to_string())?;
                    let permissions: Permissions =
                        serde_json::from_value(cmd["rights"].clone()).map_err(|e| e.to_string())?;
                    runtime.block_on(owner.set_permissions(&id, actor, permissions))?;
                    summary(&owner.owner_data())
                },
                Some("revoke") => {
                    let p: Person =
                        serde_json::from_value(cmd["person"].clone()).map_err(|e| e.to_string())?;
                    runtime.block_on(owner.revoke_guest(&id, p))?;
                    Ok(json!(true))
                },
                Some("restart") => {
                    #[cfg(feature = "webrtc-session")]
                    {
                        browser = None;
                    }
                    *owner = runtime.block_on(Owner::open(backend.clone(), graph, root))?;
                    summary(&owner.owner_data())
                },
                Some("view") => summary(&owner.owner_data()),
                _ => Err("unknown owner operation".into()),
            }
        });
        listener.abort();
        Ok(())
    }

    fn summary(data: &coop::Data) -> Result<Value, String> {
        let v = data.parts()?;
        Ok(
            json!({"graph":data.graph,"actor":v.actor,"items":v.items.len(),"available":v.items.iter().filter(|i|i.available).count(),
        "notes":v.associations.len(),"points":v.points.len(),"nodes":data.nodes.len(),
        "members":v.participants.iter().map(|m|m.person).collect::<Vec<_>>(),
        "authors":v.items.iter().map(|i|i.contributor).collect::<std::collections::BTreeSet<_>>(),
        "annotations":v.associations.iter().filter(|a|matches!(a.kind, Relation::Annotation(_))).map(|a|a.actor).collect::<Vec<_>>(),
        "pointTargets":v.points.iter().map(|p|(&p.actor,&p.anchor.key,&p.anchor.target.part)).collect::<Vec<_>>(),
        "disclosed":v.items.iter().map(|i|(&i.key,i.available,i.terms.mode)).collect::<Vec<_>>(),
        "deposits":v.items.iter().filter(|i| i.terms.mode==Mode::Deposit).count(),
        "newer":v.items.iter().filter(|i|i.newer).count()}),
        )
    }

    fn selection() -> Selection {
        let mut reading = Reading::new(Edition::new(
            "contributor",
            "selection",
            "approved",
            "native-peer",
        ));
        let mut body = Part::new("p", "text/plain", "Passage").role("passage");
        body.text = Some("A reviewed passage".into());
        reading.push(None, body);
        let mut figure = Part::new("f", "text/plain", "Figure").role("figure");
        figure.text = Some("Figure 1".into());
        reading.push(None, figure);
        reading.connect("p", "f", "link");
        Selection {
            reading,
            credit: "Fixture source".into(),
            assets: Default::default(),
        }
    }

    fn guest(runtime: &Runtime) -> Result<(), String> {
        let id = identity();
        let mut connected = None;
        #[cfg(feature = "webrtc-session")]
        let mut browser = None;
        serve(|cmd| {
            match cmd["do"].as_str() {
                Some("contact") => return Ok(json!(Contact::create(&id, &TERMS)?)),
                // Exactly the same dedicated, locally scoped bridge as an
                // invited resident. Browser signaling never leaves loopback.
                #[cfg(feature = "webrtc-session")]
                Some("lend") if connected.is_some() && browser.is_none() => {
                    let native: &network::Guest = connected.as_ref().unwrap();
                    let card =
                        serde_json::from_value(cmd["card"].clone()).map_err(|e| e.to_string())?;
                    let guest =
                        network::Guest::connect(runtime, &id, native.invitation.clone(), card)?;
                    browser = Some(runtime.block_on(coop::browser::resident(guest))?);
                    return Ok(json!(browser.as_ref().unwrap().fragment));
                },
                #[cfg(feature = "webrtc-session")]
                Some("end-browser") => {
                    browser = None;
                    return Ok(json!(true));
                },
                Some("join") => {
                    #[cfg(feature = "webrtc-session")]
                    {
                        browser = None;
                    }
                    let invite = serde_json::from_value(cmd["handoff"]["invitation"].clone())
                        .map_err(|e| e.to_string())?;
                    let card = serde_json::from_value(cmd["handoff"]["card"].clone())
                        .map_err(|e| e.to_string())?;
                    connected = Some(network::Guest::connect(runtime, &id, invite, card)?);
                },
                Some("disconnect") => {
                    #[cfg(feature = "webrtc-session")]
                    {
                        browser = None;
                    }
                    connected = None;
                    return Ok(json!(true));
                },
                _ => {},
            }
            let peer = connected.as_mut().ok_or("not connected")?;
            peer.refresh()?;
            let data = peer.data.as_ref().ok_or("disconnected")?;
            let view = data.parts()?;
            let command = match cmd["do"].as_str() {
                Some("publish") => {
                    let mode = if cmd["live"] == true {
                        Mode::Live
                    } else {
                        Mode::Deposit
                    };
                    let terms = Terms {
                        mode,
                        point: true,
                        retain: true,
                        export: false,
                    };
                    data.preview(selection(), terms, [view.actor, view.owner].into(), None)?
                        .confirm(data)?
                },
                Some("approve") => {
                    let person: Person =
                        serde_json::from_value(cmd["person"].clone()).map_err(|e| e.to_string())?;
                    let list = view
                        .items
                        .iter()
                        .map(|i| Approval {
                            key: i.key,
                            person,
                            allow: true,
                        })
                        .collect();
                    data.part_command(Action::Approve(list))?
                },
                Some("read") | Some("point") | Some("note") | Some("export") => {
                    let key = view
                        .items
                        .iter()
                        .find(|i| i.terms.mode == Mode::Deposit)
                        .ok_or("no deposit")?
                        .key;
                    let copy = peer.read_parts(key)?;
                    let target = Target::part(&copy.reading.edition, "p");
                    if !copy.resolves(&target)
                        || copy.credit != "Fixture source"
                        || copy.reading.parts[0].text.as_deref() != Some("A reviewed passage")
                        || !copy
                            .reading
                            .edges
                            .iter()
                            .any(|e| e.from == "p" && e.to == "f")
                    {
                        return Err("incorrect deposited reading".into());
                    }
                    let anchor = Anchor { key, target };
                    let action = match cmd["do"].as_str() {
                        Some("point") => Action::Point {
                            anchor,
                            expires: coop::now_ms() + 30_000,
                        },
                        Some("note") => Action::Associate {
                            anchors: vec![anchor],
                            kind: Relation::Annotation("Guest note".into()),
                        },
                        Some("export") => Action::Authorize { key, export: true },
                        _ => Action::Authorize { key, export: false },
                    };
                    peer.data
                        .as_ref()
                        .ok_or("disconnected")?
                        .part_command(action)?
                },
                Some("join") | Some("view") => return summary(data),
                _ => return Err("unknown guest operation".into()),
            };
            peer.parts(command)?;
            summary(peer.data.as_ref().ok_or("disconnected")?)
        });
        Ok(())
    }

    pub fn run() -> Result<(), String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        match std::env::args().nth(1).as_deref() {
            Some("loopback-owner") => owner(&runtime, true),
            Some("network-owner") => owner(&runtime, false),
            Some("guest") => guest(&runtime),
            _ => Err("use loopback-owner, network-owner or guest".into()),
        }
    }
}

#[cfg(all(feature = "coop", feature = "test-signer", not(target_arch = "wasm32")))]
fn main() -> Result<(), String> {
    peer::run()
}

#[cfg(not(all(feature = "coop", feature = "test-signer", not(target_arch = "wasm32"))))]
fn main() {
    eprintln!("Requires native graphshell-host with --features coop,test-signer");
}
