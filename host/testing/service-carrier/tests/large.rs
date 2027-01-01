//! The same upstream stream/future fixture on both admitted carriers.
//! Observe a real Pending write at the stream window, not a sleep.
use super::{Client, Mode, SettingsCalls, SettingsClient, settings, start_with};
use crate::bridge::{Bridge, Delivery};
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
    WrongSession,
}

async fn exercise(mode: Mode, condition: Condition) {
    transfer(mode, condition, fixture::sealed(), false).await;
}

async fn connect(
    mode: Mode,
    relay: bool,
    condition: Condition,
    probe: Arc<Probe>,
) -> (Client, super::Run, Option<(Arc<Bridge>, super::Run)>) {
    let (client, run) = start_with(
        mode,
        FixtureEndpoint::default(),
        100,
        Some(Delivery::Direct(probe)),
    )
    .await;
    if relay {
        let Client::Mux(upstream) = client else {
            unreachable!()
        };
        // Exercise a valid public binding whose name differs from the sealed one.
        let mut session = crate::bridge::public();
        if condition == Condition::WrongSession {
            session.0 = "p6:other".into();
        }
        let bridge = Bridge::open(upstream, session).await;
        let (outer, binding) = start_with(
            mode,
            FixtureEndpoint::default(),
            100,
            Some(Delivery::Forward(bridge.clone())),
        )
        .await;
        (outer, binding, Some((bridge, run)))
    } else {
        (client, run, None)
    }
}

async fn read_settings(mux: crate::wire::Mux) {
    tokio::task::spawn_blocking(move || {
        SettingsClient(Client::Mux(mux))
            .snapshot(settings::ABOUT.into())
            .unwrap()
            .unwrap();
    })
    .await
    .unwrap();
}

async fn transfer(
    mode: Mode,
    condition: Condition,
    data: wit_bindgen_wrpc::bytes::Bytes,
    relay: bool,
) {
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
    let (client, run, inner) = connect(mode, relay, condition, probe.clone()).await;
    let (mut socket, mux) = match client {
        Client::Plain(socket) => (socket, None),
        Client::Mux(mux) => (mux.stream().await.unwrap(), Some(mux)),
    };
    let started = Instant::now();
    let (rx, tx) = split(&mut socket);
    let ((body, done), io) = fixture::api::read(fixture::bounded(tx, rx, data.len()))
        .await
        .unwrap();
    let first = started.elapsed();
    if let Some(mux) = &mux {
        // Do not poll the body or its I/O. Wait for a full window, then
        // insist on a verified typed response from the same connection.
        probe.blocked.notified().await;
        read_settings(mux.clone()).await;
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
        read_settings(mux.unwrap()).await;
        run.finish(0, 2).await;
        if let Some((bridge, provider)) = inner {
            bridge.close().await;
            provider.finish(1, 0).await;
        }
        return;
    }
    if condition == Condition::Revoked {
        run.lapse.revoke();
    }
    // Source and private destination coexist in this local comparison.
    let host_budget = chirograph::budget::Budget::new(256 * 1024 * 1024);
    let _source = host_budget.reserve(data.len()).unwrap();
    let _control = host_budget
        .reserve(if condition == Condition::Corrupt {
            data.len()
        } else {
            0
        })
        .unwrap();
    let outcome = fixture::stage(
        &host_budget,
        body,
        done,
        io,
        data.len(),
        data.len(),
        if relay || std::env::var_os("P6_KEYFRAME").is_some() {
            Some((
                inner
                    .as_ref()
                    .map_or_else(crate::bridge::public, |(bridge, _)| bridge.session()),
                chirograph::ProtocolVersion::V1_4,
            ))
        } else {
            None
        },
    )
    .await
    .and_then(|bytes| {
        run.lapse.check().map_err(|_| "revoked")?;
        Ok(bytes)
    });
    let elapsed = started.elapsed();
    match condition {
        Condition::Valid => {
            let staged = outcome.unwrap();
            assert_eq!(staged.charged(), data.len());
            assert_eq!(staged.as_slice(), data.as_ref());
            println!(
                "{mode:?}: {} verified bytes, first response {first:?}, verified {elapsed:?}",
                staged.len()
            );
        },
        Condition::Refused => assert_eq!(outcome.unwrap_err(), "refusal"),
        Condition::Corrupt => assert_eq!(outcome.unwrap_err(), "envelope"),
        Condition::Revoked => assert_eq!(outcome.unwrap_err(), "revoked"),
        Condition::WrongSession => assert_eq!(outcome.unwrap_err(), "session"),
        Condition::Cancel => unreachable!(),
    }
    drop(socket);
    drop(mux);
    run.finish(0, usize::from(mode == Mode::Yamux)).await;
    if let Some((bridge, provider)) = inner {
        bridge.close().await;
        provider.finish(1, 0).await;
    }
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

/// The qualification runner supplies the same temporary sealed E3 keyframe
/// to native delivery, the relay, and both component hosts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run with the E3 producer and an explicit transfer deadline"]
async fn e3_admitted_keyframe() {
    let data = crate::corpus::load();
    for (mode, relay) in [
        (Mode::Plain, false),
        (Mode::Yamux, false),
        (Mode::Yamux, true),
    ] {
        for condition in [
            Condition::Valid,
            Condition::Refused,
            Condition::Corrupt,
            Condition::Revoked,
            Condition::Cancel,
            Condition::WrongSession,
        ] {
            if !relay && condition == Condition::WrongSession {
                continue;
            }
            // A cancelled plain connection has no surviving sibling stream.
            if mode == Mode::Plain && condition == Condition::Cancel {
                continue;
            }
            timeout(
                crate::corpus::deadline(),
                transfer(mode, condition, data.clone(), relay),
            )
            .await
            .expect("E3 transfer deadline");
            println!("E3 {mode:?} relay={relay} {condition:?} passed");
        }
    }
}
