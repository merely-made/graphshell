use page_load::wire::{Answer, Outcome, RefusalReason};
use smolweb_gateway::network::Reach;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::door::browser_carrier::read_native_message_async;

async fn asked(reads: &PageReads, address: &str) -> (usize, Result<Answer, String>) {
    let limits = WireLimits::default();
    let request = ReadRequest::new(address, &limits);
    let (mut ours, mut theirs) = tokio::io::duplex(8 * 1024 * 1024);
    answer(reads, &mut theirs, 7, &request).await.unwrap();
    let (mut parts, mut bytes) = (0, Vec::new());
    loop {
        match read_native_message_async(&mut ours).await.unwrap().unwrap() {
            BrowserHostMessage::PagePart {
                id: 7,
                bytes: part,
                last,
            } => {
                parts += 1;
                bytes.extend(URL_SAFE_NO_PAD.decode(part).unwrap());
                if last {
                    break;
                }
            },
            BrowserHostMessage::PageUnread { id: 7, problem } => return (parts, Err(problem)),
            other => panic!("unexpected {other:?}"),
        }
    }
    (
        parts,
        Ok(Answer::decode(&bytes, &request, &limits).unwrap()),
    )
}

fn anywhere() -> PageReads {
    PageReads::new(ReadPolicy {
        reach: Reach::AnyNetwork,
        ..ReadPolicy::default()
    })
}

#[tokio::test]
async fn a_long_page_arrives_whole_in_parts_the_browser_accepts() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let page = "a line of the garden notes\r\n".repeat(50_000);
    let sent = page.clone();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut line = [0; 64];
        let _ = stream.read(&mut line).await;
        stream.write_all(sent.as_bytes()).await.unwrap();
    });
    let (parts, read) = asked(&anywhere(), &format!("gopher://127.0.0.1:{port}/0/notes")).await;
    let read = read.unwrap();
    assert_eq!(parts, 3);
    assert!(matches!(read.head.outcome, Outcome::Document { .. }));
    assert_eq!(read.body, page.as_bytes());
}

#[tokio::test]
async fn addresses_the_device_does_not_read_are_refused() {
    for (address, expected) in [
        ("https://example.com/", RefusalReason::Scheme),
        ("gopher://127.0.0.1/", RefusalReason::PrivateNetwork),
        ("gemini://localhost:22/", RefusalReason::Port),
    ] {
        let (_, read) = asked(&PageReads::new(ReadPolicy::default()), address).await;
        assert!(
            matches!(read.unwrap().head.outcome, Outcome::GatewayRefused { reason, .. } if reason == expected),
            "{address}"
        );
    }
}

#[tokio::test]
async fn a_busy_device_says_so_at_once() {
    let reads = anywhere();
    let _held = reads
        .places
        .try_acquire_many(u32::try_from(READS_AT_ONCE).unwrap())
        .unwrap();
    let (_, read) = asked(&reads, "gopher://127.0.0.1/").await;
    assert_eq!(
        read.unwrap_err(),
        "this device is already reading other pages"
    );
}
