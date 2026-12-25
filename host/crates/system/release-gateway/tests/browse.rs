use std::sync::Arc;

use muniment::MemoryBackend;
use release_gateway::{Gateway, HttpListenerPolicyV1, PolicyError, Route, Shelf};
use site_model::site_log::{SiteLogLimits, SiteLogTrust, verify_site_log};
use site_model::{Page, PublishedPageV1, PublishedSnapshotV1, SiteFormat};
use stickleback::edition::{
    ContentRef, EditionBody, EditionId, EditionKind, EditionOperation, EditionWriter, Provenance,
    SigningKey, encode_evidence,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Publisher {
    log: [u8; 32],
    writer: EditionWriter,
    editions: Vec<EditionOperation>,
}

fn snapshot(home: &str) -> Vec<u8> {
    let page = |path: &str, source: &str| {
        let metadata = Page {
            path: path.into(),
            author: "A. Writer".into(),
            language: "en".into(),
            classification: 0,
            published: String::new(),
            modified: String::new(),
            abstract_source: "# Home\n".into(),
        };
        let source = source.as_bytes().to_vec();
        (format!("/{path}"), PublishedPageV1 { metadata, source })
    };
    PublishedSnapshotV1 {
        version: 1,
        format: SiteFormat::Gemini,
        pages: [page("index.gmi", home), page("notes.gmi", "# Notes\nTwo.\n")].into(),
    }
    .encode()
    .unwrap()
}

impl Publisher {
    fn new() -> Self {
        let key = SigningKey::generate();
        Self {
            log: *key.verifying_key().as_bytes(),
            writer: EditionWriter::new(key),
            editions: vec![],
        }
    }

    fn publish(&mut self, snapshot: &[u8]) -> Vec<u8> {
        let snapshot = PublishedSnapshotV1::decode(snapshot).unwrap();
        let body = EditionBody {
            kind: EditionKind::Site,
            content: ContentRef::Snapshot {
                digest: EditionId(snapshot.digest().unwrap()),
            },
            provenance: Provenance {
                source: "gateway-test".into(),
                created_ms: 5,
            },
            fork_of: None,
            hints: vec![],
            sealed: None,
        };
        self.editions.push(self.writer.append(&body).unwrap());
        encode_evidence(&self.editions)
    }

    fn name(&self) -> String {
        self.log.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

struct Browser(std::net::SocketAddr);

struct Got {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Got {
    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap()
    }
}

impl Browser {
    async fn ask(&self, method: &str, path: &str, extra: &str) -> Got {
        let mut stream = tokio::net::TcpStream::connect(self.0).await.unwrap();
        let request =
            format!("{method} {path} HTTP/1.1\r\nhost: test\r\nconnection: close\r\n{extra}\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(answer[..end].to_vec()).unwrap();
        Got {
            status: head[9..12].parse().unwrap(),
            head,
            body: answer[end + 4..].to_vec(),
        }
    }

    async fn get(&self, path: &str) -> Got {
        self.ask("GET", path, "").await
    }
}

async fn open(shelf: &Arc<Shelf<MemoryBackend>>, front: Option<[u8; 32]>) -> Browser {
    let gateway = Arc::new(Gateway::new(shelf.clone(), Route::Clearnet, front));
    let listener = Gateway::<MemoryBackend>::bind(&HttpListenerPolicyV1::loopback(0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(gateway.serve(listener, 8));
    Browser(address)
}

#[tokio::test]
async fn a_release_opens_as_web_pages_beside_the_evidence_for_it() {
    let mut publisher = Publisher::new();
    let pages = snapshot("# Home\n=> /notes.gmi Notes\n=> lost.gmi Lost\n<script>x</script>\n");
    let editions = publisher.publish(&pages);
    let shelf = Arc::new(Shelf::new(MemoryBackend::new()));
    let browser = open(&shelf, Some(publisher.log)).await;
    let site = publisher.name();
    assert_eq!(browser.get(&format!("/{site}/")).await.status, 404);
    let put = shelf.put(publisher.log, editions.clone(), pages.clone(), 10);
    put.await.unwrap();

    let front = browser.get("/").await;
    assert_eq!(front.status, 307);
    assert!(front.head.contains(&format!("location: /{site}/")));
    let home = browser.get(&format!("/{site}/")).await;
    assert_eq!(home.status, 200);
    assert!(home.head.contains("content-type: text/html"));
    assert!(home.head.contains("content-security-policy: default-src 'none'"));
    let text = home.text();
    assert!(text.contains("<a href=\"notes.html\">Notes</a>"), "{text}");
    assert!(text.contains("Lost (lost.gmi)"));
    assert!(!text.contains("<script>"));
    assert!(text.contains("Your browser has not checked them itself"));
    let notes = browser.get(&format!("/{site}/notes.html")).await;
    assert!(notes.text().contains("Two."));
    let style = browser.get(&format!("/{site}/assets/page.css")).await;
    assert!(style.head.contains("content-type: text/css"));

    let statement = browser.get(&format!("/{site}/release.json")).await;
    let statement: serde_json::Value = serde_json::from_slice(&statement.body).unwrap();
    assert_eq!(statement["checked_against"], "supplied_and_remembered_history");
    assert_eq!(statement["sequence"], 0);
    let release = statement["release"].as_str().unwrap();
    assert!(home.head.contains(&format!("mere-release: {release}")));
    let evidence = browser.get(&format!("/{site}/editions.bin")).await.body;
    let original = browser.get(&format!("/{site}/snapshot.json")).await.body;
    let trust = SiteLogTrust {
        log_key: publisher.log,
    };
    let checked =
        verify_site_log(&trust, &evidence, &original, 11, SiteLogLimits::default()).unwrap();
    assert_eq!(checked.edition.id.to_hex(), release);

    let known = format!("if-none-match: \"{release}/index.html\"\r\n");
    let again = browser.ask("GET", &format!("/{site}/"), &known).await;
    assert_eq!((again.status, again.body.len()), (304, 0));
    assert_eq!(browser.ask("POST", "/", "").await.status, 405);
    let about = browser.get("/gateway.json").await;
    assert!(about.text().contains("\"route\": \"clearnet\""));
    assert!(about.text().contains("the reader's address"));

    shelf.keep_only(|_| false);
    assert_eq!(browser.get(&format!("/{site}/")).await.status, 404);
}

#[tokio::test]
async fn a_changed_forged_or_older_release_never_reaches_the_shelf() {
    let mut publisher = Publisher::new();
    let (first, second) = (snapshot("# Home\nOne.\n"), snapshot("# Home\nTwo.\n"));
    let old = publisher.publish(&first);
    let new = publisher.publish(&second);
    let shelf = Arc::new(Shelf::new(MemoryBackend::new()));
    let browser = open(&shelf, None).await;
    let page = format!("/{}/", publisher.name());

    let changed = snapshot("# Home\nTwo!\n");
    let put = shelf.put(publisher.log, new.clone(), changed.clone(), 1);
    assert!(put.await.is_err());
    let mut forger = Publisher::new();
    let forged = forger.publish(&changed);
    let put = shelf.put(publisher.log, forged.clone(), changed.clone(), 2);
    assert!(put.await.is_err());
    assert_eq!(browser.get(&page).await.status, 404);

    let put = shelf.put(publisher.log, new.clone(), second.clone(), 3);
    put.await.unwrap();
    for (editions, snapshot) in [(old, first), (new, changed.clone()), (forged, changed)] {
        let put = shelf.put(publisher.log, editions, snapshot, 4);
        assert!(put.await.is_err());
        assert!(browser.get(&page).await.text().contains("Two."));
    }
    assert_eq!(browser.get("/").await.status, 404);
}

#[test]
fn only_an_explicitly_public_listener_leaves_this_machine() {
    let mut policy = HttpListenerPolicyV1::loopback(80);
    assert_eq!(policy.check(), Ok(()));
    policy.listen = "0.0.0.0:80".parse().unwrap();
    assert_eq!(policy.check(), Err(PolicyError::NotPublic(policy.listen)));
    policy.public = true;
    assert_eq!(policy.check(), Ok(()));
    let read = |text: &str| serde_json::from_str::<HttpListenerPolicyV1>(text);
    assert!(!read(r#"{"version":1,"listen":"0.0.0.0:80"}"#).unwrap().public);
    assert!(read(r#"{"version":1,"listen":"127.0.0.1:80","tls":true}"#).is_err());
}
