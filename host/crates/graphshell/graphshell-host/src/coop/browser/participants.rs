use super::*;

pub(super) trait Scoped: Send {
    fn data(&mut self) -> Result<Data, String>;
    fn act(&mut self, command: parts::Command) -> Result<(), String>;
    fn chunk(&mut self, request: ResourceChunkRequest) -> Result<ResourceChunkResponse, String>;
}

/// The browser never gets the native grant, custody client or native guest
/// secret. One dedicated, already admitted session relays the exact request.
pub async fn resident(guest: network::Guest) -> Result<Bridge, String> {
    let data = guest.data.as_ref().ok_or("Guest disconnected")?;
    let graph = data.graph;
    data.parts()?;
    let expires = guest
        .invitation
        .grant
        .certificate
        .expires_at_ms
        .ok_or("Bounded invitation required")?;
    let tx = participant_worker(guest)?;
    serve(graph, "resident", expires, move |_| {
        Ok(Box::new(Relay(tx.clone())))
    })
    .await
}

use std::sync::mpsc::{self, Receiver, Sender};
type Reply<T> = Sender<Result<T, String>>;
enum GuestCall {
    Data(Reply<Data>),
    Command(Box<parts::Command>, Reply<()>),
    Chunk(ResourceChunkRequest, Reply<ResourceChunkResponse>),
    Disconnect,
}
fn participant_worker(guest: network::Guest) -> Result<Sender<GuestCall>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("scoped-browser-participant".into())
        .spawn(move || serve_guest(guest, rx))
        .map_err(|e| e.to_string())?;
    Ok(tx)
}
fn serve_guest(mut guest: network::Guest, rx: Receiver<GuestCall>) {
    while let Ok(message) = rx.recv() {
        match message {
            GuestCall::Data(reply) => {
                let _ = reply.send(guest.poll().and_then(|_| {
                    guest
                        .data
                        .clone()
                        .ok_or_else(|| "Resident unavailable".into())
                }));
            },
            GuestCall::Command(c, reply) => {
                let _ = reply.send(guest.parts(*c));
            },
            GuestCall::Chunk(req, reply) => {
                let _ = reply.send(guest.relay_chunk(req));
            },
            GuestCall::Disconnect => {
                if let Some(data) = guest.data.as_ref()
                    && let Ok(c) = data.part_command(parts::Action::EndSession)
                {
                    let _ = guest.parts(c);
                }
            },
        }
    }
}
struct Relay(Sender<GuestCall>);
impl Relay {
    fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> GuestCall) -> Result<T, String> {
        let (send, receive) = mpsc::channel();
        self.0
            .send(make(send))
            .map_err(|_| "Resident disconnected")?;
        // A projection callback can be running on the very worker driving
        // Iroh and its timeout clock. Yield that worker before waiting for
        // the scoped participant's reply. In particular the initial notice
        // poll must not starve discovery of this browser's first session.
        let wait = || receive.recv_timeout(Duration::from_secs(45));
        let reply = if tokio::runtime::Handle::try_current().is_ok_and(|handle| {
            handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
        }) {
            tokio::task::block_in_place(wait)
        } else {
            wait()
        };
        reply.map_err(|_| "Resident unavailable")?
    }
}
impl Scoped for Relay {
    fn data(&mut self) -> Result<Data, String> {
        self.ask(GuestCall::Data)
    }
    fn act(&mut self, c: parts::Command) -> Result<(), String> {
        self.ask(|r| GuestCall::Command(Box::new(c), r))
    }
    fn chunk(&mut self, req: ResourceChunkRequest) -> Result<ResourceChunkResponse, String> {
        self.ask(|r| GuestCall::Chunk(req, r))
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.0.send(GuestCall::Disconnect);
    }
}

/// Only the holder creates this scope. The tab actor is the verified Notochord
/// subject, never an ID supplied in a part command. The owner can revoke it
/// independently. Existing approval lists stay attached to that identity.
pub async fn temporary<
    B: pandect::graph_session::LegacyTransactionBackend + Clone + Send + 'static,
>(
    owner: SharedOwner<B>,
    graph: SessionId,
    editor: bool,
    expires: u64,
) -> Result<Bridge, String> {
    let lease = Uuid::new_v4();
    serve(graph, "guest", expires, move |ctx| {
        let actor = ctx.subject();
        let session = ctx.session().clone();
        let mut host = owner.lock().map_err(|_| "owner lock")?;
        if host.graph_id() != graph {
            return Err("Graph changed".into());
        }
        host.admit_tab(
            lease,
            parts::Member {
                person: actor,
                editor,
                permissions: Default::default(),
                expires,
            },
        )?;
        drop(host);
        Ok(Box::new(Tab {
            owner: owner.clone(),
            lease,
            actor,
            session,
        }))
    })
    .await
}

struct Tab<B> {
    owner: SharedOwner<B>,
    lease: Uuid,
    actor: parts::Person,
    session: ProjectionSession,
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone + Send> Scoped for Tab<B> {
    fn data(&mut self) -> Result<Data, String> {
        self.owner
            .lock()
            .map_err(|_| "owner lock")?
            .tab_data(self.lease, self.actor)
    }
    fn act(&mut self, c: parts::Command) -> Result<(), String> {
        let mut owner = self.owner.lock().map_err(|_| "owner lock")?;
        let data = owner.tab_data(self.lease, self.actor)?;
        pollster::block_on(owner.apply_parts(
            data.parts.ok_or("parts unavailable")?,
            self.session.clone(),
            c,
        ))
    }
    fn chunk(&mut self, req: ResourceChunkRequest) -> Result<ResourceChunkResponse, String> {
        let owner = self.owner.lock().map_err(|_| "owner lock")?;
        owner.tab_data(self.lease, self.actor)?;
        owner.part_chunk(self.actor, req)
    }
}
impl<B> Drop for Tab<B> {
    fn drop(&mut self) {
        if let Ok(mut owner) = self.owner.lock() {
            owner.active.disconnect(self.actor, Some(&self.session))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coop::parts::{Permissions, remote_tests::pump};
    use crate::coop::tests::fixture;
    use graphshell_client::RemoteSession;
    #[tokio::test(flavor = "current_thread")]
    async fn current_thread_callback_can_receive_an_external_worker_reply() {
        // A current-thread host must not call block_in_place. Its participant
        // runs independently, as it does for the native browser transport.
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let GuestCall::Data(reply) = rx.recv().unwrap() else {
                panic!("expected read")
            };
            reply.send(Err("independent reply".into())).unwrap();
        });
        assert!(matches!(Relay(tx).data(), Err(e) if e == "independent reply"));
        worker.join().unwrap();
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn a_single_timing_worker_can_service_its_own_resident_projection() {
        let (tx, rx) = mpsc::channel();
        let call = tokio::spawn(async move { Relay(tx).data() });
        let GuestCall::Data(reply) = rx.recv_timeout(Duration::from_secs(5)).unwrap() else {
            panic!("expected read")
        };
        // Exercise progress on the very runtime that is waiting for the
        // projection response, including its timer and task scheduler.
        let reply = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            reply.send(Err("worker reply".into())).unwrap();
        });
        reply.await.unwrap();
        assert!(matches!(call.await.unwrap(),Err(e) if e=="worker reply"));
    }
    #[test]
    fn browser_scope_advertises_only_parts_and_tracks_owner_grants() {
        let (mut owner, identity, _, _) =
            pollster::block_on(fixture(muniment::MemoryBackend::new()));
        let lease = Uuid::new_v4();
        let actor = [32; 32];
        let session = ProjectionSession("browser".into());
        let expires = now_ms() + 20_000;
        let live = Arc::new(AtomicBool::new(true));
        owner
            .admit_tab(
                lease,
                parts::Member {
                    person: actor,
                    editor: false,
                    permissions: Default::default(),
                    expires,
                },
            )
            .unwrap();
        let owner = Arc::new(Mutex::new(owner));
        let context = AdmittedEndpointContext::new(session.clone(), actor);
        let tab = Tab {
            owner: owner.clone(),
            lease,
            actor,
            session,
        };
        let mut bound = Bound::new(context, Box::new(tab), live.clone(), expires);
        let mut guest = RemoteSession::new(CapabilityProfile::new([
            PresentationCapability::PortableCard,
        ]));
        guest.joined();
        pump(&mut guest, &mut bound);
        assert_eq!(guest.actions().len(), 1);
        assert_eq!(guest.actions()[0].1.intent.0, parts::INTENT);
        guest.negotiate_parts().unwrap();
        pump(&mut guest, &mut bound);
        assert_eq!(
            guest.part_view().unwrap().parts.permissions,
            Permissions::default()
        );
        let rights = Permissions {
            point: true,
            ..Default::default()
        };
        {
            let mut holder = owner.lock().unwrap();
            assert!(
                pollster::block_on(holder.set_permissions(&identity, actor, Permissions::OWNER))
                    .is_err()
            );
            pollster::block_on(holder.set_permissions(&identity, actor, rights)).unwrap();
        }
        let notice = bound.poll_notice().unwrap().expect("permission notice");
        guest.on_item(
            &chirograph::wire::encode(&chirograph::CarrierOutput::Notice(notice)).unwrap(),
        );
        pump(&mut guest, &mut bound);
        assert_eq!(guest.part_view().unwrap().parts.permissions, rights);
        live.store(false, Ordering::Release);
        assert!(bound.poll_notice().is_err());
        guest.channel_closed();
        assert!(guest.part_view().is_none());
    }
    #[test]
    fn dropping_a_browser_transport_releases_its_live_reading_and_only_its_lease() {
        use chirograph::document::{Edition, Part, Reading};
        use parts::{Action, Approval, Member, Mode, Selection, Terms};
        let (mut owner, identity, _, _) =
            pollster::block_on(fixture(muniment::MemoryBackend::new()));
        let actor = [45; 32];
        let other = [49; 32];
        let lease = Uuid::new_v4();
        let late = Uuid::new_v4();
        let expires = now_ms() + 60_000;
        for (scope, person) in [(lease, actor), (late, other)] {
            owner
                .admit_tab(
                    scope,
                    Member {
                        person,
                        editor: true,
                        permissions: Default::default(),
                        expires,
                    },
                )
                .unwrap();
            pollster::block_on(owner.set_permissions(&identity, person, Permissions::OWNER))
                .unwrap();
        }
        let root = owner.owner_root();
        let state = Arc::new(Mutex::new(owner));
        let session = ProjectionSession("transport-A".into());
        let mut tab = Tab {
            owner: state.clone(),
            lease,
            actor,
            session,
        };
        let mut reading = Reading::new(Edition::new("profile", "selection", "fixed", "text/plain"));
        let mut part = Part::new("A", "text/plain", "Disclosed");
        part.text = Some("Reviewed passage".into());
        reading.push(None, part);
        let clip = Selection {
            reading,
            assets: Default::default(),
            credit: "Chosen credit".into(),
        };
        for mode in [Mode::Live, Mode::Deposit] {
            let data = tab.data().unwrap();
            let terms = Terms {
                mode,
                point: true,
                retain: false,
                export: false,
            };
            let preview = data
                .preview(clip.clone(), terms, [actor, root].into(), None)
                .unwrap();
            tab.act(preview.confirm(&data).unwrap()).unwrap();
        }
        let before = tab.data().unwrap();
        let shown = before.parts().unwrap();
        assert!(shown.items.iter().all(|i| i.available));
        let saved = shown
            .items
            .iter()
            .find(|i| i.terms.mode == Mode::Deposit)
            .unwrap();
        let mut foreign = Tab {
            owner: state.clone(),
            lease: late,
            actor: other,
            session: ProjectionSession("transport-B".into()),
        };
        let unseen = foreign.data().unwrap();
        assert!(unseen.parts().unwrap().items.is_empty());
        let forged = unseen
            .part_command(Action::Approve(vec![Approval {
                key: saved.key,
                person: other,
                allow: true,
            }]))
            .unwrap();
        assert!(foreign.act(forged).is_err());
        let request = parts::Download::new(foreign.session.clone(), saved)
            .unwrap()
            .next_request();
        assert!(foreign.chunk(request).is_err());
        drop(tab);
        let mut owner = state.lock().unwrap();
        let view = owner.owner_data();
        assert_eq!(view.parts().unwrap().items.len(), 2);
        assert!(
            view.parts()
                .unwrap()
                .items
                .iter()
                .all(|i| i.available == (i.terms.mode == Mode::Deposit))
        );
        assert!(
            owner.tab_data(lease, actor).is_ok(),
            "same key can reconnect while the grant lives"
        );
        assert!(owner.end_browser(actor));
        assert!(owner.tab_data(lease, actor).is_err());
        assert!(
            owner
                .tab_data(late, other)
                .unwrap()
                .parts()
                .unwrap()
                .items
                .is_empty()
        );
        drop(owner);
    }
    #[test]
    fn a_resident_can_lend_only_its_own_scope_while_its_native_graph_remains_open() {
        use chirograph::document::{Edition, Part, Reading};
        use parts::{Mode, Selection, Terms};
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .enable_all()
            .build()
            .unwrap();
        let (mut owner, id, visitor, graph) =
            runtime.block_on(fixture(muniment::MemoryBackend::new()));
        let contact = Contact::create(&visitor, &TERMS).unwrap();
        let actor = contact.root();
        let expiry = now_ms() + 120_000;
        let invitation = runtime
            .block_on(owner.invite(&id, contact, true, expiry))
            .unwrap();
        let rights = Permissions {
            contribute: true,
            ..Default::default()
        };
        runtime
            .block_on(owner.set_permissions(&id, actor, rights))
            .unwrap();
        let shared = Arc::new(Mutex::new(owner));
        let transport = runtime
            .block_on(network::bind_with_relays(
                &id,
                &[],
                transport::BindIps::LOOPBACK,
            ))
            .unwrap();
        let card = runtime
            .block_on(network::card(&id, graph, &transport))
            .unwrap();
        let mut host = network::host(shared.clone()).unwrap();
        let listener = runtime.spawn(async move {
            loop {
                match host.accept_one(&*transport, now_ms).await {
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
        let mut native =
            network::Guest::connect(&runtime, &visitor, invitation.clone(), card.clone()).unwrap();
        let dedicated = network::Guest::connect(&runtime, &visitor, invitation, card).unwrap();
        let tx = participant_worker(dedicated).unwrap();
        let session = ProjectionSession("scoped-view".into());
        let browser = [182; 32];
        let context = AdmittedEndpointContext::new(session, browser);
        let guard = Arc::new(AtomicBool::new(true));
        let mut bound = Bound::new(context, Box::new(Relay(tx)), guard.clone(), expiry);
        let mut guest = RemoteSession::new(CapabilityProfile::new([
            PresentationCapability::PortableCard,
        ]));
        guest.joined();
        pump(&mut guest, &mut bound);
        guest.negotiate_parts().unwrap();
        pump(&mut guest, &mut bound);
        let room = guest.part_view().unwrap();
        assert_eq!(room.parts.actor, actor);
        assert_ne!(room.parts.actor, browser);
        assert_eq!(room.parts.permissions, rights);
        assert_eq!(room.parts.participants.len(), 1);
        let mut reading = Reading::new(Edition::new("owner", "item", "review", "text/plain"));
        let mut text = Part::new("a", "text/plain", "Selected");
        text.text = Some("Disclosed passage".into());
        reading.push(None, text);
        let selected = Selection {
            reading,
            credit: "Approved".into(),
            assets: Default::default(),
        };
        let terms = Terms {
            mode: Mode::Live,
            point: false,
            retain: false,
            export: false,
        };
        let preview = room
            .preview(
                selected.clone(),
                terms,
                [room.parts.owner, actor].into(),
                None,
            )
            .unwrap();
        let key = preview.publication().key;
        guest.send_parts(preview.confirm(room).unwrap()).unwrap();
        pump(&mut guest, &mut bound);
        assert_eq!(
            guest
                .part_view()
                .unwrap()
                .parts
                .item(key)
                .unwrap()
                .contributor,
            actor
        );
        guest.read_parts(key).unwrap();
        pump(&mut guest, &mut bound);
        assert_eq!(guest.take_part_reading(), Some((key, selected)));
        native.refresh().unwrap();
        assert!(
            native
                .data
                .as_ref()
                .unwrap()
                .parts()
                .unwrap()
                .item(key)
                .unwrap()
                .available
        );
        guard.store(false, Ordering::Release);
        assert!(bound.poll_notice().is_err());
        drop(bound);
        let end = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            native.refresh().unwrap();
            if !native
                .data
                .as_ref()
                .unwrap()
                .parts()
                .unwrap()
                .item(key)
                .unwrap()
                .available
            {
                break;
            }
            assert!(
                std::time::Instant::now() < end,
                "Scoped live lease survived its transport"
            );
            std::thread::sleep(Duration::from_millis(30));
        }
        listener.abort();
    }
}
