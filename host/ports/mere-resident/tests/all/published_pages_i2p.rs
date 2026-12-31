use std::sync::Arc;
use std::time::Duration;

use mere_resident::resident_holder::{I2pRouter, I2pSettings};
use mere_resident::resident_pages::{
    I2pOpener, MemoryPageKeys, PublishedPagesService, PublishedPagesSettings, TorFixture,
};
use mere_resident::settings::hex32;
use site_model::published_pages::{PageKeeperV1, PageRouteName, PublishedPagePrepareV1};
use transport::i2p::fixture::SamFixture;

use super::published_pages::scroll_snapshot;
use super::release_i2p::{fetch_http_over_i2p, open_client_session};

async fn get_i2p(
    session: &transport::i2p::I2pSession,
    dest: &str,
    path: &str,
    timeout: Duration,
) -> String {
    let first = fetch_http_over_i2p(session, dest, path, timeout).await;
    if first.starts_with("HTTP/1.1 307")
        && let Some(loc) = first
            .lines()
            .find_map(|l| l.strip_prefix("location: ").or_else(|| l.strip_prefix("Location: ")))
            .map(str::trim)
            .filter(|l| l.starts_with('/'))
    {
        return fetch_http_over_i2p(session, dest, loc, timeout).await;
    }
    first
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn i2p_and_dual_route_pages_use_distinct_destinations_isolate_stops_and_delete_keys() {
    let sam = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pages-i2p");
    let tor = TorFixture::new(temp.path().join("tor-keys"));
    let router = I2pRouter::open(
        temp.path().join("router"),
        &I2pSettings::external(sam.bridge().addr()),
    )
    .unwrap();
    let opener_router = router.clone();
    let opener: I2pOpener = Arc::new(move || Ok(opener_router.clone()));
    let keys = MemoryPageKeys::new();

    let mut service = PublishedPagesService::open_with_tor(
        root.clone(),
        "Host".into(),
        PublishedPagesSettings::default(),
        keys.clone(),
        Some(tor.provider()),
        Some(opener.clone()),
    )
    .await
    .unwrap();

    let snap_one = scroll_snapshot("River", "Current past the reeds.", "");
    let one = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                None,
                "River",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::i2p()],
                true,
                &snap_one,
            ),
            snap_one,
        )
        .await
        .unwrap();
    let snap_two = scroll_snapshot("Meadow", "Clover after rain.", "");
    let two = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                None,
                "Meadow",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::tor(), PageRouteName::i2p()],
                true,
                &snap_two,
            ),
            snap_two,
        )
        .await
        .unwrap();

    for target_id in [&one.id, &two.id] {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let st = service.status().await;
                let p = st.pages.iter().find(|p| &p.id == target_id).unwrap();
                if p.addresses
                    .iter()
                    .find(|a| a.route == PageRouteName::i2p())
                    .is_some_and(|a| a.reachable)
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
    }

    let b32_one = one.addresses[0].host.clone();
    let onion_two = two
        .addresses
        .iter()
        .find(|a| a.route == PageRouteName::tor())
        .unwrap()
        .host
        .clone();
    let b32_two = two
        .addresses
        .iter()
        .find(|a| a.route == PageRouteName::i2p())
        .unwrap()
        .host
        .clone();
    assert_ne!(b32_one, b32_two);
    assert!(b32_one.ends_with(".b32.i2p") && b32_two.ends_with(".b32.i2p"));

    let browser = open_client_session(sam.bridge(), Duration::from_secs(5)).await;
    let html_one = get_i2p(&browser, &b32_one, "/", Duration::from_secs(5)).await;
    assert!(
        html_one.starts_with("HTTP/1.1 200") && html_one.contains("Current past the reeds."),
        "{html_one}"
    );
    let cross = get_i2p(
        &browser,
        &b32_one,
        &format!("/{}/", hex32(&two.log.unwrap())),
        Duration::from_secs(5),
    )
    .await;
    assert!(cross.starts_with("HTTP/1.1 404"), "{cross}");

    // Update I2P page: destination stays the same, content updates.
    let snap_one_v2 = scroll_snapshot("River", "Kingfisher on the alder branch.", "");
    let updated_one = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some(one.id.clone()),
                "River",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::i2p()],
                true,
                &snap_one_v2,
            ),
            snap_one_v2,
        )
        .await
        .unwrap();
    assert_eq!(updated_one.addresses[0].host, b32_one);
    let html_updated = get_i2p(&browser, &b32_one, "/", Duration::from_secs(5)).await;
    assert!(html_updated.contains("Kingfisher on the alder branch."));

    // Dual-route page: stopping Tor leaves I2P up; restarting and stopping I2P leaves Tor up.
    service
        .stop_route(&two.id, &PageRouteName::tor())
        .await
        .unwrap();
    assert!(tor.get(&onion_two, "/").await.is_err());
    let still_i2p = get_i2p(&browser, &b32_two, "/", Duration::from_secs(5)).await;
    assert!(
        still_i2p.starts_with("HTTP/1.1 200") && still_i2p.contains("Clover after rain."),
        "{still_i2p}"
    );

    // Restart preserves both I2P destinations.
    drop(browser);
    service.shutdown().await;
    drop(service);
    let mut reopened = PublishedPagesService::open_with_tor(
        root.clone(),
        "Host".into(),
        PublishedPagesSettings::default(),
        keys,
        Some(tor.provider()),
        Some(opener),
    )
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let st = reopened.status().await;
            if st
                .pages
                .iter()
                .all(|p| p.addresses.iter().all(|a| a.reachable))
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    reopened
        .stop_route(&two.id, &PageRouteName::i2p())
        .await
        .unwrap();
    assert!(
        tor.get(&onion_two, "/")
            .await
            .unwrap()
            .contains("Clover after rain.")
    );

    // Remove deletes the I2P key file as well.
    let i2p_key_file = root.join("pages").join(&one.id).join("i2p/web.key");
    assert!(i2p_key_file.is_file());
    reopened.remove(&one.id).await.unwrap();
    assert!(!i2p_key_file.exists());
    assert!(!root.join("pages").join(&one.id).exists());

    reopened.shutdown().await;
    router.shutdown().await.unwrap();
    sam.shutdown().await;
}
