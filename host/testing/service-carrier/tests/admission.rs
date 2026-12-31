//! Qualification only. Keep the RC and Yamux out of product dependency trees.
#![cfg(any(target_os = "linux", windows))]
mod corpus;
mod door;
mod generated {
    wit_bindgen_wrpc::generate!({
        path: "../../../crates/graphshell-endpoint/tests/streaming/wit",
        world: "transfer",
        generate_all,
    });
}
mod bridge;
#[path = "../../../../crates/graphshell-endpoint/tests/streaming/fixture.rs"]
mod fixture;
mod large;
mod mux;
mod service;
mod wire;

use crate::door::{DEADLINE, Mode};
use crate::service::{Lapse, Providers};
use crate::wire::{Client, Count, Mux};
use chirograph::{CapabilityProfile, PresentationCapability, ProtocolVersion, SessionOpen};
use graphshell_endpoint::{
    channel::Transport,
    values::{Convert, projections as w},
    wit::{
        Calls, Failure, SessionCalls, WitCarrier,
        testkit::{self, Bell, FixtureEndpoint},
    },
};
use settings_wit::{SettingsCalls, bindings::Client as SettingsClient, testkit as settings};
use std::io;
use std::sync::Arc;
use std::time::Instant;
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::timeout;

struct Run {
    drivers: (Option<JoinHandle<()>>, JoinHandle<io::Result<()>>),
    services: Providers,
    lapse: Arc<Lapse>,
    requests: Count,
    responses: Count,
}

async fn start(mode: Mode, endpoint: FixtureEndpoint, allowance: usize) -> (Client, Run) {
    start_with(mode, endpoint, allowance, None).await
}

async fn start_with(
    mode: Mode,
    endpoint: FixtureEndpoint,
    allowance: usize,
    large: Option<bridge::Delivery>,
) -> (Client, Run) {
    let (client, server) = door::open(mode).await;
    let (client, requests) = wire::metered(client);
    let (server, responses) = wire::metered(server);
    let (services, mut routes, lapse) = Providers::start(endpoint, allowance);
    routes.large = large;
    let (client, drivers) = match mode {
        Mode::Plain => (
            Client::Plain(client),
            (
                None,
                tokio::spawn(async move { wire::serve(server, &routes, false).await }),
            ),
        ),
        Mode::Yamux => {
            let (client, driver) = mux::client(client);
            (
                Client::Mux(client),
                (Some(driver), tokio::spawn(mux::serve(server, routes))),
            )
        },
    };
    (
        client,
        Run {
            drivers,
            services,
            lapse,
            requests,
            responses,
        },
    )
}

impl Run {
    async fn finish(self, sessions: usize, reads: usize) {
        timeout(DEADLINE, async {
            if let Some(client) = self.drivers.0 {
                client.await.unwrap()
            }
            self.drivers.1.await.unwrap().unwrap();
            let (provider, owner) = self.services.join().await;
            assert_eq!(provider.gate.inner.closed.len(), sessions);
            assert_eq!(owner.gate.asked.len(), reads);
            if reads == settings::CALLS {
                assert!(owner.provider.chrome);
                assert_eq!(owner.provider.history, i64::MIN);
                assert_eq!(owner.provider.appearance_rev, 6);
            }
        })
        .await
        .expect("join the binding and all provider tasks");
    }
}

struct Borrow<'a>(&'a mut Client);
impl Transport for Borrow<'_> {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        self.0.call(frame)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn both_carriers_match_on_both_services() {
    let mut previous = None;
    for mode in [Mode::Plain, Mode::Yamux] {
        let (mut client, run) = start(
            mode,
            FixtureEndpoint::default(),
            testkit::CALLS_BEFORE_REVOCATION,
        )
        .await;
        let started = Instant::now();
        let pair = spawn_blocking(move || {
            let projection = testkit::run(&mut WitCarrier::new(Calls::new(Borrow(&mut client))));
            testkit::assert_outcomes(&projection);
            let settings = settings::run(&mut SettingsClient(client));
            settings::assert_outcomes(&settings);
            (projection, settings)
        })
        .await
        .unwrap();
        let elapsed = started.elapsed();
        let counters = (run.requests.clone(), run.responses.clone());
        run.finish(1, settings::CALLS).await;
        println!(
            "{mode:?} {} + {} outcomes, {} + {} bytes after open through shutdown, {:?} to last result",
            pair.0.len(),
            pair.1.len(),
            counters.0.bytes(),
            counters.1.bytes(),
            elapsed
        );
        if let Some(want) = previous {
            assert_eq!(pair, want);
        }
        previous = Some(pair);
    }
}

fn request() -> w::SessionOpen {
    SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
    }
    .convert()
    .unwrap()
}

fn calls(mux: &Mux) -> Calls<Client> {
    Calls::new(Client::Mux(mux.clone()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn blocked_notice_does_not_block_a_sibling_or_release() {
    let (client, run) = start(Mode::Yamux, FixtureEndpoint::belled(Bell::default()), 100).await;
    let Client::Mux(mux) = client else {
        unreachable!()
    };
    let mut control = calls(&mux);
    let mut waiting = calls(&mux);
    let (one, two, mut control) = spawn_blocking(move || {
        (
            control.open(None, request()).unwrap().0,
            control.open(None, request()).unwrap().0,
            control,
        )
    })
    .await
    .unwrap();
    let held = one.clone();
    let pending = spawn_blocking(move || waiting.wait_notice(&held));
    timeout(DEADLINE, run.lapse.parked.notified())
        .await
        .unwrap();
    let mut settings = SettingsClient(Client::Mux(mux.clone()));
    let (mut control, two) = spawn_blocking(move || {
        settings.snapshot(settings::ABOUT.into()).unwrap().unwrap();
        assert_eq!(control.take_notice(&two), Ok(None));
        control.close(one.clone()).unwrap();
        control.close(one).unwrap();
        (control, two)
    })
    .await
    .unwrap();
    assert!(matches!(pending.await.unwrap(), Err(Failure::Refused(_))));
    // A grant can expire while several independent waits are parked.
    let (three, mut control) =
        spawn_blocking(move || (control.open(None, request()).unwrap().0, control))
            .await
            .unwrap();
    let mut parked = Vec::new();
    for held in [two.clone(), three.clone()] {
        let mut waiting = calls(&mux);
        parked.push(spawn_blocking(move || waiting.wait_notice(&held)));
        timeout(DEADLINE, run.lapse.parked.notified())
            .await
            .unwrap();
    }
    run.lapse.revoke();
    for pending in parked {
        assert_eq!(pending.await.unwrap(), Err(Failure::Revoked));
    }
    spawn_blocking(move || {
        assert_eq!(control.take_notice(&two), Err(Failure::Revoked));
        control.close(two).unwrap();
        control.close(three).unwrap();
    })
    .await
    .unwrap();
    drop(mux);
    run.finish(3, 1).await;
}

// Capture an invocation from the real generated caller so the test can
// drop a channel at a precise point instead of waiting for a blocking call.
struct Record<'a>(&'a mut Vec<u8>);
impl Transport for Record<'_> {
    fn call(&mut self, bytes: Vec<u8>) -> io::Result<Vec<u8>> {
        *self.0 = bytes;
        Err(io::ErrorKind::WouldBlock.into())
    }
}
fn capture<T>(f: impl FnOnce(&mut Calls<Record<'_>>) -> Result<T, Failure>) -> Vec<u8> {
    let mut bytes = Vec::new();
    assert!(matches!(
        f(&mut Calls::new(Record(&mut bytes))),
        Err(Failure::Disconnected(_))
    ));
    assert!(!bytes.is_empty());
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn loss_during_a_wait_closes_the_binding_and_reconnect_refuses_its_keys() {
    use tokio::io::AsyncWriteExt;
    for mode in [Mode::Plain, Mode::Yamux] {
        let (mut client, run) = start(mode, FixtureEndpoint::belled(Bell::default()), 100).await;
        let (client, old) = spawn_blocking(move || {
            let held = Calls::new(Borrow(&mut client))
                .open(None, request())
                .unwrap()
                .0;
            (client, held)
        })
        .await
        .unwrap();
        let wait = capture(|calls| calls.wait_notice(&old));
        let (mut stream, control) = match client {
            Client::Plain(socket) => (socket, None),
            Client::Mux(mux) => (mux.stream().await.unwrap(), Some(mux)),
        };
        stream.write_all(&wait).await.unwrap();
        stream.flush().await.unwrap();
        timeout(DEADLINE, run.lapse.parked.notified())
            .await
            .unwrap();
        drop(stream);
        if control.is_some() {
            timeout(DEADLINE, run.lapse.cancelled.notified())
                .await
                .expect("pending invocation outlived its stream");
        }
        drop(control);
        run.finish(1, 0).await;

        let (client, run) = start(mode, FixtureEndpoint::default(), 100).await;
        spawn_blocking(move || {
            let mut next = Calls::new(client);
            let session = next.open(None, request()).unwrap().0;
            assert!(matches!(next.close(old), Err(Failure::Refused(_))));
            next.take_notice(&session).unwrap();
            next.close(session).unwrap();
        })
        .await
        .unwrap();
        run.finish(1, 0).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unread_acknowledgement_can_be_retried_without_closing_a_successor() {
    use tokio::io::AsyncWriteExt;
    let (client, run) = start(Mode::Yamux, FixtureEndpoint::default(), 100).await;
    let Client::Mux(mux) = client else {
        unreachable!()
    };
    let mut calls = calls(&mux);
    let (old, mut calls) = spawn_blocking(move || (calls.open(None, request()).unwrap().0, calls))
        .await
        .unwrap();
    let release = capture(|c| c.close(old.clone()));
    let mut socket = mux.stream().await.unwrap();
    socket.write_all(&release).await.unwrap();
    socket.flush().await.unwrap();
    // The provider has committed the release. Discard its acknowledgement.
    timeout(DEADLINE, run.lapse.closed.notified())
        .await
        .unwrap();
    drop(socket);
    spawn_blocking(move || {
        let next = calls.open(None, request()).unwrap().0;
        calls.close(old).unwrap();
        calls.take_notice(&next).unwrap();
        calls.close(next).unwrap();
    })
    .await
    .unwrap();
    drop(mux);
    run.finish(2, 0).await;
}
