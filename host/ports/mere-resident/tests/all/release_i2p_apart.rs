use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use mere_resident::resident_holder::{HolderLaneSettings, I2pRouter, I2pSettings, ResidentHolder};
use mere_resident::settings::hex32;
use murm_holder::{Dial, HolderTarget, IrohDialer, Reach, push, push_content};
use murm_resolve::release_alpn;
use murm_sync::IrohOverlay;
use personae::UnassociatedKeypair;
use stickleback::edition::{EditionChain, edition_topic};
use transport::content::HeldContent;
use transport::i2p::fixture::SamFixture;
use transport::{IrohTransport, Transport};

use super::release_holder::Publisher as DirectPublisher;
use super::release_i2p::{make_local_release, push_prepared};
use super::release_i2p_fixes::open_dual_holder;
use super::release_i2p_waits::{dead_ticket, listed};
use super::release_relay_only::{Stranger, relay_only_settings};
use super::release_web::{Custody, Publisher, custody, relay};

const PATIENCE: Duration = Duration::from_secs(10);
/// Always announced, because it has an iroh hint.
const MARKER: [u8; 32] = [0x11; 32];

fn router(root: &Path, fixture: &SamFixture) -> I2pRouter {
    let settings = I2pSettings::external(fixture.bridge().addr());
    I2pRouter::open(root.join("router"), &settings).unwrap()
}

fn holding(iroh: bool, i2p: bool, logs: &[[u8; 32]]) -> HolderLaneSettings {
    let mut logs: Vec<_> = logs.iter().map(|log| listed(log, &[])).collect();
    if iroh {
        let peer = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
        logs.push(listed(&MARKER, &[format!("peer:{peer}")]));
    }
    HolderLaneSettings {
        iroh,
        i2p,
        logs,
        ..HolderLaneSettings::default()
    }
}

struct Bench {
    root: std::path::PathBuf,
    custody: Custody,
    router: I2pRouter,
}

impl Bench {
    fn new(temp: &Path, fixture: &SamFixture) -> Self {
        Self {
            root: temp.join("holder"),
            custody: custody(&temp.join("c")),
            router: router(temp, fixture),
        }
    }

    async fn open(&self, settings: HolderLaneSettings) -> ResidentHolder {
        let router = Some(self.router.clone());
        let opened = open_dual_holder(&self.root, &self.custody, None, settings, router).await;
        let holder = opened.unwrap();
        let receives = || holder.i2p_status().and_then(|status| status.receiving);
        let reachable = async {
            while receives().is_some_and(|receiving| !receiving.reachable) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(PATIENCE, reachable).await.unwrap();
        holder
    }
}

async fn push_over_iroh(
    holder: &ResidentHolder,
    log: [u8; 32],
    chain: &EditionChain,
    content: &Arc<HeldContent>,
) {
    let carrier = IrohTransport::builder_for(&UnassociatedKeypair::generate())
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let holder = carrier.add_peer_ticket(holder.ticket()).await.unwrap();
    let target = [HolderTarget {
        holder,
        reach: Reach::Peer(holder),
    }];
    let dialer = IrohDialer::new(Arc::new(carrier));
    let dialers: [&dyn Dial; 1] = [&dialer];
    let rounds = push(chain, log, &target, &dialers).await;
    assert!(rounds[0].result.is_ok(), "{rounds:?}");
    let rounds = push_content(content, log, &target, &dialers).await;
    assert!(rounds[0].result.is_ok(), "{rounds:?}");
}

/// Which of these logs a newcomer sees announced once the marker log is.
async fn announced(holder: &ResidentHolder, logs: &[[u8; 32]]) -> Vec<[u8; 32]> {
    let carrier = IrohTransport::builder_for(&UnassociatedKeypair::generate())
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let observer = IrohOverlay::builder().discovery();
    let observer = observer.mount(Arc::new(carrier)).await.unwrap();
    let topic = |log: &[u8; 32]| *edition_topic(log).as_bytes();
    let marker = topic(&MARKER);
    let topics: Vec<_> = logs.iter().map(topic).chain([marker]).collect();
    let me = observer.local_peer_id();
    observer.set_topics(me, &topics).await.unwrap();
    let holder = observer.add_peer_ticket(holder.ticket()).await.unwrap();
    let shows = async |topic| {
        let peers = observer.peers_for_topic(topic).await.unwrap();
        peers.iter().any(|known| known.peer == holder)
    };
    let marked = async {
        while !shows(marker).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let marked = tokio::time::timeout(PATIENCE, marked).await;
    marked.expect("the holder announced nothing");
    let mut seen = Vec::new();
    for log in logs {
        if shows(topic(log)).await {
            seen.push(*log);
        }
    }
    seen
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_log_received_over_iroh_stays_announced_when_i2p_is_turned_on() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let (log, chain, content) = make_local_release(&dead_ticket(), false).await;

    let holder = bench.open(holding(true, false, &[log])).await;
    push_over_iroh(&holder, log, &chain, &content).await;
    holder.close().await.unwrap();
    for _ in 0..2 {
        let holder = bench.open(holding(true, true, &[log])).await;
        assert_eq!(announced(&holder, &[log]).await, [log]);
        let stranger = Stranger::of(&holder, None).await;
        assert_eq!(stranger.asks(b'R', log, &[]).await, Some(1));
        holder.close().await.unwrap();
    }
    bench.router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_log_read_over_a_direct_hint_stays_announced_once_the_hint_is_gone() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let work = tokio::task::LocalSet::new();
    work.run_until(async {
        let publisher = DirectPublisher::start(1).await;
        let log = publisher.log;
        let mut hinted = holding(true, true, &[log]);
        hinted.logs[0].hints = vec![publisher.hint.clone()];
        let holder = bench.open(hinted).await;
        let stranger = Stranger::of(&holder, None).await;
        assert!(stranger.can_read(log, PATIENCE).await);
        publisher.serving.abort();
        holder.close().await.unwrap();
        let holder = bench.open(holding(true, true, &[log])).await;
        assert_eq!(announced(&holder, &[log]).await, [log]);
        holder.close().await.unwrap();
    })
    .await;
    bench.router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn logs_held_before_the_record_existed_count_as_iroh_logs() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let (log, chain, content) = make_local_release(&dead_ticket(), false).await;

    let holder = bench.open(holding(true, false, &[log])).await;
    push_over_iroh(&holder, log, &chain, &content).await;
    holder.close().await.unwrap();
    for record in find(&bench.root, "iroh-logs.json") {
        std::fs::remove_file(record).unwrap();
    }
    let holder = bench.open(holding(true, true, &[log])).await;
    assert_eq!(announced(&holder, &[log]).await, [log]);
    holder.close().await.unwrap();
    bench.router.shutdown().await.unwrap();
}

fn find(root: &Path, name: &str) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(find(&path, name));
        } else if path.file_name().is_some_and(|file| file == name) {
            found.push(path);
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_log_held_over_i2p_alone_is_not_announced_when_iroh_is_turned_on() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let (log, chain, content) = make_local_release(&dead_ticket(), false).await;

    let holder = bench.open(holding(false, true, &[log])).await;
    let ticket = holder.i2p_ticket().unwrap().to_owned();
    push_prepared(fixture.bridge(), &ticket, log, &chain, &content, PATIENCE).await;
    holder.close().await.unwrap();
    let holder = bench.open(holding(true, true, &[log])).await;
    assert!(announced(&holder, &[log]).await.is_empty());
    holder.close().await.unwrap();
    bench.router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unreadable_record_is_reported_and_announces_nothing_unhinted() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let (log, chain, content) = make_local_release(&dead_ticket(), false).await;
    let holder = bench.open(holding(true, true, &[log])).await;
    push_over_iroh(&holder, log, &chain, &content).await;
    holder.close().await.unwrap();

    let record = find(&bench.root, "iroh-logs.json").pop().unwrap();
    std::fs::write(&record, "not a list").unwrap();
    let holder = bench.open(holding(true, true, &[log])).await;
    let note = holder.status_note().map(|note| note.to_string());
    assert!(note.is_some_and(|note| note.contains("iroh-logs.json could not be read")));
    assert!(announced(&holder, &[log]).await.is_empty());
    holder.close().await.unwrap();
    assert_eq!(std::fs::read(&record).unwrap(), b"not a list");

    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir_all(record.with_extension("tmp")).unwrap();
    let holder = bench.open(holding(true, true, &[log])).await;
    let note = holder.status_note().map(|note| note.to_string());
    assert!(note.is_some_and(|note| note.contains("iroh-logs.json could not be written")));
    holder.close().await.unwrap();
    bench.router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stranger_on_iroh_is_told_that_an_i2p_log_is_not_held() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let bench = Bench::new(temp.path(), &fixture);
    let (log, chain, content) = make_local_release(&dead_ticket(), false).await;
    let (iroh_log, iroh_chain, iroh_content) = make_local_release(&dead_ticket(), false).await;
    let holder = bench.open(holding(true, true, &[log, iroh_log])).await;
    let ticket = holder.i2p_ticket().unwrap().to_owned();
    push_prepared(fixture.bridge(), &ticket, log, &chain, &content, PATIENCE).await;
    push_over_iroh(&holder, iroh_log, &iroh_chain, &iroh_content).await;

    let stranger = Stranger::of(&holder, None).await;
    let digest = |chain: &EditionChain| chain.head().body.content.digest();
    let page = |chain: &EditionChain| [&digest(chain)[..], &[0; 8]].concat();
    let head = |chain: &EditionChain| [&[0; 4][..], &chain.head().id.0].concat();
    let mut told = Vec::new();
    for (name, kind, log, rest) in [
        ("acknowledgement", b'A', log, vec![7; 32]),
        ("empty push", b'P', log, Vec::new()),
        ("read", b'R', log, Vec::new()),
        ("catching up", b'C', log, head(&chain)),
        ("content", murm_resolve::CONTENT_REQUEST, log, page(&chain)),
    ] {
        told.push((name, stranger.asks(kind, log, &rest).await));
    }
    let after = announced(&holder, &[log, iroh_log]).await;
    assert!(told.iter().all(|(_, told)| *told == Some(0)), "{told:?}");
    assert_eq!(
        after,
        [iroh_log],
        "only the log pushed over iroh is announced"
    );
    assert_eq!(stranger.asks(b'A', iroh_log, &[7; 32]).await, Some(1));
    assert_eq!(stranger.asks(b'R', iroh_log, &[]).await, Some(1));
    holder.close().await.unwrap();

    let mut hinted = holding(true, true, &[log]);
    let peer = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
    hinted.logs[0].hints = vec![format!("peer:{peer}")];
    let holder = bench.open(hinted).await;
    let stranger = Stranger::of(&holder, None).await;
    assert_eq!(
        stranger.asks(b'R', log, &[]).await,
        Some(1),
        "the owner added a hint"
    );
    holder.close().await.unwrap();
    bench.router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_relay_only_holder_with_i2p_skips_direct_hints_and_says_so_once() {
    let (_server, relay) = relay().await;
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture);
    let custody = custody(&temp.path().join("c"));
    let root = temp.path().join("holder");
    let work = tokio::task::LocalSet::new();
    work.run_until(async {
        let publisher = Publisher::start(&relay, false).await;
        let mut settings = relay_only_settings(&publisher);
        settings.i2p = true;
        let router = Some(router.clone());
        let opened = open_dual_holder(&root, &custody, Some(&relay), settings, router).await;
        let holder = opened.unwrap();
        let stranger = Stranger::of(&holder, Some(&relay)).await;
        assert!(
            stranger
                .can_read(publisher.log, Duration::from_secs(30))
                .await
        );
        let note = holder.status_note().map(|note| note.to_string()).unwrap();
        assert_eq!(note.matches("noise+tcp").count(), 1, "{note}");
        publisher.serving.abort();
        holder.close().await.unwrap();
    })
    .await;
    router.shutdown().await.unwrap();
}
