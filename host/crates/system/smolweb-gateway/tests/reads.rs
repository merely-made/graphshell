use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use gemini_protocol::{InMemoryTofu, TofuStore};
use page_load::wire::{Answer, Outcome, ReadRequest, RefusalReason, WireLimits};
use rcgen::{CertificateParams, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use smolweb_gateway::admission::Limits;
use smolweb_gateway::network::Reach;
use smolweb_gateway::read::ReadPolicy;
use smolweb_gateway::service::{Gateway, ServiceConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

const NOTES: &[u8] = b"# Caf\xe9\r\n=> /bins The bins\n";

fn trust() -> Arc<dyn TofuStore> {
    static TRUST: OnceLock<Arc<InMemoryTofu>> = OnceLock::new();
    TRUST.get_or_init(Arc::default).clone()
}

#[allow(deprecated)]
fn acceptor() -> TlsAcceptor {
    let key = KeyPair::generate().unwrap();
    let cert = CertificateParams::new(vec!["localhost".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert.der().to_vec())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

async fn capsule(acceptor: TlsAcceptor, listener: TcpListener, visits: Arc<AtomicUsize>) {
    let port = listener.local_addr().unwrap().port();
    loop {
        let (tcp, _) = listener.accept().await.unwrap();
        visits.fetch_add(1, Ordering::SeqCst);
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            let Ok(mut tls) = acceptor.accept(tcp).await else {
                return;
            };
            let mut request = [0u8; 2048];
            let read = tls.read(&mut request).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..read]).into_owned();
            let path = request
                .trim_end()
                .split_once(&format!(":{port}"))
                .map_or("", |(_, path)| path);
            let reply: Vec<u8> = match path {
                "/notes" => [b"20 text/gemini; charset=iso-8859-1\r\n", NOTES].concat(),
                "/plain" => b"20 \r\nplain\n".to_vec(),
                "/moved" => b"31 /notes\r\n".to_vec(),
                "/loop" => b"30 /loop\r\n".to_vec(),
                "/to-web" => b"30 https://example.com/\r\n".to_vec(),
                "/to-gopher" => b"30 gopher://localhost:7070/\r\n".to_vec(),
                "/to-ssh" => b"30 gemini://localhost:22/\r\n".to_vec(),
                "/ask" => b"10 Which plant?\r\n".to_vec(),
                "/secret" => b"11 Password\r\n".to_vec(),
                "/members" => b"60 Members only\r\n".to_vec(),
                "/big" => [b"20 text/plain\r\n".as_slice(), &[b'x'; 200_000]].concat(),
                "/slow" => {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    Vec::new()
                },
                _ => b"51 Not here\r\n".to_vec(),
            };
            let _ = tls.write_all(&reply).await;
            let _ = tls.shutdown().await;
        });
    }
}

async fn gateway(config: ServiceConfig, trust: Arc<dyn TofuStore>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(Arc::new(Gateway::new(config, trust)).serve(listener));
    port
}

async fn http(port: u16, head: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!(
        "{head} HTTP/1.1\r\nhost: gateway\r\nconnection: close\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    tcp.write_all(&[request.as_bytes(), body].concat())
        .await
        .unwrap();
    let mut reply = Vec::new();
    let _ = tcp.read_to_end(&mut reply).await;
    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let head = String::from_utf8_lossy(&reply[..split]).to_lowercase();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head, reply[split + 4..].to_vec())
}

async fn read(gateway: u16, url: &str) -> Answer {
    let limits = WireLimits {
        max_body_bytes: 100_000,
        ..WireLimits::default()
    };
    let request = ReadRequest::new(url, &limits);
    let (status, head, body) = http(gateway, "POST /v1/read", &request.encode()).await;
    assert_eq!(status, 200, "{url}: {head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    Answer::decode(&body, &request, &limits).unwrap()
}

fn refusal(answer: &Answer) -> RefusalReason {
    match &answer.head.outcome {
        Outcome::GatewayRefused { reason, .. } => *reason,
        other => panic!("{other:?}"),
    }
}

fn policy(reach: Reach) -> ServiceConfig {
    ServiceConfig {
        connections: 64,
        limits: Limits {
            per_client_per_minute: 1000,
            ..Limits::default()
        },
        read: ReadPolicy {
            reach,
            timeout: Duration::from_secs(5),
            ..ReadPolicy::default()
        },
        ..ServiceConfig::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_reads_a_capsule_through_the_gateway() {
    let trust = trust();
    let visits = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(capsule(acceptor(), listener, visits.clone()));
    let site = format!("gemini://127.0.0.1:{port}");

    let public = gateway(policy(Reach::PublicInternet), trust.clone()).await;
    for address in [
        format!("{site}/notes"),
        format!("gemini://localhost:{port}/notes"),
        format!("gemini://[::ffff:127.0.0.1]:{port}/notes"),
    ] {
        assert_eq!(
            refusal(&read(public, &address).await),
            RefusalReason::PrivateNetwork,
            "{address}"
        );
    }
    let numeric = read(public, &format!("gemini://2130706433:{port}/notes")).await;
    assert!(
        matches!(
            numeric.head.outcome,
            Outcome::OriginFailed { status: None, .. }
                | Outcome::GatewayRefused {
                    reason: RefusalReason::PrivateNetwork,
                    ..
                }
        ),
        "{:?}",
        numeric.head.outcome
    );
    assert_eq!(visits.load(Ordering::SeqCst), 0, "no connection was opened");
    assert_eq!(
        refusal(&read(public, "https://example.com/").await),
        RefusalReason::Scheme
    );
    assert_eq!(
        refusal(&read(public, "gemini://me:pass@example.com/").await),
        RefusalReason::Address
    );

    let open = gateway(policy(Reach::AnyNetwork), trust.clone()).await;
    let notes = read(open, &format!("{site}/moved")).await;
    assert_eq!(notes.body, NOTES, "the original bytes arrive");
    assert_eq!(notes.head.final_url, format!("{site}/notes"));
    assert_eq!(notes.head.redirects, [format!("{site}/notes")]);
    assert_eq!(
        notes.head.outcome,
        Outcome::Document {
            media_type: "text/gemini; charset=iso-8859-1".into(),
            status: Some(20)
        }
    );
    assert_eq!(notes.head.gateway_saw_certificate.unwrap().len(), 64);

    let plain = read(open, &format!("{site}/plain")).await;
    assert!(matches!(
        plain.head.outcome,
        Outcome::Document { media_type, .. } if media_type == "text/gemini; charset=utf-8"
    ));
    for (path, reason) in [
        ("/loop", RefusalReason::Redirects),
        ("/to-web", RefusalReason::Scheme),
        ("/to-gopher", RefusalReason::Scheme),
        ("/to-ssh", RefusalReason::Port),
    ] {
        assert_eq!(refusal(&read(open, &format!("{site}{path}")).await), reason);
    }
    let outcome = async |path: &str| read(open, &format!("{site}{path}")).await.head.outcome;
    assert!(matches!(
        outcome("/ask").await,
        Outcome::InputRequired {
            sensitive: false,
            ..
        }
    ));
    assert!(matches!(
        outcome("/secret").await,
        Outcome::InputRequired {
            sensitive: true,
            ..
        }
    ));
    assert!(matches!(
        outcome("/members").await,
        Outcome::CertificateRequired { .. }
    ));
    for path in ["/gone", "/big", "/slow"] {
        let outcome = outcome(path).await;
        assert!(
            matches!(outcome, Outcome::OriginFailed { .. }),
            "{path}: {outcome:?}"
        );
    }

    trust.pin(&format!("127.0.0.1:{port}"), [7; 32]);
    assert!(matches!(
        outcome("/notes").await,
        Outcome::CertificateChanged { .. }
    ));
}

async fn burrow(listener: TcpListener, asked: Arc<Mutex<Vec<String>>>) {
    loop {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 256];
        let read = tcp.read(&mut request).await.unwrap_or(0);
        let request = String::from_utf8_lossy(&request[..read]).into_owned();
        let reply: &[u8] = match request.as_str() {
            "\r\n" => b"iWelcome\t\t\t70\r\n0My notes\t/my notes\tlocalhost\t70\r\n.\r\n",
            "/my notes\r\n" => b"Mind the bins.\r\n.\r\n",
            "/find\tbins\r\n" => b"0My notes\t/my notes\tlocalhost\t70\r\n.\r\n",
            _ => b"",
        };
        asked.lock().unwrap().push(request);
        let _ = tcp.write_all(reply).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_reads_gopher_through_the_same_gateway() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(burrow(listener, asked.clone()));
    let site = format!("gopher://127.0.0.1:{port}");

    let public = gateway(policy(Reach::PublicInternet), trust()).await;
    let private = read(public, &format!("{site}/")).await;
    assert_eq!(refusal(&private), RefusalReason::PrivateNetwork);

    let open = gateway(policy(Reach::AnyNetwork), trust()).await;
    let page = async |path: &str| read(open, &format!("{site}{path}")).await;
    let search = page("/7/find").await;
    assert!(matches!(
        search.head.outcome,
        Outcome::InputRequired {
            sensitive: false,
            status: None,
            ..
        }
    ));
    for (path, reason) in [
        ("/8shell", RefusalReason::Scheme),
        ("/9/tool.zip", RefusalReason::Scheme),
        ("/0/x%0D%0AQUIT", RefusalReason::Address),
    ] {
        assert_eq!(refusal(&page(path).await), reason, "{path}");
    }
    assert!(
        !asked
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("QUIT"))
    );

    for (path, media_type, text) in [
        ("", "application/gopher-menu", "iWelcome"),
        ("/0/my%20notes", "text/plain", "Mind the bins."),
        ("/7/find?bins", "application/gopher-menu", "0My notes"),
    ] {
        let answer = page(path).await;
        assert!(answer.body.starts_with(text.as_bytes()), "{path}");
        assert_eq!(answer.head.gateway_saw_certificate, None);
        assert_eq!(
            answer.head.outcome,
            Outcome::Document {
                media_type: media_type.into(),
                status: None
            }
        );
    }
    let nothing = page("/0/gone").await;
    assert!(matches!(nothing.head.outcome, Outcome::OriginFailed { .. }));
    let ssh = read(open, "gopher://localhost:22/").await;
    assert_eq!(refusal(&ssh), RefusalReason::Port);
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_that_are_not_reads_are_refused_and_rates_hold() {
    let mut config = policy(Reach::PublicInternet);
    config.limits.per_client_per_minute = 3;
    let port = gateway(config, trust()).await;
    let (status, head, _) = http(port, "OPTIONS /v1/read", b"").await;
    assert_eq!(status, 204);
    assert!(head.contains("access-control-allow-origin: *"), "{head}");
    assert!(!head.contains("allow-credentials"));
    assert_eq!(http(port, "GET /v1/read", b"").await.0, 405);
    assert_eq!(http(port, "POST /elsewhere", b"{}").await.0, 404);
    assert_eq!(http(port, "POST /v1/read", b"{}").await.0, 400);
    assert_eq!(http(port, "POST /v1/read", &[b' '; 4096]).await.0, 400);
    assert_eq!(http(port, "POST /v1/read", b"not json").await.0, 400);
    let (status, head, _) = http(port, "POST /v1/read", b"{}").await;
    assert_eq!(status, 429);
    assert!(head.contains("retry-after"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_reads_micron_pages_when_the_gateway_has_a_reticulum_connection() {
    use retinue::endpoint::Endpoint;
    use retinue::identity::PrivateIdentity;
    use retinue::nomadnet::StaticNode;

    const PAGE: &[u8] = b">Moss garden\n`[The bins`:/page/bins.mu]\n";
    let endpoint = Arc::new(Endpoint::new(PrivateIdentity::from_secret_bytes(
        &[0x75; 64],
    )));
    let network = endpoint
        .listen_tcp(([127, 0, 0, 1], 0).into())
        .await
        .unwrap();
    let mut node = StaticNode::new();
    node.insert_page(b"/page/index.mu", PAGE.to_vec()).unwrap();
    node.insert_page(b"/page/big.mu", vec![b'x'; 200_000])
        .unwrap();
    node.register(&endpoint);
    let site = node.destination(endpoint.identity()).to_string();
    let served = Arc::new(AtomicUsize::new(0));
    let count = served.clone();
    tokio::spawn(async move {
        loop {
            let mut accepted = endpoint.accept_resource().await.unwrap();
            let (node, count) = (node.clone(), count.clone());
            tokio::spawn(async move {
                if let Ok(asked) = accepted.session.receive_request().await {
                    count.fetch_add(1, Ordering::SeqCst);
                    let _ = node.respond_to_request(&mut accepted.session, asked).await;
                }
            });
        }
    });

    let without = gateway(policy(Reach::PublicInternet), trust()).await;
    let index = format!("{site}:/page/index.mu");
    assert_eq!(refusal(&read(without, &index).await), RefusalReason::Scheme);

    let mut config = policy(Reach::PublicInternet);
    config.read.reticulum = Some(network);
    config.read.max_body_bytes = 100_000;
    let open = gateway(config, trust()).await;
    for path in ["/file/tool.zip", "/page/ask.mu`name=x", "/page/../x\0"] {
        let answer = read(open, &format!("{site}:{path}")).await;
        assert_eq!(refusal(&answer), RefusalReason::Address, "{path}");
    }
    assert_eq!(served.load(Ordering::SeqCst), 0);

    // A new node answers nobody until it has made its stamp, which can take a while.
    let mut answer = read(open, &index).await;
    for _ in 0..12 {
        if matches!(answer.head.outcome, Outcome::Document { .. }) {
            break;
        }
        answer = read(open, &index).await;
    }
    assert_eq!(
        answer.head.outcome,
        Outcome::Document {
            media_type: "text/micron; charset=utf-8".into(),
            status: None
        }
    );
    assert_eq!(answer.body, PAGE);
    assert_eq!(answer.head.final_url, index);
    let big = read(open, &format!("{site}:/page/big.mu")).await;
    assert!(
        matches!(big.head.outcome, Outcome::OriginFailed { .. }),
        "{:?}",
        big.head.outcome
    );
    let nobody = format!("{}:/page/index.mu", "0".repeat(32));
    assert!(matches!(
        read(open, &nobody).await.head.outcome,
        Outcome::OriginFailed { .. }
    ));
}
