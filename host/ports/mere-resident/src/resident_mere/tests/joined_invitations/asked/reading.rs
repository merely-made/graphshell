//! Real custodian pipes and two disposable wallets. The only consent mechanism
//! in this test is the fixture's Owner. Never open an installed wallet.
use super::*;
use crate::friend_reading::{FriendReading, FriendReadingSettings};
use crate::sync::paired_devices::{Device, start_pair, wait};
use friend_reads::{Asking, Permission};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use personae::InMemoryProvider;
use std::net::Ipv4Addr;

async fn devices(
    enrolled: &Joined,
    identity: &InMemoryProvider,
    root: &std::path::Path,
) -> (Device, Device) {
    let seat = |host: &Arc<dyn ResidentCustody>| (Arc::clone(host), host.wallet_dir().unwrap());
    let other = &enrolled.computer.custody;
    start_pair(identity, root, seat(&enrolled.main), seat(other), |listed| listed).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_decline_sticks_then_one_explicit_request_renews_without_asking() {
    let seed = 0x47;
    let enrolled = joined(seed);
    let root = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([seed; 32]);
    let other = &enrolled.computer.custody;
    let (main, peer) = devices(&enrolled, &identity, root.path()).await;
    let mut config = ServerConfig::default();
    config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let server = Server::spawn(config).await.unwrap();
    let relay = format!("http://{}", server.http_addr().unwrap())
        .parse()
        .unwrap();
    let service = FriendReading::new(
        Arc::clone(other),
        root.path(),
        vec![relay],
        FriendReadingSettings::default(),
        crate::door::page_reads::on_this_device(),
    );
    service.use_graph(&peer.host);
    let owner = &enrolled.owner;
    let reader = Ed25519Keypair::from_seed([0x46; 32])
        .public_key()
        .to_bytes();
    let asking = Asking::new("A friend", reader).unwrap().to_file().unwrap();
    let issue = || service.issue(asking.as_bytes());
    let count = || owner.asked.lock().unwrap().len();
    let give = async |days| {
        main.host.key_paired_devices().await.unwrap();
        main.host.give_permits(days).await.unwrap();
        peer.host.key_paired_devices().await.unwrap();
    };
    give(8).await;
    owner.was_asked(0);
    owner.will_say(false);
    service.enable(true).await.unwrap();
    wait("first grant asked", async || {
        give(8).await;
        count() > 0
    })
    .await;
    assert!(issue().await.is_err());
    service.resume().await.unwrap();
    for _ in 0..3 {
        give(8).await;
    }
    assert_eq!(count(), 1);
    let question = owner.asked.lock().unwrap().pop().unwrap();
    assert!(question.contains("friend-reading:"), "{question}");
    service.enable(false).await.unwrap();
    owner.will_say(true);
    service.enable(true).await.unwrap();
    wait("fresh grant asked", async || {
        give(8).await;
        count() > 0
    })
    .await;
    assert_eq!(count(), 1);
    owner.asked.lock().unwrap().clear();
    // Merely checking for the grant must never ask to sign a friend's file.
    use crate::friend_reading::LABEL;
    use crate::resident_mere_coop_identity::OwnerIdentity;
    use graphshell_host::{coop::Signer, invitation::InvitationParty};
    let party = ResidentParty::new(Arc::clone(other), other.wallet_dir().unwrap());
    let endpoint = party.carrier(LABEL).unwrap().public_key().to_bytes();
    let signer =
        OwnerIdentity::for_reading(Arc::clone(other), other.wallet_dir().unwrap(), &endpoint)
            .unwrap();
    let writer = signer.issuer(LABEL).unwrap();
    let master = enrolled.main.master_public_key().to_bytes();
    let held = || peer.host.reading_grant(master, writer, endpoint);
    wait("machine grant arrived", async || held().await.is_ok()).await;
    owner.was_asked(0);
    let file = issue().await.unwrap();
    owner.was_asked(1);
    let permission = Permission::open(&file).unwrap();
    permission.held_by(&reader, coop::now_ms()).unwrap();
    assert!(permission.machine.is_some());
    let end = permission.ends_at_ms();
    assert_eq!(Some(end), held().await.unwrap().certificate.expires_at_ms);
    assert!(end <= coop::now_ms() + 8 * 86_400_000);
    assert_eq!(permission.persona().unwrap(), master);
    assert!(permission.contact(None).is_ok());
    wait("renewed alongside the machine permit", async || {
        give(30).await;
        held()
            .await
            .is_ok_and(|g| g.certificate.expires_at_ms > Some(end))
    })
    .await;
    owner.was_asked(0);
    let here = enrolled.main.wallet_dir().unwrap();
    let before = enrolled
        .main
        .documents(&here, None)
        .unwrap()
        .persona
        .unwrap();
    let removal = list_without(identity.master_keypair(), &before, &peer.tag()).unwrap();
    other
        .take_persona_document(&other.wallet_dir().unwrap(), &removal)
        .unwrap();
    assert!(issue().await.is_err());
    assert!(service.status().await.issued.is_empty());
    owner.was_asked(0);
}

/// The same browser requests both a direct permission and one through a
/// machine. Only the latter serves pages during the withdrawal check.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "serves a browser; run by qualify-friend-read.mjs"]
async fn serves_a_browser_through_a_joined_machine() {
    use crate::door::page_reads::PageReads;
    use crate::friend_reading::LABEL;
    use crate::resident_mere_coop_identity::OwnerIdentity;
    use graphshell_host::{coop::Signer, invitation::InvitationParty};
    use smolweb_gateway::{network::Reach, read::ReadPolicy};
    use std::time::Duration;

    let dir = std::path::PathBuf::from(std::env::var_os("FRIEND_READING_DIR").unwrap());
    let enrolled = joined(0x48);
    let root = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x48; 32]);
    let (main, peer) = devices(&enrolled, &identity, root.path()).await;
    let mut config = ServerConfig::default();
    config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let server = Server::spawn(config).await.unwrap();
    let relay = format!("http://{}", server.http_addr().unwrap());
    let start = |device: &Device, name: &str| {
        let reads = PageReads::new(ReadPolicy {
            reach: Reach::AnyNetwork,
            ..ReadPolicy::default()
        });
        let service = FriendReading::new(
            Arc::clone(&device.custody),
            &root.path().join(name),
            vec![relay.parse().unwrap()],
            FriendReadingSettings::default(),
            Box::leak(Box::new(reads)),
        );
        service.use_graph(&device.host);
        service
    };
    let direct = start(&main, "direct");
    let service = start(&peer, "machine");
    let other = &peer.custody;
    let wallet = other.wallet_dir().unwrap();
    let party = ResidentParty::new(Arc::clone(other), wallet.clone());
    let endpoint = party.carrier(LABEL).unwrap().public_key().to_bytes();
    let signer = OwnerIdentity::for_reading(Arc::clone(other), wallet, &endpoint).unwrap();
    let writer = signer.issuer(LABEL).unwrap();
    let master = enrolled.main.master_public_key().to_bytes();
    direct.enable(true).await.unwrap();
    service.enable(true).await.unwrap();
    wait("machine grant", async || {
        main.host.key_paired_devices().await.unwrap();
        main.host.give_permits(8).await.unwrap();
        peer.host.key_paired_devices().await.unwrap();
        peer.host.reading_grant(master, writer, endpoint).await.is_ok()
    }).await;
    println!("serving");
    let request = dir.join("request.json");
    let mut issued = false;
    let mut withdrawn = false;
    while !dir.join("stop").exists() {
        if !issued && let Ok(asking) = std::fs::read(&request) {
            let file = direct.issue(&asking).await.unwrap();
            assert!(Permission::open(&file).unwrap().machine.is_none());
            std::fs::write(dir.join("direct.json"), file).unwrap();
            let file = service.issue(&asking).await.unwrap();
            assert!(Permission::open(&file).unwrap().machine.is_some());
            std::fs::write(dir.join("permission.part"), file).unwrap();
            std::fs::rename(dir.join("permission.part"), dir.join("permission.json")).unwrap();
            issued = true;
        }
        if !withdrawn && dir.join("withdraw").exists() {
            let issued = service.status().await.issued;
            assert_eq!(issued.len(), 1);
            service.withdraw(&issued[0].0).unwrap();
            std::fs::write(dir.join("withdrawn"), []).unwrap();
            withdrawn = true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    service.enable(false).await.unwrap();
    direct.enable(false).await.unwrap();
}
