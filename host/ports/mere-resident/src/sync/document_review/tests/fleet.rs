// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Opt-in two-machine D31 gate. Build the mere-resident lib tests with
//! `--features test-fixtures --no-run` at the same source and resolved note
//! on both machines. A controller starts this one ignored test on each
//! native runner with `--ignored --exact --nocapture`. It sets
//! `MERE_REVIEW_FLEET_ROLE` (owner, reader, or reopen),
//! `MERE_REVIEW_FLEET_ROOT` (a new absolute directory per peer), and
//! `MERE_REVIEW_FLEET_BIND` (its own private IPv4 address), and
//! `MERE_REVIEW_FLEET_PEER` (the other peer's private IPv4 address).
//! Each stdin line is a JSON control frame. Forward the marked stdout
//! frames as described below. Use disposable keys supplied only on stdin.
//! The controller forwards no petition, decision, receipt, or data epoch.
//! First starts use Murm's explicit LAN-only mode. The offline restart
//! binds loopback with the same reader's persisted stores and no live owner.

use super::super::*;
use crate::door::app_broker::AppEndpointCatalog;
use crate::sync::{
    listed_device::{ListedDevice, tests::mint_device},
    personal_sync_host::PersonalSyncHostConfig,
};
use castellan::{
    authority::PersonaeHost,
    custody::{
        IdentityStorage, IdentityVault, Profile, SealedProfileStorage,
        os_kek::{Minted, OsKekStore, install_os_kek_store},
        wallet::ensure_wallet_state,
    },
};
use chirograph::{
    CarrierRequestBody, CarrierResponseBody, IntentInvocation, IntentResult, PortableCardV1,
};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use dramatis::view::VaultProtectionView;
use dramatis_resident::keeper::Keeper;
use graphshell_door::projection::AppBrokerClient;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use insigne::document::persona::PersonaDocument;
use ostiary::{
    app_admission::{AppId, AppRouteId},
    declaration::{AppDeclaration, AppGrant, NamePattern},
};
use pandect::document::{
    Source,
    profile::schema,
    review::{Applied, Review},
};
use personae::{
    Ed25519Keypair, IdentityError, IdentityProvider, InMemoryProvider, PersonaId, ProfileId,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{io::Write, net::Ipv4Addr, path::PathBuf, time::Duration};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    graph: [u8; 32],
    persona_seed: [u8; 32],
    wallet_key: [u8; 32],
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Role {
    Owner,
    Reader,
    Reopen,
}

mod collection;

fn send(label: &str, value: impl Serialize) {
    println!(
        "REVIEW-FLEET {label} {}",
        serde_json::to_string(&value).unwrap()
    );
    std::io::stdout().flush().unwrap();
}

fn receive<T: DeserializeOwned>() -> T {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    serde_json::from_str(&line).expect("controller frame")
}

// A process-independent test substitute for the OS-held wallet key.
// Each peer gets an independently generated key. The controller resupplies
// only the reader's key on restart; no wallet files pass between machines.
struct FixtureKek(Zeroizing<[u8; 32]>);

impl OsKekStore for FixtureKek {
    fn method(&self) -> &'static str {
        "keychain"
    }

    fn create(&self, id: &str) -> Result<Minted, IdentityError> {
        Ok((self.open(id, None)?, None))
    }

    fn open(&self, id: &str, _: Option<&[u8]>) -> Result<Zeroizing<[u8; 32]>, IdentityError> {
        Ok(Zeroizing::new(
            *blake3::keyed_hash(&self.0, id.as_bytes()).as_bytes(),
        ))
    }

    fn discard(&self, _: &str) {}
}

fn open_custody(root: &Path, start: &Start, role: Role) -> (Arc<dyn ResidentCustody>, PathBuf) {
    let wallet = root.join("wallet");
    let profile_id = ProfileId("paired-review-fleet".into());
    let master = Ed25519Keypair::from_seed(start.persona_seed);
    let profile_key = blake3::derive_key(
        "test-only Graphshell review fleet profile",
        &start.wallet_key,
    );
    install_os_kek_store(
        &wallet,
        Arc::new(FixtureKek(Zeroizing::new(start.wallet_key))),
    );
    let storage = SealedProfileStorage::open_with_key(root.join("vault"), profile_key);
    let profile = if role == Role::Reopen {
        storage.load_profile(&profile_id).unwrap()
    } else {
        let root = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
        ensure_wallet_state(&wallet, root, "disposable review test").unwrap();
        let profile = Profile::new(profile_id, "Paired review test", master);
        storage.save_profile(&profile).unwrap();
        profile
    };
    let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::OsProtected,
    ));
    if role != Role::Reopen {
        mint_device(&host, &wallet);
    }
    (host, wallet)
}

fn enrol(
    role: Role,
    start: &Start,
    wallet: &Path,
    custody: &Arc<dyn ResidentCustody>,
    device: &ListedDevice,
) {
    let own = device.documents().unwrap().persona;
    send("persona", &own);
    // Pass the reader's persona frame to the owner; pass the resulting
    // combined signed persona document to the reader.
    let other: String = receive();
    let merged = if role == Role::Owner {
        let left = PersonaDocument::parse_signed(&own).unwrap();
        let right = PersonaDocument::parse_signed(&other).unwrap();
        let created = djinn_custodian::wallet::documents::system_clock(Some(
            left.created().max(right.created()),
        ))
        .unwrap();
        let mut listing = left.into_document();
        for (tag, key) in right.document().devices() {
            listing = listing.with_device(tag, *key).unwrap();
        }
        assert_eq!(listing.devices().len(), 2);
        let master = Ed25519Keypair::from_seed(start.persona_seed);
        let signed = listing
            .sign(&created, |bytes| {
                Ok::<_, std::convert::Infallible>(master.sign(bytes).to_bytes())
            })
            .unwrap();
        serde_json::Value::Object(signed).to_string()
    } else {
        other
    };
    custody.take_persona_document(wallet, &merged).unwrap();
    if role == Role::Owner {
        send("listing", merged);
    }
}

struct Door {
    client: AppBrokerClient,
    projection: chirograph::ProjectionRequest,
    server: tokio::task::JoinHandle<Result<(), crate::door::app_broker::AppBrokerError>>,
    #[cfg(not(windows))]
    _socket_dir: tempfile::TempDir,
}

type Frame = chirograph::ProjectionSnapshot;

impl Door {
    async fn open(service: &Arc<PrivateReview>, custody: Arc<dyn ResidentCustody>) -> Self {
        #[cfg(windows)]
        let endpoint = format!(r"\\.\pipe\graphshell-review-{}", uuid::Uuid::new_v4());
        #[cfg(not(windows))]
        let socket_dir = tempfile::tempdir().unwrap();
        #[cfg(not(windows))]
        let endpoint = socket_dir.path().join("review.sock").display().to_string();
        let allowed = AppRouteGrants::new(AllowedAppRoutes::none());
        let app = AppId::new("turnstone");
        let pattern = NamePattern::exact(paired::ROUTE);
        let mut grant = AppGrant::new(app.clone());
        grant.routes.push(pattern.clone());
        allowed.update(|grants| grants.grant_app(grant));
        let catalog = AppEndpointCatalog::default();
        service.register(&catalog, allowed.clone()).await.unwrap();
        let listener =
            djinn::door::local_endpoint::LocalListener::bind(&endpoint, "review fixture")
                .await
                .unwrap();
        let keeper = Arc::new(Keeper::new(custody));
        let server = tokio::spawn(crate::door::app_broker::serve_app_broker_on(
            listener, keeper, allowed, 60_000, None, catalog,
        ));
        let mut client = AppBrokerClient::open_declared_route_at(
            &endpoint,
            app,
            AppRouteId::new(paired::ROUTE).unwrap(),
            AppDeclaration {
                routes: vec![pattern],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let projection = client
            .open_session()
            .await
            .unwrap()
            .descriptor
            .projections
            .remove(0)
            .request;
        Self {
            client,
            projection,
            server,
            #[cfg(not(windows))]
            _socket_dir: socket_dir,
        }
    }

    async fn inspect(&mut self) -> (Frame, Vec<Review>) {
        let snapshot = self.client.snapshot(self.projection.clone()).await.unwrap();
        let offer = snapshot
            .presentation
            .offers
            .values()
            .flatten()
            .next()
            .unwrap();
        let bytes = self
            .client
            .resource(snapshot.session.clone(), offer.resource)
            .await
            .unwrap();
        let card: PortableCardV1 = serde_json::from_slice(&bytes).unwrap();
        let mut media = card.media.into_iter();
        let header = self
            .client
            .resource(snapshot.session.clone(), media.next().unwrap())
            .await
            .unwrap();
        let (schema, _, _): (String, [u8; 32], Actor) = paired::unpack(&header).unwrap();
        assert_eq!(schema, paired::LIST_SCHEMA);
        let mut reviews = Vec::new();
        for resource in media {
            let bytes = self
                .client
                .resource(snapshot.session.clone(), resource)
                .await
                .unwrap();
            reviews.push(paired::unpack(&bytes).unwrap());
        }
        (snapshot, reviews)
    }

    async fn command(&mut self, command: Command) -> IntentResult {
        let frame = self.inspect().await.0;
        let payload = paired::pack(&(paired::COMMAND, command)).unwrap();
        let response = self
            .client
            .request_body(CarrierRequestBody::Intent(IntentInvocation {
                session: frame.session,
                target: sceno::InstanceId(0),
                observed_epoch: frame.scene.epoch,
                observed_revision: frame.scene.revision,
                intent: paired::COMMAND.into(),
                payload,
            }))
            .await
            .unwrap();
        let CarrierResponseBody::Intent(result) = response else {
            panic!("expected review result");
        };
        result
    }

    async fn until(&mut self, stage: &str, ready: impl Fn(&Review) -> bool) -> Review {
        tokio::time::timeout(Duration::from_secs(35), async {
            loop {
                if let Some(review) = self.inspect().await.1.into_iter().find(&ready) {
                    break review;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("waiting for {stage}"))
    }

    async fn close(self) {
        self.client.close().await.unwrap();
        self.server.abort();
        let _ = self.server.await;
    }
}

fn applied(review: &Review) -> Applied {
    let proposal = review.proposal();
    let owner = proposal.draft_edit().unwrap().owner;
    let (decision, _) = paired::selected_decision(review, owner).unwrap();
    Applied {
        proposal: proposal.digest().unwrap(),
        decision: decision.into(),
        operation: eidetic::Hash::of(&proposal.change),
    }
}

async fn run_review(role: Role, graph: [u8; 32], local: Actor, door: &mut Door) {
    if role == Role::Owner {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).unwrap();
        let petitioner = InMemoryProvider::from_seed(seed);
        let grant = paired::GrantOffer {
            id: uuid::Uuid::new_v4(),
            audience: graph,
            owner: local,
            petitioner: petitioner.master_public_key().to_bytes(),
            document: uuid::Uuid::new_v4(),
            revision: "physical review fixture".into(),
        };
        let proposal = grant
            .petition(
                &petitioner,
                [0x62; 32],
                Source::single(
                    schema("text/markdown"),
                    b"disposable physical review".to_vec(),
                ),
                None,
            )
            .unwrap();
        assert!(matches!(
            door.command(Command::Hold(Box::new(proposal))).await,
            IntentResult::Accepted
        ));
        send("held", ());
    } else {
        let review = door.until("original proposal", |_| true).await;
        assert_ne!(review.proposal().draft_edit().unwrap().owner, local);
        let vote = Command::Decide {
            proposal: review.proposal().digest().unwrap(),
            heads: review.heads(),
            accept: true,
        };
        assert!(matches!(door.command(vote).await, IntentResult::Accepted));
        send("decided", ());
    }

    let accepted = door
        .until("acceptance", |r| r.outcome() == Outcome::Accepted)
        .await;
    let receipt = applied(&accepted);
    if role == Role::Owner {
        // Let the controller release the owner only after the reader's
        // negative acknowledgement check. The reader will observe this ack
        // over the carrier, not by taking the owner process's stdout.
        assert_eq!(receive::<String>(), "acknowledge");
        let edit = accepted.proposal().draft_edit().unwrap();
        assert_eq!(edit.owner, local);
        assert_eq!(accepted.proposal().revision, "physical review fixture");
        let mut working_draft = Source::single(schema("text/markdown"), b"before review".to_vec());
        assert_ne!(working_draft, edit.source);
        working_draft = edit.source;
        assert_eq!(
            working_draft,
            Source::single(
                schema("text/markdown"),
                b"disposable physical review".to_vec()
            )
        );
        assert!(matches!(
            door.command(Command::Acknowledge(receipt.clone())).await,
            IntentResult::Accepted
        ));
        send("acknowledged", &receipt.operation);
        assert_eq!(receive::<String>(), "close");
    } else {
        let response = door.command(Command::Acknowledge(receipt.clone())).await;
        assert!(
            matches!(response, IntentResult::Rejected { reason } if reason == "not the owning device")
        );
        send("non-owner-refused", ());
        let got = door
            .until("owner's signed receipt", |r| {
                r.receipts().any(|seen| seen == &receipt)
            })
            .await;
        assert_eq!(got.receipts().count(), 1);
        send("read-receipt", &receipt.operation);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires two isolated physical hosts and the review fleet controller"]
async fn paired_review_physical_peer() {
    let role = match std::env::var("MERE_REVIEW_FLEET_ROLE").as_deref() {
        Ok("owner") => Role::Owner,
        Ok("reader") => Role::Reader,
        Ok("reopen") => Role::Reopen,
        _ => panic!("use the review fleet controller"),
    };
    let root = PathBuf::from(std::env::var_os("MERE_REVIEW_FLEET_ROOT").unwrap());
    assert!(
        root.is_absolute(),
        "give this run its own absolute fixture directory"
    );
    if role != Role::Reopen {
        std::fs::create_dir(&root).unwrap();
    }
    let bind_ip: Ipv4Addr = std::env::var("MERE_REVIEW_FLEET_BIND")
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        bind_ip.is_private(),
        "bind only the designated private LAN interface"
    );
    let peer_ip: Ipv4Addr = std::env::var("MERE_REVIEW_FLEET_PEER")
        .unwrap()
        .parse()
        .unwrap();
    assert!(peer_ip.is_private() && peer_ip != bind_ip);
    let start: Start = receive();
    let (custody, wallet) = open_custody(&root, &start, role);
    let principal = custody.master_public_key().to_bytes();
    let device = ListedDevice::open(custody.clone(), wallet.clone(), start.graph).unwrap();
    if role != Role::Reopen {
        enrol(role, &start, &wallet, &custody, &device);
    }
    // Wait for the owner's public ticket only on first start of the reader.
    let peer_tickets = if role == Role::Reader {
        vec![receive::<String>()]
    } else {
        Vec::new()
    };
    let bind = if role == Role::Reopen {
        transport::BindIps::LOOPBACK
    } else {
        transport::BindIps {
            v4: bind_ip,
            ..transport::BindIps::LOOPBACK
        }
    };
    let config = PersonalSyncHostConfig {
        graph: start.graph,
        store_path: root.join("peer.redb"),
        roster: SyncRoster::new([principal]),
        selection: SyncSelection::default(),
        peer_tickets,
        peer_hints: Vec::new(),
        paired_nodes: Vec::new(),
        relay_urls: Vec::new(),
        bind,
        mdns: None,
    };
    let host = if role == Role::Reopen {
        PersonalSyncHost::open_listed(custody.as_ref(), &device, config).await
    } else {
        PersonalSyncHost::open_listed_lan_for_test(custody.as_ref(), &device, config).await
    };
    let host = Arc::new(host.unwrap());
    if role != Role::Reopen {
        send("node", host.node_id());
        if role == Role::Owner {
            let (node, mut addrs) =
                transport::decode_peer_ticket(&host.ticket().await.unwrap()).unwrap();
            addrs.retain(|addr| matches!(addr, transport::PeerAddr::Direct(socket) if socket.ip() == bind_ip));
            assert!(
                !addrs.is_empty(),
                "owner ticket must name the private LAN interface"
            );
            send(
                "ticket",
                transport::encode_peer_ticket(node, &addrs).unwrap(),
            );
        }
        let peer: [u8; 32] = receive();
        assert_ne!(peer, host.node_id());
        host.pair_node(peer).await.unwrap();
        if role == Role::Owner {
            host.enable_encryption().await.unwrap();
        }
        let direct = tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                host.key_paired_devices().await.unwrap();
                if host.is_keyed().await && host.key_group_members().await.unwrap().len() == 2 {
                    let paths = host.peer_paths(peer).await.unwrap();
                    if let Some(socket) = paths.into_iter().find_map(|path| match path.addr {
                        transport::PeerAddr::Direct(socket)
                            if path.active && socket.ip() == peer_ip =>
                        {
                            Some(socket)
                        },
                        _ => None,
                    }) {
                        break socket;
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
        .await
        .expect("both peers receive the data epoch over the expected direct private address");
        send("keyed", direct);
    }
    let keys = ReservoirCustody::new(custody.clone(), wallet, PersonaId::for_master(&principal));
    let review = PrivateReview::open(&root.join("reservoir"), &host, custody.clone(), &keys)
        .await
        .unwrap();
    let mut door = Door::open(&review, custody).await;
    if role == Role::Reopen {
        let (_, listing) = door.inspect().await;
        assert_eq!(listing.len(), 1);
        let receipt = applied(&listing[0]);
        assert_eq!(listing[0].receipts().next(), Some(&receipt));
        assert!(
            review
                .space
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .sessions()
                .is_empty()
        );
        send("reopened-offline", &receipt.operation);
    } else {
        run_review(role, start.graph, review.local, &mut door).await;
    }
    door.close().await;
    review.close().await.unwrap();
    drop(review);
    Arc::try_unwrap(host).ok().unwrap().close().await.unwrap();
    send("closed", ());
}
