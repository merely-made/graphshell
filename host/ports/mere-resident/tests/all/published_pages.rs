use std::sync::Arc;
use std::time::Duration;

use chirograph::{
    CarrierRequestBody, CarrierResponseBody, IntentInvocation, IntentResult, PortableCardV1,
    ProjectionRequest, ProjectionSession, ProtocolVersion,
};
use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use graphshell_door::projection::AppBrokerClient;
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use mere_resident::door::app_broker::{AppEndpointCatalog, serve_app_broker};
use mere_resident::resident_pages::{
    MISSING_TOR_FEATURE, MemoryPageKeys, PublishedPagesEndpoint, PublishedPagesService,
    PublishedPagesSettings, TorFixture, VAULT_LOCKED_MESSAGE,
};
use mere_resident::settings::hex32;
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::{AppDeclaration, NamePattern};
use sceno::{Arrangement, InstanceId, Score};
use scenotime::{Revision, SceneEpoch};
use site_model::published_pages::{
    MAX_PUBLISHED_PAGE_UPLOAD_CHUNK_BYTES, PUBLISHED_PAGES_CHUNK_INTENT,
    PUBLISHED_PAGES_COMMIT_INTENT, PUBLISHED_PAGES_PREPARE_INTENT, PUBLISHED_PAGES_ROUTE,
    PUBLISHED_PAGES_SESSION, PUBLISHED_PAGES_START_INTENT, PUBLISHED_PAGES_STOP_INTENT,
    PageKeeperV1, PageRouteName, PublishedPageActionV1, PublishedPageChunkV1,
    PublishedPagePrepareV1, PublishedPageStateV1, PublishedPagesStatusV1,
};
use site_model::{Page, PublishedPageV1, PublishedSnapshotV1, SiteFormat};
use stickleback::edition::{EditionLimits, decode_evidence, verify_edition_chain};

use super::blob_door::{resident_host, socket};

pub(super) fn scroll_snapshot(title: &str, body: &str, author: &str) -> Vec<u8> {
    let metadata = Page {
        path: "index.scroll".into(),
        author: author.into(),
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

fn http_body(response: &str) -> &str {
    response
        .split_once("\r\n\r\n")
        .map_or("", |(_, body)| body)
}

async fn read_door_status(client: &mut AppBrokerClient) -> PublishedPagesStatusV1 {
    let snapshot = client
        .snapshot(ProjectionRequest {
            version: ProtocolVersion::V1,
            session: ProjectionSession(PUBLISHED_PAGES_SESSION.into()),
            score: Score::new(Arrangement::Spiral(Default::default())),
        })
        .await
        .unwrap();
    let offer = snapshot
        .presentation
        .offers
        .values()
        .flatten()
        .next()
        .unwrap();
    let card_bytes = client
        .resource(snapshot.session.clone(), offer.resource)
        .await
        .unwrap();
    let card: PortableCardV1 = serde_json::from_slice(&card_bytes).unwrap();
    let status_bytes = client
        .resource(snapshot.session, card.media[0])
        .await
        .unwrap();
    PublishedPagesStatusV1::decode_json(&status_bytes).unwrap()
}

async fn invoke_cbor<T: serde::Serialize>(
    client: &mut AppBrokerClient,
    intent: &str,
    payload: &T,
) -> IntentResult {
    let reply = client
        .request_body(CarrierRequestBody::Intent(IntentInvocation {
            session: ProjectionSession(PUBLISHED_PAGES_SESSION.into()),
            target: InstanceId(0),
            intent: intent.into(),
            observed_epoch: SceneEpoch(1),
            observed_revision: Revision(1),
            payload: chirograph::wire::encode(payload).unwrap(),
        }))
        .await
        .unwrap();
    match reply {
        CarrierResponseBody::Intent(result) => result,
        other => panic!("unexpected intent response: {other:?}"),
    }
}

async fn upload_via_door(
    client: &mut AppBrokerClient,
    prepare: &PublishedPagePrepareV1,
    snapshot: &[u8],
) {
    assert_eq!(
        invoke_cbor(client, PUBLISHED_PAGES_PREPARE_INTENT, prepare).await,
        IntentResult::Accepted
    );
    for (index, chunk) in snapshot
        .chunks(MAX_PUBLISHED_PAGE_UPLOAD_CHUNK_BYTES)
        .enumerate()
    {
        assert_eq!(
            invoke_cbor(
                client,
                PUBLISHED_PAGES_CHUNK_INTENT,
                &PublishedPageChunkV1 {
                    index: index as u32,
                    bytes: chunk.to_vec(),
                },
            )
            .await,
            IntentResult::Accepted
        );
    }
    assert_eq!(
        invoke_cbor(client, PUBLISHED_PAGES_COMMIT_INTENT, &()).await,
        IntentResult::Accepted
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_pages_serve_independently_over_tor_keep_addresses_lock_safely_and_expose_clean_evidence()
{
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pages-root");
    let tor = TorFixture::new(temp.path().join("tor-keys"));
    let keys = MemoryPageKeys::new();

    let service = Arc::new(tokio::sync::Mutex::new(
        PublishedPagesService::open_with_tor(
            root.clone(),
            "SecretStudyHost".into(),
            PublishedPagesSettings::default(),
            keys.clone(),
            Some(tor.provider()),
            None,
        )
        .await
        .unwrap(),
    ));

    // Serve through the declared published-pages-v1 application route.
    let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
    let route = catalog
        .update(|cat| PublishedPagesEndpoint::register(Arc::clone(&service), cat))
        .await
        .unwrap();
    let grants = AppRouteGrants::new(AllowedAppRoutes::new([(
        AppId::new("turnstone"),
        route,
    )]));
    let (endpoint, _guard) = socket();
    let serving_ep = endpoint.clone();
    let broker = tokio::spawn(async move {
        let _ = serve_app_broker(&serving_ep, resident_host(), grants, 60_000, None, catalog).await;
    });

    let declaration = AppDeclaration {
        routes: vec![NamePattern::exact(PUBLISHED_PAGES_ROUTE)],
        ..AppDeclaration::default()
    };
    let mut door = loop {
        match AppBrokerClient::open_declared_route_at(
            &endpoint,
            AppId::new("turnstone"),
            AppRouteId::new(PUBLISHED_PAGES_ROUTE).unwrap(),
            declaration.clone(),
        )
        .await
        {
            Ok(mut client) => {
                client.open_session().await.unwrap();
                break client;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    };

    // Metadata hygiene: non-empty author is refused before signing/serving.
    let bad_bytes = scroll_snapshot("Leaky", "Text", "Alice Persona");
    let bad_prepare = PublishedPagePrepareV1::for_snapshot(
        None,
        "Leaky",
        PageKeeperV1::ThisComputer,
        vec![PageRouteName::tor()],
        true,
        &bad_bytes,
    );
    assert_eq!(
        invoke_cbor(&mut door, PUBLISHED_PAGES_PREPARE_INTENT, &bad_prepare).await,
        IntentResult::Accepted
    );
    assert_eq!(
        invoke_cbor(
            &mut door,
            PUBLISHED_PAGES_CHUNK_INTENT,
            &PublishedPageChunkV1 {
                index: 0,
                bytes: bad_bytes,
            },
        )
        .await,
        IntentResult::Accepted
    );
    assert!(matches!(
        invoke_cbor(&mut door, PUBLISHED_PAGES_COMMIT_INTENT, &()).await,
        IntentResult::Rejected { .. }
    ));

    // Publish two distinct pages via the endpoint.
    let snap_one = scroll_snapshot("Morning Walks", "Frost on the canal towpath.", "");
    let prep_one = PublishedPagePrepareV1::for_snapshot(
        None,
        "Morning Walks",
        PageKeeperV1::ThisComputer,
        vec![PageRouteName::tor()],
        true,
        &snap_one,
    );
    upload_via_door(&mut door, &prep_one, &snap_one).await;

    let snap_two = scroll_snapshot("Bread Recipe", "Five hundred grams of flour.", "");
    let prep_two = PublishedPagePrepareV1::for_snapshot(
        None,
        "Bread Recipe",
        PageKeeperV1::ThisComputer,
        vec![PageRouteName::tor()],
        true,
        &snap_two,
    );
    upload_via_door(&mut door, &prep_two, &snap_two).await;

    let status = read_door_status(&mut door).await;
    assert_eq!(status.pages.len(), 2);
    let one = status
        .pages
        .iter()
        .find(|p| p.title == "Morning Walks")
        .unwrap()
        .clone();
    let two = status
        .pages
        .iter()
        .find(|p| p.title == "Bread Recipe")
        .unwrap()
        .clone();
    assert_eq!(one.state, PublishedPageStateV1::Reachable);
    assert_eq!(two.state, PublishedPageStateV1::Reachable);
    let onion_one = one.addresses[0].host.clone();
    let onion_two = two.addresses[0].host.clone();
    let log_one = one.log.unwrap();
    let log_two = two.log.unwrap();
    assert_ne!(onion_one, onion_two);
    assert_ne!(log_one, log_two);

    // Each address serves its own page at / and answers 404 for the other's log.
    let html_one = tor.get(&onion_one, "/").await.unwrap();
    assert!(
        html_one.starts_with("HTTP/1.1 200") && html_one.contains("Frost on the canal towpath."),
        "{html_one}"
    );
    let html_two = tor.get(&onion_two, "/").await.unwrap();
    assert!(
        html_two.starts_with("HTTP/1.1 200") && html_two.contains("Five hundred grams of flour."),
        "{html_two}"
    );
    let cross_one = tor
        .get(&onion_one, &format!("/{}/", hex32(&log_two)))
        .await
        .unwrap();
    assert!(cross_one.starts_with("HTTP/1.1 404"), "{cross_one}");
    let cross_two = tor
        .get(&onion_two, &format!("/{}/", hex32(&log_one)))
        .await
        .unwrap();
    assert!(cross_two.starts_with("HTTP/1.1 404"), "{cross_two}");

    // Public evidence contains zero hints, zero computer name, zero persona.
    let release_resp = tor
        .get(&onion_one, &format!("/{}/release.json", hex32(&log_one)))
        .await
        .unwrap();
    assert!(release_resp.starts_with("HTTP/1.1 200"), "{release_resp}");
    let release_body = http_body(&release_resp);
    let gateway_resp = tor.get(&onion_one, "/gateway.json").await.unwrap();
    let gateway_body = http_body(&gateway_resp);
    let snapshot_resp = tor
        .get(&onion_one, &format!("/{}/snapshot.json", hex32(&log_one)))
        .await
        .unwrap();
    let snapshot_body = http_body(&snapshot_resp);
    for public_text in [http_body(&html_one), release_body, gateway_body, snapshot_body] {
        assert!(
            !public_text.contains("SecretStudyHost"),
            "computer name leaked into public output: {public_text}"
        );
        assert!(
            !public_text.contains("Alice"),
            "persona leaked into public output: {public_text}"
        );
        assert!(
            !public_text.contains("peer:") && !public_text.contains("hints"),
            "holder hints leaked into public output: {public_text}"
        );
    }
    let raw_editions = std::fs::read(root.join("pages").join(&one.id).join("editions.bin")).unwrap();
    let decoded_editions = decode_evidence(&raw_editions, EditionLimits::default()).unwrap();
    assert_eq!(decoded_editions.len(), 1);
    let verified_chain =
        verify_edition_chain(&log_one, &decoded_editions, EditionLimits::default()).unwrap();
    assert!(verified_chain.head().body.hints.is_empty());
    assert_eq!(
        verified_chain.head().body.provenance.source,
        "djinn/published-page"
    );
    if let Ok(dump_path) = std::env::var("GRAPHSHELL_CAPTURE_EVIDENCE") {
        if let Some(parent) = std::path::Path::new(&dump_path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let report = format!(
            "=== GET / (followed 307 -> /{log_hex}/) ===\n{html_one}\n\n\
             === GET /gateway.json ===\n{gateway_body}\n\n\
             === GET /{log_hex}/release.json ===\n{release_body}\n\n\
             === GET /{log_hex}/snapshot.json ===\n{snapshot_body}\n\n\
             === Decoded /{log_hex}/editions.bin ===\n{editions_dbg:#?}\n",
            log_hex = hex32(&log_one),
            editions_dbg = verified_chain.head(),
        );
        std::fs::write(dump_path, report).unwrap();
    }

    // Update page 1: content and edition sequence change, onion address stays the same.
    let snap_one_v2 = scroll_snapshot("Morning Walks", "Sun broke through by nine.", "");
    let update_one = PublishedPagePrepareV1::for_snapshot(
        Some(one.id.clone()),
        "Morning Walks",
        PageKeeperV1::ThisComputer,
        vec![PageRouteName::tor()],
        true,
        &snap_one_v2,
    );
    upload_via_door(&mut door, &update_one, &snap_one_v2).await;
    let after_update = read_door_status(&mut door)
        .await
        .pages
        .into_iter()
        .find(|p| p.id == one.id)
        .unwrap();
    assert_eq!(after_update.addresses[0].host, onion_one);
    assert_eq!(after_update.edition, Some(1));
    let updated_html = tor.get(&onion_one, "/").await.unwrap();
    assert!(
        updated_html.contains("Sun broke through by nine.")
            && !updated_html.contains("Frost on the canal towpath."),
        "{updated_html}"
    );

    // Locked vault: serving continues, publishing/updating fails with plain VAULT_LOCKED_MESSAGE.
    keys.set_locked(true);
    let while_locked = tor.get(&onion_one, "/").await.unwrap();
    assert!(while_locked.starts_with("HTTP/1.1 200"));
    assert_eq!(
        invoke_cbor(&mut door, PUBLISHED_PAGES_PREPARE_INTENT, &update_one).await,
        IntentResult::Rejected {
            reason: VAULT_LOCKED_MESSAGE.into()
        }
    );
    keys.set_locked(false);

    // Stop page 1: page 1 becomes unreachable, page 2 stays up.
    assert_eq!(
        invoke_cbor(
            &mut door,
            PUBLISHED_PAGES_STOP_INTENT,
            &PublishedPageActionV1 {
                page_id: one.id.clone()
            },
        )
        .await,
        IntentResult::Accepted
    );
    assert!(tor.get(&onion_one, "/").await.is_err());
    assert!(
        tor.get(&onion_two, "/")
            .await
            .unwrap()
            .starts_with("HTTP/1.1 200")
    );

    // Start page 1 again even while the vault is locked: keeps the same address.
    keys.set_locked(true);
    assert_eq!(
        invoke_cbor(
            &mut door,
            PUBLISHED_PAGES_START_INTENT,
            &PublishedPageActionV1 {
                page_id: one.id.clone()
            },
        )
        .await,
        IntentResult::Accepted
    );
    let resumed_html = tor.get(&onion_one, "/").await.unwrap();
    assert!(resumed_html.contains("Sun broke through by nine."));
    keys.set_locked(false);

    drop(door);
    broker.abort();
    let _ = broker.await;

    // Restart Djinn's service: both running pages come back at the exact same onion addresses.
    service.lock().await.shutdown().await;
    drop(service);
    let mut reopened = PublishedPagesService::open_with_tor(
        root.clone(),
        "SecretStudyHost".into(),
        PublishedPagesSettings::default(),
        keys.clone(),
        Some(tor.provider()),
        None,
    )
    .await
    .unwrap();
    let reopened_status = reopened.status().await;
    let r_one = reopened_status
        .pages
        .iter()
        .find(|p| p.id == one.id)
        .unwrap();
    let r_two = reopened_status
        .pages
        .iter()
        .find(|p| p.id == two.id)
        .unwrap();
    assert_eq!(r_one.addresses[0].host, onion_one);
    assert_eq!(r_two.addresses[0].host, onion_two);
    assert!(
        tor.get(&onion_one, "/")
            .await
            .unwrap()
            .contains("Sun broke through by nine.")
    );
    assert!(
        tor.get(&onion_two, "/")
            .await
            .unwrap()
            .contains("Five hundred grams of flour.")
    );

    // Remove page 1: deletes both the page folder and its onion key.
    let nick_one = format!("page-{}", one.id);
    assert!(tor.has_key(&nick_one));
    reopened.remove(&one.id).await.unwrap();
    assert!(!root.join("pages").join(&one.id).exists());
    assert!(!tor.has_key(&nick_one));
    assert!(tor.get(&onion_one, "/").await.is_err());

    // Tamper with page 2's snapshot on disk and reopen: tampered snapshot is refused.
    reopened.shutdown().await;
    drop(reopened);
    std::fs::write(
        root.join("pages").join(&two.id).join("snapshot.json"),
        scroll_snapshot("Bread Recipe", "Tampered text!", ""),
    )
    .unwrap();
    let mut tampered = PublishedPagesService::open_with_tor(
        root.clone(),
        "SecretStudyHost".into(),
        PublishedPagesSettings::default(),
        keys,
        Some(tor.provider()),
        None,
    )
    .await
    .unwrap();
    let t_two = tampered
        .status()
        .await
        .pages
        .into_iter()
        .find(|p| p.id == two.id)
        .unwrap();
    assert!(matches!(t_two.state, PublishedPageStateV1::NotReachable { .. }));
    assert!(tor.get(&onion_two, "/").await.is_err());
    assert!(tampered.start(&two.id).await.is_err());
    tampered.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_tor_provider_route_list_reports_tor_unavailable() {
    let temp = tempfile::tempdir().unwrap();
    let service = PublishedPagesService::open_with_tor(
        temp.path().join("pages"),
        "Host".into(),
        PublishedPagesSettings::default(),
        MemoryPageKeys::new(),
        None,
        None,
    )
    .await
    .unwrap();
    let status = service.status().await;
    let tor_offer = status
        .offered_routes
        .iter()
        .find(|r| r.route == PageRouteName::tor())
        .unwrap();
    assert!(!tor_offer.available);
    assert_eq!(
        tor_offer.unavailable_reason.as_deref(),
        Some(MISSING_TOR_FEATURE)
    );
}

#[cfg(feature = "tor")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn embedded_tor_remove_deletes_real_arti_onion_key_from_keystore() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pages-arti");
    let mut service = PublishedPagesService::open(
        root.clone(),
        "Host".into(),
        PublishedPagesSettings::default(),
        MemoryPageKeys::new(),
        None,
    )
    .await
    .unwrap();
    let arti_snap_1 = scroll_snapshot("Key Removal", "Check Arti keystore deletion.", "");
    let page = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some("p_arti_key_check".into()),
                "Key Removal",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::tor()],
                false,
                &arti_snap_1,
            ),
            arti_snap_1,
        )
        .await
        .unwrap();
    let first_onion = page.addresses[0].host.clone();
    let keystore_dir = root.join("tor/state/keystore/hss/page-p_arti_key_check");
    assert!(keystore_dir.exists());

    service.remove(&page.id).await.unwrap();
    assert!(!keystore_dir.exists());
    assert!(!root.join("pages").join(&page.id).exists());

    let arti_snap_2 = scroll_snapshot("Key Removal", "Re-created with a fresh onion key.", "");
    let fresh = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some("p_arti_key_check".into()),
                "Key Removal",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::tor()],
                false,
                &arti_snap_2,
            ),
            arti_snap_2,
        )
        .await
        .unwrap();
    assert_ne!(fresh.addresses[0].host, first_onion);
    service.remove(&fresh.id).await.unwrap();
    service.shutdown().await;
}
