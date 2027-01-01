//! P6: one immutable input, a bounded component store and private host
//! staging. A second export must make progress on this very same instance.
use crate::document_host::Watched;
use bytes::Bytes;
use chirograph::{
    ContentHash, ProjectionSnapshot,
    budget::{Budget, Limits},
    envelope,
};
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
    original: Bytes,
    progress: usize,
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
        if bytes.is_empty() || bytes.len() > CHUNK || bytes.len() > self.expected - self.progress {
            return false;
        }
        if self.scenario == 4 && self.progress != 0 {
            return false;
        }
        self.peak = self.peak.max(bytes.len());
        // Only this host-owned immutable input can take this path. A
        // genuine incoming stream still stages into a private destination.
        let end = self.progress + bytes.len();
        if self.original.get(self.progress..end) != Some(bytes.as_slice()) {
            return false;
        }
        self.progress = end;
        if self.progress == self.expected {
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

// Use the authenticated content size as an estimate for nested values
// and the actual first table as a lower bound on contiguous storage.
// Releasing a temporary reservation leaves the pages with the allocator.
// Failure just takes the ordinary fallible per-table path.
#[cfg(target_arch = "wasm32")]
fn prepare(input: usize, table: usize, allowance: usize) {
    let capacity = core::arch::wasm32::memory_size(0) * 65536;
    let free = capacity.saturating_sub(crate::allocations::live());
    if free >= input {
        return;
    }
    let Some(estimate) = input.checked_add(table) else {
        return;
    };
    let mut pages = Vec::<u8>::new();
    if pages.try_reserve_exact(estimate.min(allowance)).is_ok() {
        std::hint::black_box(&pages);
    }
}

pub fn run(
    engine: &Engine,
    component: &Component,
    source: Bytes,
    budget: &Budget,
    nodes: usize,
    scenario: u32,
) -> wasmtime::Result<String> {
    let base = crate::allocations::reset();
    let n = source.len();
    ensure!(n > CHUNK && n <= TOTAL && scenario <= 5, "invalid transfer");
    let _guest = budget.reserve(GUEST + CHUNK)?;
    let (paused, first) = oneshot::channel();
    let (ack, resume) = oneshot::channel();
    let state = State {
        limits: Watched {
            inner: StoreLimitsBuilder::new().memory_size(GUEST).build(),
            peak_bytes: 0,
            denied: 0,
        },
        source: Some(source.clone()),
        original: source.clone(),
        progress: 0,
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
    let staged_live = crate::allocations::live();
    let verdict = match result {
        Err(error) => error,
        Ok(total) => {
            ensure!(total == n as u64 && host.progress == n, "length");
            // The digest control corrupts an isolated copy, not a shared
            // source or an unchecked guest chunk.
            let _corruption = budget.reserve(if scenario == 2 { n } else { 0 })?;
            let mut invalid = Vec::new();
            let input = if scenario == 2 {
                invalid
                    .try_reserve_exact(n)
                    .map_err(|_| wasmtime::Error::msg("control allocation"))?;
                invalid.extend_from_slice(&source);
                *invalid.last_mut().unwrap() ^= 1;
                invalid.as_slice()
            } else {
                source.as_ref()
            };
            let budgeted = budget.available().min(n.saturating_mul(8));
            // The source remains charged separately throughout verification.
            let limits = Limits {
                bytes: budgeted,
                rows: n,
                work: n.saturating_mul(4),
                eager: if scenario == 5 {
                    0
                } else {
                    budgeted.min(n.saturating_mul(2))
                },
            };
            #[cfg(target_arch = "wasm32")]
            let hint = Some(prepare as fn(usize, usize, usize));
            #[cfg(not(target_arch = "wasm32"))]
            let hint = None;
            match budget.open_with_headroom::<ProjectionSnapshot>(input, limits, hint) {
                Err(envelope::EnvelopeError::DigestMismatch) => "digest".into(),
                Err(other) => wasmtime::bail!("invalid envelope: {other}"),
                Ok(value) => {
                    ensure!(
                        value.scene.tables.items.len() == nodes
                            && value.scene.tables.relations.len() == nodes,
                        "graph mismatch"
                    );
                    ensure!(value.session.0 == "p6:public", "wrong public session");
                    ensure!(
                        value.version == chirograph::ProtocolVersion::V1_4,
                        "projection outside the agreed 1.4 run"
                    );
                    ensure!(
                        value.presentation.bindings.len() == nodes
                            && value.presentation.offers.len() == nodes
                            && value.presentation.offers.values().all(|offers| {
                                matches!(offers.as_slice(), [offer] if offer.semantics.actions.len()==2)
                            }),
                        "missing E3 actions"
                    );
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
                "cancelled",
                "published",
            ][scenario as usize],
        "unexpected {verdict}"
    );
    let live = crate::allocations::live();
    let peak = crate::allocations::peak();
    let grows = crate::allocations::grows();
    let report = serde_json::json!({
        "hostAllocations":{"start":base,"staged":staged_live,"peak":peak,"end":live,"growthEvents":grows},
        "eager":scenario != 5, "outcome": verdict, "bytes": n, "staged": host.progress, "reserved":n, "privateStage":0,
        "progress": progress, "chunk": host.peak, "guestPeak": host.limits.peak_bytes, "fuel":fuel,
        "published": if verdict == "published" { Some(ContentHash::of(&source).to_string()) } else { None }
    });
    #[cfg(target_arch = "wasm32")]
    let report = {
        let mut measured = report;
        measured["beforeVerify"] = before_verify.into();
        measured
    };
    Ok(report.to_string())
}
