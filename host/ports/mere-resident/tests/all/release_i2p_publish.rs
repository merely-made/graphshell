use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mere_resident::resident::{DjinnResident, MeshAuthor};
use mere_resident::resident_holder::{HolderLane, I2pRouter, I2pRouterStateV1, I2pSettings};
use mere_resident::resident_releases::{
    ReleaseHandle, ReleaseKeys, ReleaseLane, ReleaseLaneSettings, ReleasePublisher, ReleaseStatus,
};
use mere_resident::resident_site::GeminiListenerPolicyV1;
use mere_resident::settings::hex32;
use murm_holder::ReplicationStatus;
use murm_resolve::{Hint, LogAddress, Resolver, i2p_adapter};
use personae::{Ed25519Keypair, UnassociatedKeypair};
use transport::BindIps;
use transport::i2p::Bridge;
use transport::i2p::fixture::SamFixture;
use transport::i2p_transport::I2pTransport;

use super::release_i2p::{
    fetch_http_over_i2p, i2p_only_settings, make_local_release, no_relay_policy,
    open_client_session, open_i2p_holder, push_prepared, resolve_over_i2p, wait_holder_reachable,
};
use super::release_i2p_waits::dead_ticket;
use super::release_web::{common, custody, site};

struct Keys {
    pair: Ed25519Keypair,
    locked: AtomicBool,
}

impl ReleaseKeys for Keys {
    fn create(&self) -> Result<[u8; 32], String> {
        self.sign([0; 32], b"")
            .map(|_| self.pair.public_key().to_bytes())
    }

    fn sign(&self, _log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        match self.locked.load(Ordering::SeqCst) {
            true => Err("the vault is locked".into()),
            false => Ok(self.pair.sign(message).to_bytes()),
        }
    }
}

async fn until(
    publisher: &ReleaseHandle,
    what: &str,
    patience: Duration,
    ready: impl FnMut(&ReleaseStatus) -> bool,
) -> ReleaseStatus {
    let mut watch = publisher.watch();
    match tokio::time::timeout(patience, watch.wait_for(ready)).await {
        Ok(status) => status.unwrap().clone(),
        Err(_) => panic!("{what} never came: {:?}", publisher.status()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_resident_publishes_to_an_i2p_holder_resident_and_closes() {
    let fixture = SamFixture::start().await;
    let sam_settings = I2pSettings::external(fixture.bridge().addr());
    let temp = tempfile::tempdir().unwrap();

    let holder_dir = temp.path().join("holder");
    let (holder_custody, holder_data) = common::open_custody(&holder_dir);
    let (_, holder_identity) = common::open_vault(&holder_dir);

    let mut holder_owner = common::owner(None);
    holder_owner.i2p = Some(sam_settings.clone());
    holder_owner.holder = Some(i2p_only_settings(&[]));
    let mut holder_resident = DjinnResident::open(
        &holder_identity,
        &holder_data,
        &common::profile(),
        holder_owner,
        MeshAuthor::Resident,
        BindIps::LOOPBACK,
    )
    .await
    .unwrap();
    let (ticket, web_b32) = match holder_resident
        .open_holder(&holder_data, no_relay_policy(), holder_custody.clone())
        .await
    {
        HolderLane::Open(holder) => (
            holder.i2p_ticket().unwrap().to_owned(),
            holder.i2p_web_address().unwrap().to_owned(),
        ),
        HolderLane::Unavailable(reason) => panic!("holder unavailable: {reason}"),
        HolderLane::Off => panic!("holder off"),
    };
    holder_resident.shutdown().await.unwrap();

    let keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([19; 32]),
        locked: AtomicBool::new(false),
    });
    let (_, pub_identity) = common::open_vault(&temp.path().join("pub-vault"));
    let pub_data = temp.path().join("pub-data");
    let mut pub_owner = common::owner(None);
    pub_owner.i2p = Some(sam_settings.clone());
    pub_owner.releases = Some(ReleaseLaneSettings {
        holders: vec![ticket.clone()],
        relay_only: true,
    });
    let mut pub_resident = DjinnResident::open(
        &pub_identity,
        &pub_data,
        &common::profile(),
        pub_owner,
        MeshAuthor::Resident,
        BindIps::LOOPBACK,
    )
    .await
    .unwrap();
    pub_resident
        .published_site()
        .lock()
        .await
        .publish(
            site("Published over I2P."),
            GeminiListenerPolicyV1::default(),
        )
        .await
        .unwrap();
    let handle = match pub_resident
        .open_releases(&pub_data, no_relay_policy(), keys)
        .await
    {
        ReleaseLane::Open(publisher) => publisher.handle(),
        ReleaseLane::Unavailable(reason) => panic!("{reason}"),
        ReleaseLane::Off => panic!("releases off"),
    };
    let signed = until(&handle, "a signed release", Duration::from_secs(30), |s| {
        s.sequence == Some(0)
    })
    .await;
    let log = signed.log.unwrap();

    let mut holder_owner = common::owner(None);
    holder_owner.i2p = Some(sam_settings);
    holder_owner.holder = Some(i2p_only_settings(&[log]));
    let mut holder_resident = DjinnResident::open(
        &holder_identity,
        &holder_data,
        &common::profile(),
        holder_owner,
        MeshAuthor::Resident,
        BindIps::LOOPBACK,
    )
    .await
    .unwrap();
    match holder_resident
        .open_holder(&holder_data, no_relay_policy(), holder_custody)
        .await
    {
        HolderLane::Open(holder) => {
            assert_eq!(holder.i2p_ticket(), Some(ticket.as_str()));
            assert_eq!(holder.i2p_web_address(), Some(web_b32.as_str()));
        },
        HolderLane::Unavailable(reason) => panic!("holder did not reopen: {reason}"),
        HolderLane::Off => panic!("holder off on reopen"),
    }

    until(
        &handle,
        "the holder's I2P receipt",
        Duration::from_secs(45),
        |s| s.replication == ReplicationStatus::Replicated,
    )
    .await;
    pub_resident.shutdown().await.unwrap();

    let resolved_bytes =
        resolve_over_i2p(fixture.bridge(), &ticket, log, Duration::from_secs(10)).await;
    let session = open_client_session(fixture.bridge(), Duration::from_secs(5)).await;
    let transport = I2pTransport::new(
        session.clone(),
        &UnassociatedKeypair::generate(),
        Vec::new(),
    )
    .with_connect_timeout(Duration::from_secs(10));
    let resolver =
        Resolver::new().with(i2p_adapter(transport, Ed25519Keypair::from_seed([31; 32])));
    let hints = [Hint::parse(&format!("i2p:{ticket}")).unwrap()];
    let resolved = resolver
        .resolve(&LogAddress::new(log, "index.gmi"), &hints)
        .await
        .unwrap();
    assert!(
        resolved
            .selected
            .body
            .hints
            .contains(&format!("i2p:{ticket}")),
        "signed edition embeds i2p: hint"
    );
    assert_eq!(
        resolved_bytes,
        site("Published over I2P.").encode().unwrap()
    );

    let path = format!("/{}/", hex32(&log));
    let html = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let reply =
                fetch_http_over_i2p(&session, &web_b32, &path, Duration::from_secs(5)).await;
            if reply.starts_with("HTTP/1.1 200") {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(html.contains("Published over I2P."), "{html}");
    drop(session);

    holder_resident.shutdown().await.unwrap();
    fixture.shutdown().await;
}

/// Prints what the carriers and the router's streams do, with the time since the start. Only the
/// named fields are printed: Emissary's others name destinations.
fn log_i2p_streams() {
    use tracing_subscriber::fmt::{format::debug_fn, time::uptime};

    let fields = debug_fn(|out, field, value| match field.name() {
        "message" => write!(out, "{value:?}"),
        "after" | "carrier" | "cause" | "error" | "wait" | "waited" => {
            write!(out, " {field}={value:?}")
        },
        _ => Ok(()),
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            "off,transport=debug,mere_resident=debug,emissary=info,emissary::sam::session=debug,emissary::tunnel::pool=debug",
        )
        .with_timer(uptime())
        .with_ansi(false)
        .with_test_writer()
        .fmt_fields(fields)
        .try_init();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "uses the live I2P network"]
async fn a_held_release_opens_over_public_i2p_after_its_publisher_leaves() {
    log_i2p_streams();
    let started = std::time::Instant::now();
    let temp = tempfile::tempdir().unwrap();
    let custody = custody(temp.path());
    let holder_root = temp.path().join("holder-data");
    let router_settings = I2pSettings {
        tunnel_length: 2,
        tunnel_count: 2,
        ..I2pSettings::default()
    };
    let router = I2pRouter::open(temp.path().join("i2p-router"), &router_settings).unwrap();

    let initial = open_i2p_holder(
        &holder_root,
        &custody,
        i2p_only_settings(&[]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    let holder_ticket = initial.i2p_ticket().unwrap().to_owned();
    let web_b32 = initial.i2p_web_address().unwrap().to_owned();
    initial.close().await.unwrap();

    let keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([29; 32]),
        locked: AtomicBool::new(false),
    });
    let nobody = dead_ticket();
    let pub_settings = ReleaseLaneSettings {
        holders: vec![nobody.clone(), holder_ticket.clone()],
        relay_only: true,
    };
    let publisher = ReleasePublisher::open_with_i2p(
        temp.path().join("publisher"),
        &pub_settings,
        no_relay_policy(),
        keys,
        Some(router.clone()),
    )
    .await
    .unwrap();
    publisher
        .handle()
        .publish(site("Still here.").encode().unwrap());
    let signed = until(
        &publisher.handle(),
        "a signed release",
        Duration::from_secs(30),
        |s| s.sequence == Some(0),
    )
    .await;
    let good_log = signed.log.unwrap();

    let (bad_log, bad_chain, bad_content) = make_local_release(&holder_ticket, true).await;

    let holder = open_i2p_holder(
        &holder_root,
        &custody,
        i2p_only_settings(&[good_log, bad_log]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    assert_eq!(holder.i2p_ticket(), Some(holder_ticket.as_str()));
    assert_eq!(holder.i2p_web_address(), Some(web_b32.as_str()));

    wait_holder_reachable(&holder, true, Duration::from_secs(600)).await;
    println!("holder tunnels up after {:?}", started.elapsed());

    until(
        &publisher.handle(),
        "the holder's public I2P confirmation",
        Duration::from_secs(900),
        |s| match &s.replication {
            ReplicationStatus::Pending { awaiting } => {
                awaiting.len() == 1 && nobody.contains(&hex32(&awaiting[0]))
            },
            _ => false,
        },
    )
    .await;
    println!(
        "published and acknowledged over I2P after {:?}",
        started.elapsed()
    );
    publisher.close().await.unwrap();

    let sam = match router.state() {
        I2pRouterStateV1::Running { sam, .. } => Bridge::new(sam),
        other => panic!("expected running embedded router, got {other:?}"),
    };
    push_prepared(
        sam,
        &holder_ticket,
        bad_log,
        &bad_chain,
        &bad_content,
        Duration::from_secs(300),
    )
    .await;

    let fetched = resolve_over_i2p(sam, &holder_ticket, good_log, Duration::from_secs(300)).await;
    assert_eq!(fetched, site("Still here.").encode().unwrap());
    println!(
        "Murm reader fetched release over I2P after {:?}",
        started.elapsed()
    );

    let browser = open_client_session(sam, Duration::from_secs(300)).await;
    let good_path = format!("/{}/", hex32(&good_log));
    let shown = tokio::time::timeout(Duration::from_secs(400), async {
        loop {
            let reply =
                fetch_http_over_i2p(&browser, &web_b32, &good_path, Duration::from_secs(240)).await;
            if reply.starts_with("HTTP/1.1 200") {
                return reply;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    })
    .await
    .expect("I2P web gateway answered");
    assert!(shown.contains("Still here."), "{shown}");
    println!("HTTP page read over I2P after {:?}", started.elapsed());

    if let Ok(seconds) = std::env::var("RELEASE_I2P_BROWSE_SECONDS") {
        println!("BROWSE http://{web_b32}{good_path}");
        tokio::time::sleep(Duration::from_secs(seconds.parse().unwrap())).await;
    }

    let bad_path = format!("/{}/", hex32(&bad_log));
    let refused =
        fetch_http_over_i2p(&browser, &web_b32, &bad_path, Duration::from_secs(120)).await;
    assert!(refused.starts_with("HTTP/1.1 404"), "{refused}");
    let about = fetch_http_over_i2p(
        &browser,
        &web_b32,
        "/gateway.json",
        Duration::from_secs(120),
    )
    .await;
    assert!(
        about.contains("\"i2p\"") && about.contains("i2p_first_hop"),
        "{about}"
    );
    drop(browser);

    holder.close().await.unwrap();
    router.shutdown().await.unwrap();
}
