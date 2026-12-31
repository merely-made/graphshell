use std::sync::Arc;
use std::time::Duration;

use mere_resident::resident_holder::{I2pRouter, I2pSettings};
use mere_resident::resident_pages::{
    I2pOpener, MemoryPageKeys, PublishedPagesService, PublishedPagesSettings,
};
use murm_tor::{EmbeddedTor, WEB_PORT};
use site_model::published_pages::{
    PageKeeperV1, PageRouteName, PublishedPagePrepareV1, PublishedPageStateV1,
};
use site_model::{Page, PublishedPageV1, PublishedSnapshotV1, SiteFormat};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::release_i2p::{fetch_http_over_i2p, open_client_session};

fn live_snapshot(title: &str, body: &str) -> Vec<u8> {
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

async fn fetch_tor_raw(tor: &EmbeddedTor, onion: &str, path: &str) -> Option<String> {
    let attempt = tokio::time::timeout(Duration::from_secs(60), async {
        let mut stream = tor.connect(onion, WEB_PORT).await.ok()?;
        let ask = format!("GET {path} HTTP/1.1\r\nhost: {onion}\r\nconnection: close\r\n\r\n");
        stream.write_all(ask.as_bytes()).await.ok()?;
        stream.flush().await.ok()?;
        let mut raw = Vec::new();
        let _ = stream.read_to_end(&mut raw).await;
        String::from_utf8(raw).ok().filter(|s| !s.is_empty())
    });
    attempt.await.ok().flatten()
}

async fn fetch_tor_once(tor: &EmbeddedTor, onion: &str, path: &str) -> Option<String> {
    let first = fetch_tor_raw(tor, onion, path).await?;
    if first.starts_with("HTTP/1.1 307")
        && let Some(loc) = first
            .lines()
            .find_map(|l| l.strip_prefix("location: ").or_else(|| l.strip_prefix("Location: ")))
            .map(str::trim)
            .filter(|l| l.starts_with('/'))
    {
        return fetch_tor_raw(tor, onion, loc).await;
    }
    Some(first)
}

async fn fetch_tor_until(tor: &EmbeddedTor, onion: &str, path: &str, expected: &str) -> String {
    tokio::time::timeout(Duration::from_secs(420), async {
        loop {
            if let Some(answer) = fetch_tor_once(tor, onion, path).await
                && answer.starts_with("HTTP/1.1 200")
                && answer.contains(expected)
            {
                return answer;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    })
    .await
    .expect("live Tor published page answered with expected text")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "uses the live Tor and I2P networks"]
async fn live_published_page_serves_updates_stops_and_resumes_over_tor_and_i2p() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("pages");
    let router =
        I2pRouter::open(temp.path().join("i2p-router"), &I2pSettings::default()).unwrap();
    let opener_router = router.clone();
    let opener: I2pOpener = Arc::new(move || Ok(opener_router.clone()));
    let keys = MemoryPageKeys::new();

    let mut service = PublishedPagesService::open(
        root,
        "TestProfileHost".into(),
        PublishedPagesSettings::default(),
        keys,
        Some(opener),
    )
    .await
    .unwrap();

    let snap_v1 = live_snapshot("Lantern Test", "First live edition on test keys.");
    let published = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                None,
                "Lantern Test",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::tor(), PageRouteName::i2p()],
                true,
                &snap_v1,
            ),
            snap_v1,
        )
        .await
        .unwrap();

    let onion = published
        .addresses
        .iter()
        .find(|a| a.route == PageRouteName::tor())
        .unwrap()
        .host
        .clone();
    let b32 = published
        .addresses
        .iter()
        .find(|a| a.route == PageRouteName::i2p())
        .unwrap()
        .host
        .clone();

    // Wait for both routes to report reachable.
    tokio::time::timeout(Duration::from_secs(420), async {
        loop {
            let st = service.status().await;
            let page = st.pages.iter().find(|p| p.id == published.id).unwrap();
            let tor_ok = page
                .addresses
                .iter()
                .any(|a| a.route == PageRouteName::tor() && a.reachable);
            let i2p_ok = page
                .addresses
                .iter()
                .any(|a| a.route == PageRouteName::i2p() && a.reachable);
            if tor_ok && i2p_ok {
                return;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
    .await
    .expect("both live Tor and live I2P routes became reachable");

    // Read over a separate Tor client.
    let tor_reader = EmbeddedTor::open(temp.path().join("tor-reader")).unwrap();
    let tor_html =
        fetch_tor_until(&tor_reader, &onion, "/", "First live edition on test keys.").await;
    assert!(!tor_html.contains("TestProfileHost"));

    let page_path = format!("/{}/", mere_resident::settings::hex32(&published.log.unwrap()));
    // Read over a separate I2P client router and session.
    let reader_router = murm_i2p::EmbeddedRouter::start(murm_i2p::RouterConfig::new(
        temp.path().join("i2p-reader"),
        murm_i2p::Transit::Off,
        false,
    ))
    .await
    .unwrap();
    let i2p_reader = open_client_session(reader_router.bridge(), Duration::from_secs(300)).await;
    let i2p_html = tokio::time::timeout(Duration::from_secs(240), async {
        loop {
            let root_reply =
                fetch_http_over_i2p(&i2p_reader, &b32, "/", Duration::from_secs(45)).await;
            let reply = if root_reply.starts_with("HTTP/1.1 307") {
                fetch_http_over_i2p(&i2p_reader, &b32, &page_path, Duration::from_secs(45)).await
            } else {
                root_reply
            };
            if reply.starts_with("HTTP/1.1 200")
                && reply.contains("First live edition on test keys.")
            {
                return reply;
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    })
    .await
    .expect("live I2P published page answered");
    assert!(!i2p_html.contains("TestProfileHost"));

    // Update and verify both routes keep their addresses and serve the new edition.
    let snap_v2 = live_snapshot("Lantern Test", "Updated live edition on test keys.");
    let updated = service
        .publish_or_update(
            PublishedPagePrepareV1::for_snapshot(
                Some(published.id.clone()),
                "Lantern Test",
                PageKeeperV1::ThisComputer,
                vec![PageRouteName::tor(), PageRouteName::i2p()],
                true,
                &snap_v2,
            ),
            snap_v2,
        )
        .await
        .unwrap();
    assert_eq!(
        updated
            .addresses
            .iter()
            .find(|a| a.route == PageRouteName::tor())
            .unwrap()
            .host,
        onion
    );
    assert_eq!(
        updated
            .addresses
            .iter()
            .find(|a| a.route == PageRouteName::i2p())
            .unwrap()
            .host,
        b32
    );
    let _ =
        fetch_tor_until(&tor_reader, &onion, "/", "Updated live edition on test keys.").await;
    let _ = tokio::time::timeout(Duration::from_secs(240), async {
        loop {
            let reply =
                fetch_http_over_i2p(&i2p_reader, &b32, &page_path, Duration::from_secs(45)).await;
            if reply.starts_with("HTTP/1.1 200")
                && reply.contains("Updated live edition on test keys.")
            {
                return;
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    })
    .await
    .expect("live I2P updated edition answered");

    // Stop and start again: verify addresses remain identical.
    let stopped = service.stop(&published.id).await.unwrap();
    assert_eq!(stopped.state, PublishedPageStateV1::Stopped);
    let restarted = service.start(&published.id).await.unwrap();
    assert_eq!(
        restarted
            .addresses
            .iter()
            .find(|a| a.route == PageRouteName::tor())
            .unwrap()
            .host,
        onion
    );
    assert_eq!(
        restarted
            .addresses
            .iter()
            .find(|a| a.route == PageRouteName::i2p())
            .unwrap()
            .host,
        b32
    );

    drop(i2p_reader);
    let _ = reader_router.shutdown().await;
    service.remove(&published.id).await.unwrap();
    service.shutdown().await;
    router.shutdown().await.unwrap();
}
