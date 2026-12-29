use std::net::Ipv4Addr;

use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use page_load::wire::{Answer, Outcome, WireLimits};
use personae::{Ed25519Keypair, IdentityProvider};
use smolweb_gateway::network::Reach;
use smolweb_gateway::read::ReadPolicy;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::{PeerAddr, PeerID, Transport};

use super::*;

const READER: [u8; 32] = [41; 32];

struct Friend {
    service: Arc<FriendReading>,
    relay: RelayUrl,
    _server: Server,
    root: tempfile::TempDir,
}

fn anywhere() -> &'static PageReads {
    Box::leak(Box::new(PageReads::new(ReadPolicy {
        reach: Reach::AnyNetwork,
        ..ReadPolicy::default()
    })))
}

async fn friend(settings: FriendReadingSettings) -> Friend {
    let mut config = ServerConfig::default();
    config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let server = Server::spawn(config).await.unwrap();
    let relay: RelayUrl = format!("http://{}", server.http_addr().unwrap())
        .parse()
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let (custody, _) = crate::resident_mere::fixture::retained_custody(root.path());
    crate::resident_mere::fixture::seed_device_wallet(
        root.path(),
        custody.master_public_key().to_bytes(),
    );
    let relays = vec![relay.clone()];
    Friend {
        service: FriendReading::new(custody, root.path(), relays, settings, anywhere()),
        relay,
        _server: server,
        root,
    }
}

fn asking(seed: [u8; 32]) -> Vec<u8> {
    let key = Ed25519Keypair::from_seed(seed).public_key().to_bytes();
    serde_json::to_vec(&Asking::new("Ann", key).unwrap()).unwrap()
}

/// Reads as the browser does: through the relay, with its own key.
async fn read(
    relay: &RelayUrl,
    reader: [u8; 32],
    permission: &Permission,
    address: &str,
) -> Result<Answer, String> {
    let transport = IrohTransport::builder_from_seed_ref(&reader)
        .relay_only()
        .relay_url(relay.clone())
        .network_id(friend_reads::network())
        .bind()
        .await
        .unwrap();
    let computer = PeerID::from_bytes(&permission.computer).unwrap();
    let relays: Vec<_> = permission
        .relays
        .iter()
        .cloned()
        .map(PeerAddr::Relay)
        .collect();
    let ticket = transport::encode_peer_ticket(computer, &relays).unwrap();
    transport.add_peer_ticket(&ticket).await.unwrap();
    let mut stream = (transport
        .connect(computer, Alpn::new(friend_reads::ALPN))
        .await)
        .map_err(|error| error.to_string())?;
    let limits = WireLimits::default();
    let request = ReadRequest::new(address, &limits);
    let asked = friend_reads::ask(&permission.id(), &request.encode());
    stream.write_all(&asked).await.unwrap();
    stream.shutdown().await.map_err(|error| error.to_string())?;
    let mut answered = Vec::new();
    stream.read_to_end(&mut answered).await.unwrap();
    let bytes = friend_reads::answered(&answered)?;
    Ok(Answer::decode(&bytes, &request, &limits).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_reads_gemini_pages_until_the_permission_is_withdrawn() {
    let friend = friend(FriendReadingSettings::default()).await;
    let service = &friend.service;
    assert!(
        service.issue(&asking(READER)).await.is_err(),
        "it is not on yet"
    );
    service.enable(true).await.unwrap();
    let file = service.issue(&asking(READER)).await.unwrap();
    let permission = Permission::open(&file).unwrap();
    let closed = "gemini://127.0.0.1:65500/";
    let ask = |reader, address: &'static str| read(&friend.relay, reader, &permission, address);

    let answer = ask(READER, closed).await.unwrap();
    assert!(
        matches!(
            answer.head.outcome,
            Outcome::OriginFailed { .. } | Outcome::GatewayFailed { .. }
        ),
        "{:?}",
        answer.head
    );
    let other = ask([42; 32], closed).await.unwrap_err();
    assert!(other.contains("another browser"), "{other}");
    let gopher = ask(READER, "gopher://127.0.0.1:65500/").await.unwrap_err();
    assert!(gopher.contains("Gemini pages only"), "{gopher}");

    let status = service.status().await;
    assert!(status.available && status.enabled);
    assert_eq!(status.issued.len(), 1);
    let end = chrono::DateTime::from_timestamp_millis(permission.ends_at_ms() as i64).unwrap();
    assert_eq!(status.issued[0].1, format!("Ann · 30 days left · {}", end.format("%Y-%m-%d %H:%M UTC")));
    service.withdraw(&status.issued[0].0).unwrap();
    let withdrawn = ask(READER, closed).await.unwrap_err();
    assert!(withdrawn.contains("withdrawn"), "{withdrawn}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_cannot_read_more_pages_a_minute_than_allowed() {
    let settings = FriendReadingSettings {
        pages_per_minute: 1,
        ..FriendReadingSettings::default()
    };
    let friend = friend(settings).await;
    friend.service.enable(true).await.unwrap();
    let file = friend.service.issue(&asking(READER)).await.unwrap();
    let permission = Permission::open(&file).unwrap();
    let closed = "gemini://127.0.0.1:65500/";
    read(&friend.relay, READER, &permission, closed)
        .await
        .unwrap();
    let refused = read(&friend.relay, READER, &permission, closed)
        .await
        .unwrap_err();
    assert!(refused.contains("pages a minute"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_permission_is_refused() {
    let friend = friend(FriendReadingSettings::default()).await;
    friend.service.enable(true).await.unwrap();
    let file = friend.service.issue(&asking(READER)).await.unwrap();
    let permission = Permission::open(&file).unwrap();
    let now = now_ms();
    let reader = Ed25519Keypair::from_seed(READER).public_key().to_bytes();
    permission.held_by(&reader, now).unwrap();
    assert!(permission.held_by(&reader, now + 31 * DAY_MS).is_err());

    let mut longer = permission.clone();
    longer.grant.certificate.expires_at_ms = Some(now + 300 * DAY_MS);
    assert!(longer.check().is_err());
    let mut elsewhere = permission.clone();
    elsewhere.computer = [9; 32];
    assert!(elsewhere.check().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_needs_a_relay_and_comes_back_after_a_restart() {
    let friend = friend(FriendReadingSettings::default()).await;
    friend.service.enable(true).await.unwrap();
    let custody = Arc::clone(&friend.service.custody);
    let settings = FriendReadingSettings::default();
    let bare = FriendReading::new(
        Arc::clone(&custody),
        friend.root.path(),
        vec![],
        settings,
        anywhere(),
    );
    assert!(bare.enable(true).await.unwrap_err().contains("relay"));
    let relays = vec![friend.relay.clone()];
    let again = FriendReading::new(custody, friend.root.path(), relays, settings, anywhere());
    again.resume().await.unwrap();
    assert!(again.status().await.enabled);
    again.enable(false).await.unwrap();
    assert!(!again.marker().exists());
}

/// Answers `request.json` in `FRIEND_READING_DIR`, withdraws when `withdraw` appears there,
/// and serves until `stop` does.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "serves a browser; run by qualify-friend-read.mjs"]
async fn serves_a_browser_with_no_djinn() {
    let dir = PathBuf::from(std::env::var_os("FRIEND_READING_DIR").unwrap());
    let friend = friend(FriendReadingSettings::default()).await;
    friend.service.enable(true).await.unwrap();
    println!("serving");
    while !dir.join("stop").exists() {
        let request = dir.join("request.json");
        if let Ok(asking) = std::fs::read(&request) {
            let permission = friend.service.issue(&asking).await.unwrap();
            std::fs::write(dir.join("permission.part"), permission).unwrap();
            std::fs::rename(dir.join("permission.part"), dir.join("permission.json")).unwrap();
            std::fs::remove_file(request).unwrap();
        }
        if dir.join("withdraw").exists() {
            for (id, _) in friend.service.status().await.issued {
                friend.service.withdraw(&id).unwrap();
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    friend.service.enable(false).await.unwrap();
}
