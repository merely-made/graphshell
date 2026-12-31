use std::sync::Arc;
use std::time::Duration;

use murm_resolve::{LogAddress, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use personae::{DeviceKeyProvider, InMemoryDeviceKeys, InMemoryProvider, PersonaId};
use site_model::published_pages::{
    PageKeeperV1, PageRouteName, PendingKeeperOpV1, PublishedPagePrepareV1, PublishedPageStateV1,
};
use site_model::{Page, PublishedPageV1, PublishedSnapshotV1, SiteFormat};
use stickleback::edition::{
    ContentRef, EditionBody, EditionId, EditionKind, EditionLimits, EditionWriter, Provenance,
    SigningKey, edition_topic, verify_edition_chain,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::content::HeldContent;
use transport::{Alpn, BindIps, IrohTransport, Transport};

use super::keeper::{KEEPER_ALPN, KeeperReply, KeeperRequest, receive_paired_pages};
use super::{MemoryPageKeys, PublishedPagesService, PublishedPagesSettings, TorFixture};
use crate::resident_holder::{HOLDER_LABEL, HolderLaneSettings, OwnDeviceSettings, ResidentHolder, leave_with};
use crate::settings::hex32;
use crate::sync::paired_devices::pair;

fn snapshot_bytes(title: &str, body: &str) -> Vec<u8> {
    let metadata = Page {
        path: "index.scroll".into(),
        author: String::new(),
        language: "en".into(),
        classification: 0,
        published: String::new(),
        modified: String::new(),
        abstract_source: format!("# {title}\n"),
    };
    let source = format!("# {title}\n\n{body}\n").into_bytes();
    PublishedSnapshotV1 {
        version: 1,
        format: SiteFormat::Scroll,
        pages: [("/index.scroll".into(), PublishedPageV1 { metadata, source })].into(),
    }
    .encode()
    .unwrap()
}

fn private_clip() -> (stickleback::edition::EditionChain, Arc<HeldContent>) {
    let signer = SigningKey::generate();
    let content = Arc::new(HeldContent::new(b"private clip bytes".to_vec()));
    let body = EditionBody {
        kind: EditionKind::Site,
        content: ContentRef::Snapshot {
            digest: EditionId(content.digest()),
        },
        provenance: Provenance {
            source: "own-devices-private-clip".into(),
            created_ms: 1,
        },
        fork_of: None,
        hints: Vec::new(),
        sealed: None,
    };
    let edition = EditionWriter::new(signer.clone()).append(&body).unwrap();
    let key = signer.verifying_key();
    let chain =
        verify_edition_chain(key.as_bytes(), &[edition], EditionLimits::default()).unwrap();
    (chain, content)
}

async fn open_clip_holder(root: &std::path::Path) -> ResidentHolder {
    let settings = HolderLaneSettings {
        own_devices: OwnDeviceSettings {
            max_logs: 4,
            max_log_bytes: 64 * 1024,
            ..OwnDeviceSettings::default()
        },
        ..HolderLaneSettings::default()
    };
    let policy = HostPolicy {
        mdns: None,
        relay_urls: Vec::new(),
        bind: BindIps::LOOPBACK,
    };
    let persona = PersonaId::for_master(&[9; 32]);
    let keys = InMemoryDeviceKeys::from_seed([9; 32]);
    let key = keys.device_carrier(persona, HOLDER_LABEL).unwrap();
    ResidentHolder::open(root.join("clip-holder"), key, &settings, policy)
        .await
        .unwrap()
}

async fn announced_on_holder(holder: &ResidentHolder, log: [u8; 32], wait: Duration) -> bool {
    let seed = *SigningKey::generate().as_bytes();
    let carrier = IrohTransport::builder_from_seed_ref(&seed)
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let overlay = IrohOverlay::builder()
        .discovery()
        .mount(Arc::new(carrier))
        .await
        .unwrap();
    let topic = *edition_topic(&log).as_bytes();
    overlay
        .set_topics(overlay.local_peer_id(), &[topic])
        .await
        .unwrap();
    overlay.add_peer_ticket(holder.ticket()).await.unwrap();
    let resolver = Resolver::new().with(P2pandaAdapter::new(overlay));
    let address = LogAddress::new(log, "");
    tokio::time::timeout(wait, async {
        while resolver.resolve(&address, &[]).await.is_err() {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    })
    .await
    .is_ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_keeper_publishes_serves_while_author_closed_updates_stops_and_isolates_clips() {
    let temp = tempfile::tempdir().unwrap();
    let person = InMemoryProvider::from_seed([71; 32]);
    let (laptop, desk) = pair(&person, temp.path()).await;
    let desk_id = desk.host.node_id();
    let desk_hex = hex32(&desk_id);
    let desk_ticket = desk.host.ticket().await.unwrap();

    let laptop_tor = TorFixture::new(temp.path().join("laptop-tor"));
    let desk_tor = TorFixture::new(temp.path().join("desk-tor"));
    let laptop_keys = MemoryPageKeys::new();
    let desk_keys = MemoryPageKeys::new();
    let laptop_root = temp.path().join("laptop-pages");
    let desk_root = temp.path().join("desk-pages");

    let desk_service = Arc::new(tokio::sync::Mutex::new(
        PublishedPagesService::open_with_tor(
            desk_root.clone(),
            "Desk".into(),
            PublishedPagesSettings::default(),
            desk_keys.clone(),
            Some(desk_tor.provider()),
            None,
        )
        .await
        .unwrap(),
    ));
    desk_service
        .lock()
        .await
        .attach_personal_sync(desk.host.clone(), None);
    let mut receiving = tokio::spawn(receive_paired_pages(
        desk.host.clone(),
        Arc::clone(&desk_service),
    ));
    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut laptop_service = PublishedPagesService::open_with_tor(
        laptop_root.clone(),
        "Laptop".into(),
        PublishedPagesSettings::default(),
        laptop_keys.clone(),
        Some(laptop_tor.provider()),
        None,
    )
    .await
    .unwrap();
    laptop_service.attach_personal_sync(laptop.host.clone(), None);

    let first_snap = snapshot_bytes("Field Notes", "First saved version from laptop.");
    let published = laptop_service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                None,
                "Field Notes",
                PageKeeperV1::PairedDevice {
                    node_id: desk_hex.clone(),
                    label: "Desk".into(),
                },
                vec![PageRouteName::tor()],
                true,
                &first_snap,
            ),
            first_snap,
        )
        .await
        .unwrap();
    assert_eq!(published.state, PublishedPageStateV1::Reachable);
    assert_eq!(published.addresses.len(), 1);
    let keeper_onion = published.addresses[0].host.clone();
    let page_log = published.log.unwrap();

    // Desk never receives the signing key: it stores log.key (public 32-byte hex), editions.bin, snapshot.json.
    for entry in std::fs::read_dir(desk_root.join("keeper-pages")).unwrap() {
        let folder = entry.unwrap().path();
        let key_text = std::fs::read_to_string(folder.join("log.key")).unwrap();
        assert_eq!(key_text.trim(), hex32(&page_log));
    }

    // Close the laptop's published-pages service completely and read from the keeper's onion.
    laptop_service.shutdown().await;
    drop(laptop_service);
    let served_while_closed = desk_tor.get(&keeper_onion, "/").await.unwrap();
    assert!(
        served_while_closed.starts_with("HTTP/1.1 200")
            && served_while_closed.contains("First saved version from laptop."),
        "{served_while_closed}"
    );

    // An unpaired device's request on KEEPER_ALPN is refused.
    let stranger_seed = *SigningKey::generate().as_bytes();
    let stranger = IrohTransport::builder_from_seed_ref(&stranger_seed)
        .loopback()
        .alpns(vec![Alpn::new(KEEPER_ALPN)])
        .bind()
        .await
        .unwrap();
    let desk_peer = stranger.add_peer_ticket(&desk_ticket).await.unwrap();
    if let Ok(mut stream) = stranger.connect(desk_peer, Alpn::new(KEEPER_ALPN)).await {
        let forged = KeeperRequest::Stop {
            page_id: published.id.clone(),
        };
        let _ = stream
            .write_all(&chirograph::wire::encode(&forged).unwrap())
            .await;
        let _ = stream.shutdown().await;
        let mut buf = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut buf)).await;
        if let Ok(reply) = chirograph::wire::decode::<KeeperReply>(&buf) {
            panic!("stranger received keeper reply: {reply:?}");
        }
    }
    let still_up = desk_tor.get(&keeper_onion, "/").await.unwrap();
    assert!(still_up.starts_with("HTTP/1.1 200"), "{still_up}");

    // Private clip left on Desk via own_devices is never served on any onion, and the public page
    // is never announced on Desk's own_devices holder.
    let clip = private_clip();
    let clip_log = *clip.0.key();
    let work = tokio::task::LocalSet::new();
    work.run_until(async {
        let holder = open_clip_holder(temp.path()).await;
        let clip_recv = tokio::spawn(holder.receive_from(desk.host.clone()).unwrap());
        leave_with(&laptop.host, desk_id, &clip.0, clip.1.clone())
            .await
            .unwrap();
        assert!(announced_on_holder(&holder, clip_log, Duration::from_secs(20)).await);
        assert!(!announced_on_holder(&holder, page_log, Duration::from_secs(2)).await);
        let clip_over_onion = desk_tor
            .get(&keeper_onion, &format!("/{}/", hex32(&clip_log)))
            .await
            .unwrap();
        assert!(
            clip_over_onion.starts_with("HTTP/1.1 404"),
            "{clip_over_onion}"
        );
        holder.close().await.unwrap();
        let _ = clip_recv.await;
    })
    .await;

    // Reopen laptop service, update the page, and confirm Desk keeps the same onion address.
    let mut laptop_service = PublishedPagesService::open_with_tor(
        laptop_root.clone(),
        "Laptop".into(),
        PublishedPagesSettings::default(),
        laptop_keys.clone(),
        Some(laptop_tor.provider()),
        None,
    )
    .await
    .unwrap();
    laptop_service.attach_personal_sync(laptop.host.clone(), None);

    let second_snap = snapshot_bytes("Field Notes", "Second edition pushed to Desk.");
    let updated = laptop_service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some(published.id.clone()),
                "Field Notes",
                PageKeeperV1::PairedDevice {
                    node_id: desk_hex.clone(),
                    label: "Desk".into(),
                },
                vec![PageRouteName::tor()],
                true,
                &second_snap,
            ),
            second_snap,
        )
        .await
        .unwrap();
    assert_eq!(updated.addresses[0].host, keeper_onion);
    assert_eq!(updated.edition, Some(1));
    let updated_html = desk_tor.get(&keeper_onion, "/").await.unwrap();
    assert!(
        updated_html.contains("Second edition pushed to Desk."),
        "{updated_html}"
    );

    // Simulate keeper unreachable: stop Desk's keeper listener, queue update and stop, then flush.
    receiving.abort();
    let _ = receiving.await;
    desk.host
        .stage_transport()
        .stop_accepting(&Alpn::new(KEEPER_ALPN));

    let third_snap = snapshot_bytes("Field Notes", "Third edition queued while Desk sleeps.");
    let queued_update = laptop_service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some(published.id.clone()),
                "Field Notes",
                PageKeeperV1::PairedDevice {
                    node_id: desk_hex.clone(),
                    label: "Desk".into(),
                },
                vec![PageRouteName::tor()],
                true,
                &third_snap,
            ),
            third_snap,
        )
        .await
        .unwrap();
    assert!(matches!(
        queued_update.state,
        PublishedPageStateV1::KeeperNotAnswering {
            ref computer,
            pending: Some(PendingKeeperOpV1::Update),
            ..
        } if computer == "Desk"
    ));

    let queued_stop = laptop_service.stop(&published.id).await.unwrap();
    assert!(matches!(
        queued_stop.state,
        PublishedPageStateV1::KeeperNotAnswering {
            ref computer,
            pending: Some(PendingKeeperOpV1::Stop),
            ..
        } if computer == "Desk"
    ));

    // Desk returns; flushing applies the queued stop and takes Desk's onion down.
    receiving = tokio::spawn(receive_paired_pages(
        desk.host.clone(),
        Arc::clone(&desk_service),
    ));
    tokio::time::sleep(Duration::from_millis(50)).await;
    laptop_service.sync_paired_keepers().await;
    let after_sync = laptop_service
        .status()
        .await
        .pages
        .into_iter()
        .find(|p| p.id == published.id)
        .unwrap();
    assert_eq!(after_sync.state, PublishedPageStateV1::Stopped);
    assert!(desk_tor.get(&keeper_onion, "/").await.is_err());

    receiving.abort();
    let _ = receiving.await;
    desk.host
        .stage_transport()
        .stop_accepting(&Alpn::new(KEEPER_ALPN));
    laptop_service.shutdown().await;
    drop(laptop_service);
    desk_service.lock().await.shutdown().await;
    drop(desk_service);
    laptop.stop().await;
    desk.stop().await;
}
