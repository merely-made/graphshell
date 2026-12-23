use std::time::Duration;

use mere_resident::settings::hex32;
use murm_tor::{EmbeddedTor, WEB_PORT};
use release_gateway::HttpListenerPolicyV1;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::release_web::{Publisher, custody, open_holder, page, relay, settings};

const ATTEMPT: Duration = Duration::from_secs(60);

async fn fetch(tor: &EmbeddedTor, onion: &str, path: &str) -> Option<String> {
    let started = std::time::Instant::now();
    let mut reached = "connecting";
    let asked = tokio::time::timeout(ATTEMPT, async {
        let mut stream = tor
            .connect(onion, WEB_PORT)
            .await
            .map_err(|e| e.to_string())?;
        reached = "sending";
        let ask = format!("GET {path} HTTP/1.1\r\nhost: {onion}\r\nconnection: close\r\n\r\n");
        stream
            .write_all(ask.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stream.flush().await.map_err(|e| e.to_string())?;
        reached = "reading";
        let mut answer = Vec::new();
        let ended = stream.read_to_end(&mut answer).await;
        String::from_utf8(answer)
            .ok()
            .filter(|answer| !answer.is_empty())
            .ok_or_else(|| format!("no answer: {ended:?}"))
    });
    let refused = match asked.await {
        Ok(Ok(answer)) => return Some(answer),
        Ok(Err(error)) => error,
        Err(_) => "stalled".into(),
    };
    println!("{reached} after {:?}: {refused}", started.elapsed());
    None
}

async fn fetched(tor: &EmbeddedTor, onion: &str, path: &str) -> String {
    let answered = tokio::time::timeout(Duration::from_secs(400), async {
        loop {
            if let Some(answer) = fetch(tor, onion, path).await {
                return answer;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
    answered.await.expect("the onion answered")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "uses the live Tor network"]
async fn a_held_release_opens_over_tor_after_its_publisher_leaves() {
    let (_server, relay) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let custody = custody(temp.path());
    let root = temp.path().join("data");
    tokio::task::LocalSet::new()
        .run_until(async {
            let good = Publisher::start(&relay, false).await;
            let bad = Publisher::start(&relay, true).await;
            let mut wanted = settings(&[&good, &bad]);
            let web = wanted.web.as_mut().unwrap();
            web.onion = true;
            web.listener = Some(HttpListenerPolicyV1::loopback(0));
            let holder = open_holder(&root, &custody, &relay, wanted.clone())
                .await
                .unwrap();
            let kept = page(&holder, &good.log, Duration::from_secs(60), "").await;
            assert!(kept.is_some(), "the holder took the release");
            good.serving.abort();
            let onion = holder.onion_address().unwrap().to_owned();
            holder.close().await.unwrap();

            wanted.web.as_mut().unwrap().listener = None;
            let holder = open_holder(&root, &custody, &relay, wanted).await.unwrap();
            assert_eq!(holder.onion_address(), Some(onion.as_str()));
            assert_eq!(holder.web_address(), None);
            let reader = EmbeddedTor::open(temp.path().join("reader")).unwrap();
            let path = format!("/{}/", hex32(&good.log));
            let shown = fetched(&reader, &onion, &path).await;
            assert!(shown.contains("Still here."), "{shown}");
            if let Ok(seconds) = std::env::var("RELEASE_ONION_BROWSE_SECONDS") {
                println!("BROWSE http://{onion}{path}");
                tokio::time::sleep(Duration::from_secs(seconds.parse().unwrap())).await;
            }
            let path = format!("/{}/", hex32(&bad.log));
            let refused = fetched(&reader, &onion, &path).await;
            assert!(refused.starts_with("HTTP/1.1 404"), "{refused}");
            let about = fetched(&reader, &onion, "/gateway.json").await;
            assert!(
                about.contains("\"onion\"") && about.contains("tor_entry_relay"),
                "{about}"
            );
            holder.close().await.unwrap();
        })
        .await;
}
