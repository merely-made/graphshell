//! The same upstream stream/future fixture on both admitted carriers.
//! Observe a real Pending write at the stream window, not a sleep.
use super::{Client, Mode, SettingsCalls, SettingsClient, settings, start_with};
use crate::{
    door::{DEADLINE, Socket},
    fixture,
};
use graphshell_endpoint::wit::testkit::FixtureEndpoint;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Poll};
use std::time::Instant;
use tokio::io::{AsyncWrite, split};
use tokio::sync::Notify;
use tokio::time::timeout;
use wit_bindgen_wrpc::wrpc_core::Framed;

pub struct Probe {
    source: fixture::Source,
    blocked: Notify,
    reset: Notify,
    written: AtomicUsize,
}
impl Probe {
    pub async fn send(&self, request: &[u8], socket: &mut Socket) -> io::Result<()> {
        match fixture::serve(self.source.clone(), request, Watch(socket, self)).await {
            Ok(()) => Ok(()),
            Err(wit_bindgen_wrpc::wrpc_core::ServeError::Response(error)) => {
                self.reset.notify_one();
                Err(error)
            },
            Err(other) => Err(io::Error::other(other)),
        }
    }
}

struct Watch<'a>(&'a mut Socket, &'a Probe);
impl AsyncWrite for Watch<'_> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.0).poll_write(cx, data);
        match &result {
            Poll::Pending
                if self.1.written.load(Ordering::Relaxed) >= yamux::DEFAULT_CREDIT as usize =>
            {
                self.1.blocked.notify_one();
            },
            Poll::Ready(Ok(n)) => {
                self.1.written.fetch_add(*n, Ordering::Relaxed);
            },
            _ => (),
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Condition {
    Valid,
    Refused,
    Corrupt,
    Cancel,
    Revoked,
}

async fn exercise(mode: Mode, condition: Condition) {
    let data = fixture::sealed();
    let mut source = fixture::source(data.clone());
    if condition == Condition::Refused {
        source.refuse = true;
    }
    if condition == Condition::Corrupt {
        let mut bad = data.to_vec();
        *bad.last_mut().unwrap() ^= 1;
        source.sealed = bad.into();
    }
    let probe = Arc::new(Probe {
        source,
        blocked: Notify::new(),
        reset: Notify::new(),
        written: AtomicUsize::new(0),
    });
    let (client, run) =
        start_with(mode, FixtureEndpoint::default(), 100, Some(probe.clone())).await;
    let (mut socket, mux) = match client {
        Client::Plain(socket) => (socket, None),
        Client::Mux(mux) => (mux.stream().await.unwrap(), Some(mux)),
    };
    let started = Instant::now();
    let (rx, tx) = split(&mut socket);
    let ((body, done), io) = fixture::api::read(Framed::new(tx, rx)).await.unwrap();
    let first = started.elapsed();
    if let Some(mux) = &mux {
        // Do not poll the body or its I/O. Wait for a full window, then
        // insist on a verified typed response from the same connection.
        probe.blocked.notified().await;
        let client = Client::Mux(mux.clone());
        tokio::task::spawn_blocking(move || {
            SettingsClient(client)
                .snapshot(settings::ABOUT.into())
                .unwrap()
                .unwrap();
        })
        .await
        .unwrap();
        let written = probe.written.load(Ordering::Relaxed);
        let produced = probe.source.produced.load(Ordering::Relaxed);
        println!("stalled: {written} framed bytes written, {produced} payload bytes produced");
        assert!(written < data.len());
        assert!(produced <= written + 2 * fixture::CHUNK);
    }
    if condition == Condition::Cancel {
        drop((body, done, io));
        drop(socket);
        probe.reset.notified().await;
        let mux = mux.unwrap();
        tokio::task::spawn_blocking(move || {
            SettingsClient(Client::Mux(mux))
                .snapshot(settings::ABOUT.into())
                .unwrap()
                .unwrap();
        })
        .await
        .unwrap();
        run.finish(0, 2).await;
        return;
    }
    if condition == Condition::Revoked {
        run.lapse.revoke();
    }
    let outcome = fixture::stage(body, done, io, data.len(), data.len())
        .await
        .and_then(|bytes| {
            run.lapse.check().map_err(|_| "revoked")?;
            Ok(bytes)
        });
    let elapsed = started.elapsed();
    match condition {
        Condition::Valid => {
            let staged = outcome.unwrap();
            assert_eq!(staged, data.as_ref());
            println!(
                "{mode:?}: {} verified bytes, first response {first:?}, verified {elapsed:?}",
                staged.len()
            );
        },
        Condition::Refused => assert_eq!(outcome.unwrap_err(), "refusal"),
        Condition::Corrupt => assert_eq!(outcome.unwrap_err(), "envelope"),
        Condition::Revoked => assert_eq!(outcome.unwrap_err(), "revoked"),
        Condition::Cancel => unreachable!(),
    }
    drop(socket);
    drop(mux);
    run.finish(0, usize::from(mode == Mode::Yamux)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sealed_bytes_and_a_live_sibling_at_a_full_window() {
    for mode in [Mode::Plain, Mode::Yamux] {
        for condition in [
            Condition::Valid,
            Condition::Refused,
            Condition::Corrupt,
            Condition::Revoked,
        ] {
            timeout(DEADLINE, exercise(mode, condition))
                .await
                .expect("transfer stalled");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resetting_a_full_stream_preserves_the_other_service() {
    timeout(DEADLINE, exercise(Mode::Yamux, Condition::Cancel))
        .await
        .expect("reset stalled");
}
