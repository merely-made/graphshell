//! P6: one immutable input, a bounded component store and private host
//! staging. A second export must make progress on this very same instance.
use crate::document_host::Watched;
use bytes::Bytes;
use chirograph::{ContentHash, ProjectionSnapshot, envelope};
use futures_channel::oneshot;
use wasmtime::component::{
    Access, Accessor, Component, FutureReader, HasSelf, Linker, StreamReader,
};
use wasmtime::{Engine, Store, StoreLimitsBuilder, ensure};

wasmtime::component::bindgen!({
    path: "../../../../crates/graphshell-endpoint/tests/streaming/wit",
    world: "receiver",
    imports: { "test:bounded/keyframes.read": store | trappable },
    exports: { default: async },
});
use test::bounded::{keyframes, staging};

const CHUNK: usize = 16 * 1024;
pub const TOTAL: usize = 256 * 1024 * 1024;
const GUEST: usize = 8 * 1024 * 1024;
const FUEL: u64 = 2_000_000_000;

struct State {
    limits: Watched,
    source: Option<Bytes>,
    stage: Vec<u8>,
    expected: usize,
    peak: usize,
    scenario: u32,
    live: bool,
    completion: Option<oneshot::Sender<Result<(), String>>>,
    paused: Option<oneshot::Sender<()>>,
    resume: Option<oneshot::Receiver<()>>,
}

impl keyframes::Host for State {}
impl<T: Send + 'static> keyframes::HostWithStore<T> for HasSelf<State> {
    fn read(
        mut access: Access<'_, T, Self>,
    ) -> wasmtime::Result<(StreamReader<u8>, FutureReader<Result<(), String>>)> {
        let bytes = access
            .get()
            .source
            .take()
            .ok_or_else(|| wasmtime::Error::msg("already read"))?;
        let (complete, answer) = oneshot::channel();
        access.get().completion = Some(complete);
        let stream = StreamReader::new(&mut access, bytes)?;
        let done = FutureReader::new(&mut access, async move {
            answer
                .await
                .map_err(|_| wasmtime::Error::msg("completion lost"))
        })?;
        Ok((stream, done))
    }
}

impl staging::Host for State {
    fn append(&mut self, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() || bytes.len() > CHUNK || bytes.len() > self.expected - self.stage.len()
        {
            return false;
        }
        if self.scenario == 4 && !self.stage.is_empty() {
            return false;
        }
        self.peak = self.peak.max(bytes.len());
        self.stage.extend_from_slice(&bytes);
        if self.stage.len() == self.expected {
            if self.scenario == 2 {
                *self.stage.last_mut().unwrap() ^= 1;
            }
            if self.scenario == 3 {
                self.live = false;
            }
            let result = if self.scenario == 1 {
                Err("late refusal".into())
            } else {
                Ok(())
            };
            self.completion.take().unwrap().send(result).is_ok()
        } else {
            true
        }
    }
}

impl<T: Send + 'static> staging::HostWithStore<T> for HasSelf<State> {
    async fn pause(accessor: &Accessor<T, Self>) {
        let resume = accessor.with(|mut a| {
            let host = a.get();
            host.paused.take().unwrap().send(()).unwrap();
            host.resume.take().unwrap()
        });
        let _ = resume.await;
    }
}

pub fn run(
    engine: &Engine,
    component: &Component,
    source: Bytes,
    nodes: usize,
    scenario: u32,
) -> wasmtime::Result<String> {
    let n = source.len();
    ensure!(n > CHUNK && n <= TOTAL && scenario <= 4, "invalid transfer");
    let mut stage = Vec::new();
    stage
        .try_reserve_exact(n)
        .map_err(|_| wasmtime::Error::msg("staging allocation"))?;
    let (paused, first) = oneshot::channel();
    let (ack, resume) = oneshot::channel();
    let state = State {
        limits: Watched {
            inner: StoreLimitsBuilder::new().memory_size(GUEST).build(),
            peak_bytes: 0,
            denied: 0,
        },
        source: Some(source.clone()),
        stage,
        expected: n,
        peak: 0,
        scenario,
        live: true,
        paused: Some(paused),
        resume: Some(resume),
        completion: None,
    };
    let mut linker = Linker::new(engine);
    let _output = crate::stubs::add_wasi_stubs(&mut linker)?;
    Receiver::add_to_linker::<State, HasSelf<State>>(&mut linker, |state| state)?;
    let mut store = Store::new(engine, state);
    store.limiter(|host| &mut host.limits);
    store.set_fuel(FUEL)?;
    store.set_epoch_deadline(u64::MAX / 2);
    let guest = crate::config::drive(Receiver::instantiate_async(&mut store, component, &linker))?;
    let (result, progress) = crate::config::drive(store.run_concurrent(async |accessor| {
        let consume = guest.call_consume(accessor, n as u64, CHUNK as u32);
        let sibling = async {
            first
                .await
                .map_err(|_| wasmtime::Error::msg("pause lost"))?;
            let seen = guest.call_progress(accessor).await?;
            ensure!(
                seen > 0 && seen <= CHUNK as u64 && seen < n as u64,
                "not a stalled transfer"
            );
            ack.send(())
                .map_err(|_| wasmtime::Error::msg("reader lost"))?;
            Ok(seen)
        };
        futures_util::future::try_join(consume, sibling).await
    }))??;
    let fuel = FUEL - store.get_fuel()?;
    let host = store.into_data();
    ensure!(
        host.limits.peak_bytes <= GUEST && host.limits.denied == 0,
        "guest memory"
    );
    // Neither intermediate chunks nor the guest's success are publishable.
    #[cfg(target_arch = "wasm32")]
    let before_verify = core::arch::wasm32::memory_size(0) * 65536;
    let verdict = match result {
        Err(error) => error,
        Ok(total) => {
            ensure!(total == n as u64 && host.stage.len() == n, "length");
            match envelope::open::<ProjectionSnapshot>(&host.stage) {
                Err(envelope::EnvelopeError::DigestMismatch) => "digest".into(),
                Err(other) => wasmtime::bail!("invalid envelope: {other}"),
                Ok(value) => {
                    ensure!(
                        value.scene.tables.items.len() == nodes
                            && value.scene.tables.relations.len() == nodes,
                        "graph mismatch"
                    );
                    ensure!(value.session.0 == "p6:public", "wrong public session");
                    ensure!(host.stage == source, "different sealed bytes");
                    if host.live {
                        "published".into()
                    } else {
                        "revoked".into()
                    }
                },
            }
        },
    };
    ensure!(
        verdict
            == [
                "published",
                "late refusal",
                "digest",
                "revoked",
                "cancelled"
            ][scenario as usize],
        "unexpected {verdict}"
    );
    let report = serde_json::json!({
        "outcome": verdict, "bytes": n, "staged": host.stage.len(), "reserved":host.stage.capacity(),
        "progress": progress, "chunk": host.peak, "guestPeak": host.limits.peak_bytes, "fuel":fuel,
        "published": if verdict == "published" { Some(ContentHash::of(&host.stage).to_string()) } else { None }
    });
    #[cfg(target_arch = "wasm32")]
    let report = {
        let mut measured = report;
        measured["beforeVerify"] = before_verify.into();
        measured
    };
    Ok(report.to_string())
}
