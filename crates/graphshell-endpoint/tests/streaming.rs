//! RC qualification of P6's stream + completion shape. This private loop
//! is not a service offer or a change to the portable projection contract.
#![cfg(all(feature = "wrpc", feature = "wit-testkit", any(unix, windows)))]

#[path = "streaming/fixture.rs"]
mod fixture;
use fixture::{CHUNK, Source, api, sealed, source};
use graphshell_endpoint::wit::MAX_VALUE;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::io::{duplex, split};
use wit_bindgen_wrpc::{futures::StreamExt, wrpc_core::Framed};

const CAPACITY: usize = 4096;
const MAX_BACKLOG: usize = 4 * CHUNK;

#[derive(Clone, Copy)]
enum Reader {
    Bounded(usize),
    CancelWhileStalled,
}

async fn transfer(
    source: Source,
    expected: usize,
    reader: Reader,
) -> Result<Vec<u8>, &'static str> {
    let (client, server) = duplex(CAPACITY);
    let produced = source.produced.clone();
    let paced = source.paced;
    let server = tokio::spawn(async move {
        let (rx, tx) = split(server);
        fixture::serve(source, rx, tx).await
    });
    let receive = async {
        let (rx, tx) = split(client);
        let ((mut body, completion), io) =
            api::read(Framed::new(tx, rx)).await.map_err(|_| "open")?;
        let mut io = std::pin::pin!(io);
        if !paced {
            // RC.3 probes a ready stream synchronously. This is a negative
            // control: a bounded socket alone does not bound codec buffering.
            let first = body.next().await.expect("one eager value");
            println!("eager first value: {} bytes", first.len());
            assert_eq!(first.len(), expected);
            assert_eq!(produced.load(Ordering::Relaxed), expected);
            assert!(first.len() > MAX_BACKLOG);
            return Err("over-buffered");
        }
        // Deliberately stall the consumer while still driving the I/O.
        for _ in 0..16 {
            let step =
                std::future::poll_fn(|cx| std::task::Poll::Ready(io.as_mut().poll(cx))).await;
            assert!(
                step.is_pending(),
                "completed before draining a pending stream"
            );
            tokio::task::yield_now().await;
        }
        let backlog = produced.load(Ordering::Relaxed);
        println!("produced before draining = {backlog}");
        assert!((1..=MAX_BACKLOG).contains(&backlog));
        let Reader::Bounded(limit) = reader else {
            return Err("cancelled");
        };
        fixture::stage(body, completion, io, expected, limit).await
    };
    let outcome = receive.await;
    let sent = server.await.unwrap();
    if matches!(outcome, Err("cancelled")) {
        assert!(sent.is_err(), "the producer must observe a lost reader");
        assert!(produced.load(Ordering::Relaxed) <= MAX_BACKLOG);
    } else if outcome.is_ok() {
        sent.unwrap();
    }
    outcome
}

#[tokio::test]
async fn paced_stream_stages_until_verified_completion() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let data = sealed();
        let n = data.len();
        assert!(n > MAX_VALUE);
        use Reader::{Bounded, CancelWhileStalled};
        let good = transfer(source(data.clone()), n, Bounded(n)).await.unwrap();
        assert_eq!(good, data.as_ref());
        println!("{n} sealed bytes delivered");
        let mut bad = data.to_vec();
        bad[n - 1] ^= 1;
        let denied = Source {
            refuse: true,
            ..source(data.clone())
        };
        for (src, expected, limit, reason) in [
            (source(data.clone()), n, CancelWhileStalled, "cancelled"),
            (denied, n, Bounded(n), "refusal"),
            (source(bad.into()), n, Bounded(n), "envelope"),
            (source(data.clone()), n + 1, Bounded(n + 1), "length"),
            (source(data.clone()), n - 1, Bounded(n), "length"),
            (source(data), n, Bounded(n - 1), "budget"),
        ] {
            assert_eq!(transfer(src, expected, limit).await.unwrap_err(), reason);
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn an_always_ready_producer_collapses_into_one_oversize_value_on_rc3() {
    let data = sealed();
    let n = data.len();
    let eager = Source {
        paced: false,
        ..source(data)
    };
    let result = tokio::time::timeout(
        Duration::from_secs(10),
        transfer(eager, n, Reader::Bounded(n)),
    )
    .await
    .unwrap();
    assert_eq!(result.unwrap_err(), "over-buffered");
}
