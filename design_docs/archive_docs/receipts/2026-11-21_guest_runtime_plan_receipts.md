# Receipts: guest runtime plan

Run evidence for `graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md`.

## 2026-11-21: P0 baseline and P1 on the projection guest

Machine: the Windows laptop. Graphshell at `09b1deed` plus the uncommitted probe. Wasmtime 51.0.0,
`js-component-bindgen` 2.19.1, `wasm-bindgen` 0.2.129, Node 24.11.0.

**P0, both guests rebuilt from current sources, then on Wasmtime 51 with its compiler:**

- `cargo update graphshell-endpoint` in `guest-projection` moved it from `0fa13d15` to `09b1deed`; both
  guests built for `wasm32-wasip2 --release`.
- `cargo test -p app-host --test projection`: 2 passed.
- `cargo test -p document-host`: 56 passed, 0 failed.
- `tool reference`: 20 calls written to `web/reference.json`.

**Conversion (`tool convert`):**

| Guest | Inner module | Two small modules | Glue | Total |
| --- | --- | --- | --- | --- |
| projection | 1,763,573 B | 478 B, 391 B | 393,262 B | 2,157,703 B |
| document | 63,362 B | 338 B, 303 B | 326,104 B | 390,106 B |

Both import the WASI stubs module; projection also imports `mere:script/projection-session`, document
imports `mere:script/caps`, `document-host`, `log` and `net`.

**Browser-side host:** `guest_runtime_web_host.wasm` builds for `wasm32-unknown-unknown --release`
(1,404,697 B); after `wasm-bindgen --target web`, 905,641 B of module and 13,705 B of glue.

**P1 on the projection guest:**

| Where | Calls equal | Sessions closed / open | Control (`differsAt`) |
| --- | --- | --- | --- |
| Node 24.11.0 | 20 of 20 | 1 / 0 | 3, as altered |
| Built-in browser, `Chrome/156.0.8078.100` | 20 of 20 | 1 / 0 | 3, as altered |

No console errors in the browser. `guest.run()` took 102 ms under Node and 130 ms and 1,444 ms on two
browser loads; these are single unrepeated readings, not a speed measurement.

Not run: the document guest in a browser, and so none of its three guards.

## 2026-11-21: P1 on the document guest

Machine: the Windows laptop. Graphshell at `a1a47e24`, everything rebuilt in the main checkout. Node
24.11.0; the built-in browser, `Chrome/156.0.8078.100`. `web-host` now carries `FetchGate` and
`limitMemory`: 954,043 B of module and 18,914 B of glue after `wasm-bindgen`. The bomb guest converts to
53,382 B of module and 290,972 B of glue.

`node run-node-document.mjs` and `document.html`; both report `passed: true` and every check true.

| Case | Node | Browser | Native outcome matched |
| --- | --- | --- | --- |
| Time limit, 1,000 ms: runaway loop | terminated at 1,015 ms | terminated at 1,008 ms | trapped |
| Control: a noop turn, same limit | applied in 1.9 ms | applied in 1.2 ms | completed |
| Memory cap 32 MiB: allocation bomb | trapped at 26,279,936 B | trapped at 26,279,936 B | trapped |
| Memory cap 64 MiB (the control) | trapped at 59,834,368 B | trapped at 59,834,368 B | trapped |
| Origin gate: `https://attacker.test/leak` | refused, native text | refused, native text | Refused, text Hello |
| Control: an allowed origin | applied, text changed | applied, text changed | Applied |
| Fetch cap 1: two fetches in a turn | second refused, native text | second refused, native text | Refused |
| Fetch cap 2 over two turns (the control) | both applied | both applied | Applied(1), Applied(2) |

After the time-limit trap the script is detached, the document is unchanged and a fresh worker completes
a turn. The bomb's trap is the guest's own (`unreachable`, its allocator failing) once the engine
refuses to grow past the written maximum. No console errors in the browser. The projection page and its
control were rerun on the same build: 20 of 20, 1 closed and 0 open, control caught at call 3.

Not run: Genet's DOM, any real network route, and any browser other than Chromium.

## 2026-11-21: P2, Pulley

Machine: the Windows laptop. Graphshell at `bab12eb9` plus the uncommitted probe and timing tests.
Wasmtime 51.0.0, rustc 1.100.0, Node 24.11.0. Commands are in that probe's README, kept under 2026-12-23 below.

**The unchanged hosts on Pulley.** Debug build, `cargo test -p document-host` with the Pulley flags:
56 passed, 0 failed, the same count as P0. Release build with `--include-ignored`, both packages, run
once on each backend; every `timing:` line names the backend that ran.

| Suite | Pulley | Compiler |
| --- | --- | --- |
| `app-host` (5, 3, 3) | all pass | all pass |
| `document-host` lib (36 run, 2 filtered) | pass | pass |
| `document-host` tests (1, 6, 1, 4, 4, 5) | all pass | all pass |
| two ignored doctests, forced by `--include-ignored` | fail to compile | fail to compile |

The skipped test (`discovers_native_mods_including_verso_and_nostrcore`) is ignored in the tree and
fails on both backends when forced.

**Timing readings**, medians within one run, one run per backend (a second projection run read 473 ms
and 40 ms):

| Reading | Pulley | Compiler | Ratio |
| --- | --- | --- | --- |
| Projection: compile the guest | 239.65 ms | 205.36 ms | 1.2 |
| Projection: instantiate | 0.258 ms | 0.232 ms | 1.1 |
| Projection: run the 20-call script (15 rounds) | 449.29 ms | 38.93 ms | 11.5 |
| Document: attach (10 rounds) | 19.47 ms | 19.21 ms | 1.0 |
| Document: one `set` turn (2,000 turns, 10 rounds) | 3,490.97 us | 110.42 us | 31.6 |
| Bomb: grow to a 256 MiB cap, compile included (7 rounds) | 55.80 ms | 55.46 ms | 1.0 |

Each timed run is checked: the projection transcript equals the native reference, each document turn
returns `Applied` with the next revision, the bomb traps.

**The arithmetic loop** (`tool time`, 50 million turns, the value checked against one worked out in
Rust, median of 5): compiler 44.0 ms, Pulley 336.3 ms, ratio 7.6. An earlier reading taken while other
builds ran was 67.9 ms and 736.0 ms, ratio 10.8, so these move with load.

**Wasmtime for `wasm32-unknown-unknown`** (`wasm-host`, release):

| Features | Outcome |
| --- | --- |
| `runtime`, `pulley` | compiles; the link wants `wasmtime_tls_get` and `wasmtime_tls_set`; with those supplied, 842,144 B, no imports |
| the same plus `component-model` | builds, 881,990 B, no imports |
| the same plus `std` | Wasmtime does not compile: 3 errors (`sys::mmap`, `Mmap`, `MmapVec::new_mmap`) |

**Pulley bytecode on that module in Node 24.11.0** (`run-node.mjs`; `tool precompile` wrote 2,440 B
for `pulley32` with signal traps, copy-on-write and memory reservations off): `run()` returned
1542256704, the expected value, on every call. Three runs of 9 calls each: medians 401.9, 466.5 and
421.2 ms, fastest 395 ms, slowest about 890 ms (the first call of a process). Each call also builds an
engine and deserializes the module.

Not run: a component or either guest on the wasm-built Wasmtime; that build in a browser page; async,
epochs or a memory cap there.

## 2026-11-22: P3, wasmi

Machine: the Windows laptop. Graphshell at `17e967bc` plus the uncommitted probe. wasmi 2.0.2, rustc
1.100.0, Node 24.11.0; the built-in browser, `Chrome/156.0.8078.100`. Commands are in
`guest-runtime-p3`'s README, kept under 2026-12-23 below. The module is 100 bytes; `run()` must return 1542256704.

| Where | Result | Time for the loop, compile included | Short fuel (1,000,000) |
| --- | --- | --- | --- |
| Native | right | 121.4 and 114.6 ms (median of 5, two builds) | cut off |
| Native, fuel counted | right | 136.4 and 168.7 ms (one run each) | |
| Node, wasmi as a wasm module | right | 1,390.6 ms (median of 5; 1,292 to 1,407) | cut off |
| Chromium, the same | right | 686.7 ms (median of 5; 667 to 1,712) | cut off |

The cut-off message is the same everywhere: "all fuel consumed by WebAssembly". No console errors in
the browser. The browser reading was taken with wasmi's default features (2,912,278 B); without its
text-format parser the module is 1,957,577 B, which is what the Node row and the tree now use.

Beside P2, the same loop on the same machine: Wasmtime's compiler 44.0 ms, Pulley natively 336.3 ms,
Pulley on a wasm-built Wasmtime in Node about 400 to 470 ms.

**The `tail-call` build** (`RUSTFLAGS="-C target-feature=+tail-call"`, 2,863,408 B, Node): four
unlimited runs took 931.0, 912.2, 908.6 and 931.1 ms with the right value; the first run with fuel
counted threw "Maximum call stack size exceeded" inside wasmi's `consume_fuel`.

Not run: any Graphshell guest or any component on wasmi; the module layer is a written sketch only.

## 2026-11-22: P4, Wasmer

Machine: the Windows laptop. Graphshell at `1071722f` plus the uncommitted probe. Wasmer 7.5.0,
wasm-bindgen 0.2.130 (library and CLI), Node 24.11.0; the built-in browser, `Chrome/156.0.8078.100`.
The module is P3's; `run()` must return 1542256704.

| Where | Result | Time for the loop, compile included |
| --- | --- | --- |
| Native, default flavour | did not build: "The Cranelift compiler backend is not supported on Windows. Use the V8 backend instead." | |
| Node, `js` flavour | right | 79.6 ms (median of 5; 65.6 to 125.6) |
| Chromium, `js` flavour | right | 59.1 ms (median of 5; 58.3 to 84.6) |

`wasmer_host_bg.wasm` is 604,811 B and its glue 19,261 B. No console errors in the browser. The first
`wasm-bindgen` attempt failed because the installed CLI was 0.2.129 and Wasmer's `js-sys` requires
0.2.130; a matching CLI was built into a scratch directory.

Not run: Wasmer natively; its `v8` flavour (the build downloads a prebuilt V8); any guard under `js`;
any Graphshell guest.

## 2026-11-23: P7, a guest on Wasmtime in a page

Machine: the Windows laptop. Graphshell at `39bd50c7` plus the probe. Wasmtime 51.0.0 with `runtime`,
`pulley` and `component-model`, no `std`; Node 24.11.0; the built-in browser, `Chrome/156.0.8078.100`.
Commands are in `host/testing/guest-runtime-p7/README.md`. The lane ran everything; `node run-node.mjs`
and the page were rerun afterwards on the same build and agree.

**Artefacts:** the wasm-built host 2,789,715 B, no imports. Bytecode for `pulley32`: projection
4,146,888 B, document 250,144 B, bomb 214,104 B. The guest components are 1,779,273 B, 74,111 B and
62,321 B.

**Projection guest:** equal to the native reference in 20 of 20 calls, 1 session closed and 0 open; a
reference altered at call 3 is caught at call 3. The same on native `pulley64` with the same settings
(the control that the bindings and settings are right), in Node and in Chromium. No console errors.

**Document guest, 13 cases and the persistence checks, all pass in the three places:**

| Guard | Case | Control |
| --- | --- | --- |
| Fuel | a runaway loop at 2,000,000 fuel traps, "all fuel consumed by WebAssembly" | a noop turn under the same fuel completes on 7,138 |
| Epoch | a `set` turn with deadline 1 and a tick on every import traps, "interrupt" | the same turn with nothing ticking applies |
| Epoch, its limit | a loop that calls no import is not stopped by the epoch; fuel ends it | |
| Store limit | the bomb at a 32 MiB cap traps at 26,279,936 B, 2 growths denied | at 64 MiB it reaches 59,834,368 B; a noop under 32 MiB has none denied |
| Fetch gate | a foreign origin is refused with the native text | an allowed origin applies |
| Fetch cap | a second fetch past a cap of 1 is refused | with a cap of 2 it applies |
| Script | turns persist the document and instance; a cut-off turn ends the script and a fresh attach completes a turn | a wrong expectation is reported as failing |

**Timing beside D1's route** (medians; Node shows two runs; the browser's timer is coarsened to
0.1 ms; D1's per-turn figure carries a listener added each turn in P1's supervisor):

| Workload | D1, the engine's own wasm | Wasmtime on Pulley, in wasm |
| --- | --- | --- |
| Projection, 20 calls, run only (7 rounds), Node | 60.8 / 53.3 ms | 578.2 / 556.8 ms |
| the same, Chromium | 49.3 ms | 517.5 ms |
| Projection, load to result, Chromium | 63.8 ms | 525.7 ms |
| Document `set` turn (200 turns, 5 rounds), Node | 0.275 / 0.251 ms | 0.038 / 0.044 ms |
| the same, Chromium | 0.253 ms | 0.037 ms |
| Document attach, Node | 82.8 / 76.5 ms | 0.47 / 0.32 ms |
| the same, Chromium | 22.5 ms | 0.3 ms |
| Bomb to a 256 MiB cap, Chromium | 51.3 ms | 27.0 ms |
| Runaway loop cut off | at its time limit (P1: 1,008 ms of 1,000) | by fuel: 2,000,000 in 23.7 ms; 50,000,000 in about 520 ms |

Deserializing the 4.1 MB projection bytecode took 1.9 ms in Node. Natively on the same cases, release,
15 rounds: the projection run 40.6 ms on the compiler and 482.3 ms on `pulley64`.

**What the page supplied:** the host module and the bytecode, copied in; nothing else. Not built for
the target: `wasmtime-wasi` ("This wasm target is unsupported by mio", then getrandom's "not supported
by default"). Not available: async (no stack switching on wasm32), a clock.

Not run: any browser but Chromium 156; Genet's DOM; a real network route; an epoch ticked from another
thread; size work on the host module.

## 2026-12-23: six probe directories retired (D14)

`document-script-p0`, `guest-runtime-p1` to `guest-runtime-p4` and `wasmtime-async-p1` were removed
from `host/testing/`. Their last revision is `44d4ff190`, so
`git show 44d4ff190:host/testing/<name>/README.md` still reads one and
`git archive 44d4ff190 host/testing/<name>` restores its sources. Each README is kept below as it
stood, with its commands, so the findings and limits the plan cites stay readable. None of the six
can be run from the tree any more, and none is a comparison to rerun. `guest-runtime-p7` stays. Its
timing page imported four files from `guest-runtime-p1/web/` for the paired D1 readings; it now reads
Pulley alone and takes nothing from the six.

### guest-runtime-p7 does not build at this revision

D14 asks that P7 still run without the sibling probes. It could not be run, with or without them.
Tried 2026-12-23 on Linux x86_64, rustc 1.100.1, Wasmtime 51.0.2, by the steps in P7's README:

- The three guests build for `wasm32-wasip2`.
- `tool/` stops with 44 errors, all in `shared/document_host.rs` and `shared/projection_host.rs`.
  The removal changed none of the tool's inputs.
- The cause is the WIT world. `net.fetch` and `projection-session.wait-notice` became async
  functions on 2026-12-17 (`9a2064c72`, `df0a9ce90`), the exported `handle-event` is async too, and
  `projection-session` has `mounts`, `query` and `retained-pages`, which the probe's host lacks, and
  a different `discover` and `open`. P7's two hosts implement the world as it stood on 2026-11-23.
  `bindgen!` over the current world asks for `wasmtime::component::Accessor`, which sits behind
  Wasmtime's `component-model-async` feature, and the probe's builds leave that feature out. Which
  revision first broke the build was not searched for.
- `wasm-host/` includes the same two files, so it was not built, and neither `run-node.mjs` nor the
  timing page was run. The edited `timing.js` passes `node --check` and nothing more.
- One reading towards a port: a crate that depends on Wasmtime 51.0.2 with `runtime`, `pulley`,
  `component-model` and `component-model-async`, without `std`, compiles for
  `wasm32-unknown-unknown`. That feature brings in Wasmtime's fiber crate, whose build for an
  architecture it has no stack switch for expects the embedder to supply one. Whether a concurrent
  call can run in the page without one was not tried. Findings 32 stands until it is.


### document-script-p0

Probe for Mere's DocumentScript substrate plan (2026-06-21, archived)
(§6 P0, plus the §10.3 transaction contract and §10.8). Drives the
`document-core` WIT world end to end across a real WebAssembly Component Model
boundary, synchronously, on released Wasmtime 45.

Origin: Mere's former `crates/probes/document-script-p0`, a local probe that was
never tracked. Standalone: `guest/` and `host/` are each their own workspace root
with their own `Cargo.lock`, outside the host workspace, and use the repository's
toolchain. Both depend only on crates.io (`wit-bindgen`, `wasmtime`,
`wasmtime-wasi`).

The library this probe led to is `host/crates/script/document-host`, which carries
the same world forward with a live genet `ScriptedDom`, capability grants,
quotas, and a `net` import.

#### Layout

```text
wit/world.wit   the mere:script@0.1.0 contract (document-core world)
guest/          direct-Rust component, cdylib -> wasm32-wasip2
host/           wasmtime 45 runner: links WASI + log + document-host, owns the document
```

#### The contract it exercises

- **Per turn**: the host delivers `handle-event(event) -> result<apply-batch,
  turn-error>`; the script pulls the snapshot it needs through the `inspect`
  host import, re-entrantly, scoped to `whole-document` or `subtree(node-id)`.
  `activate` and `deactivate` bracket the loop.
- **Node identity**: each `view-node` carries a host-assigned `node-id` plus a
  `content-hash` used for change detection, not addressing. Mutations are
  `set-text` / `remove` / `insert-before` / `append-child`, targeted by id with
  id-relative anchors.
- **Atomic apply**: an `apply-batch` cites `expected-revision`; the host applies
  all or nothing. `revision-conflict(u64)` carries the current revision,
  `unknown-node(node-id)` is reported before any change lands, `refused(string)`
  is the guest declining.
- **Capability linking**: the guest imports `log` and `document-host` from
  `mere:script`, and the host links exactly those two plus the WASI floor the
  `std` guest needs. Nothing else in `mere:script` is reachable.

#### Run

```sh
cd guest && cargo build --target wasm32-wasip2 --release && cd ..
cd host && cargo run
```

The host loads `../guest/target/wasm32-wasip2/release/*.wasm` by default and
drives eight turns: `set`, `append`, `insert`, `subtree`, `remove`, `stale`,
`bad-id`, `frobnicate`. Four mutations apply (revision 0 to 4), the scoped
`subtree` inspect is a no-op, the stale revision and unknown id are rejected by
the host, and `frobnicate` is declined by the guest. The final document is a
root with three paragraphs.

#### Findings

- **Toolchain**: wasmtime 45.0.2 requires rustc >= 1.93.0. This probe pinned
  1.93.0 locally when the workspace default was 1.92.0; the repository's own
  toolchain is now well past it, so the local pin is dropped.
- **Capability minimality costs a build mode**: a `std` guest on `wasm32-wasip2`
  imports the whole WASI world, so the host must grant WASI to instantiate at
  all. A component importing only the application capability needs a `no_std`
  build plus a hand-supplied allocator and mem / alloc-error intrinsics.
- **Instantiation fails when an imported interface is not linked**, observed
  with `wasi:io/error` before WASI was granted. Unimported means unreachable is
  a runtime mechanism, not an aspiration.

#### Not covered here

- Async (`events: stream<event>`, `apply: async`).
- Host-side conflict detection in a real `apply()` seam; the guest emits only
  the conflict shape.
- The interpreter-component lane (Nova / Rune) and the `no_std` minimal-cap
  guest.


### guest-runtime-p1

Probe for the guest runtime plan
(`design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md`),
P0 and P1: does a component guest run on a browser's own wasm engine and
reproduce what it does on Wasmtime?

The test article is `app-host`'s projection guest. Natively it runs a shared
script of calls against a fixture server and its transcript must equal a
native run of the same script. Here the same guest is converted to plain
modules, the same fixture server is compiled to wasm, and a page joins them.

- `tool/`: native. `reference` writes the native transcript; `convert` turns a
  component into modules and glue with the converter inside `jco`, used from
  Rust.
- `web-host/`: the fixture server as a `wasm32-unknown-unknown` library, plus
  the two pieces the document guest needs: `FetchGate` (the native
  `net.rs` origin rules compiled from the same file, with the count and origin
  order of `document-host`'s `src/host.rs`) and `limitMemory` (writes a memory
  maximum into a core module). Both have native unit tests.
- `web/`: the page, the shared runner, a Node runner and the WASI stubs.
  `projection/`, `document/`, `bomb/`, `host/` and `reference.json` are build
  products.

Each of `tool/` and `web-host/` is its own workspace root with its own lock.

```sh
# From host/: build the guest from current sources.
(cd crates/script/app-host/guest-projection && cargo update graphshell-endpoint \
  && cargo build --target wasm32-wasip2 --release)

cd testing/guest-runtime-p1/tool
cargo run -- reference ../web/reference.json
cargo run -- convert \
  ../../../crates/script/app-host/guest-projection/target/wasm32-wasip2/release/projection_guest.wasm \
  ../web/projection projection

cd ../web-host
cargo build --target wasm32-unknown-unknown --release
wasm-bindgen --target web --no-typescript --out-dir ../web/host \
  target/wasm32-unknown-unknown/release/guest_runtime_web_host.wasm

cd ../web
node run-node.mjs            # passes when the transcript matches
node run-node.mjs --control  # passes when an altered reference is caught
python3 -m http.server 8767  # then open http://localhost:8767/ and /?control
```

The page sets `window.__result`; `passed` is the verdict. A run passes when all
calls match the reference, the one session the guest opened was closed, and
none is left open.

#### The document guest and its guards

The second guest is `document-host`'s document guest, which natively runs
under a time limit, a memory cap, an origin gate and a per-turn fetch cap.
Here it runs on the engine's own wasm support with the same four guards, each
beside a control that must come out the other way (`web/run-document.js`):

- Time limit: the guest runs in a worker (`guest-worker.js`) and a supervisor
  (`supervisor.js`) terminates the worker when a turn passes its limit, because
  an engine cannot interrupt wasm from its own thread. A trapped turn ends the
  script, as natively; attaching again gives a fresh worker.
- The document is the supervisor's, not the worker's. Each turn the worker is
  sent the event and a snapshot of the document view, serves `inspect` from it
  and returns a batch, which the supervisor applies. A terminated worker leaves
  the document untouched. The document is a fixture (`document-fixture.js`):
  the native test page held as a plain tree, not Genet's DOM and not under
  test.
- Memory cap: `limitMemory` rewrites the guest's core module before it is
  compiled so its memory has a maximum, and the engine refuses growth itself.
- Origin gate and fetch cap: `FetchGate`, with fetching faked as the native
  tests fake it. No network is reached.
- `env.js` hides what differs between Node and a page (reading files, starting
  a worker), so the supervisor is the same code in both.

```sh
# The guests, built from current sources. The guests' `generate!` reads
# crates/script/wit/world.wit, which document-host's build.rs writes from
# graphshell-endpoint's wit/world.wit; run that first (or copy the file).
(cd crates/script/document-host/guest && cargo build --target wasm32-wasip2 --release)
(cd crates/script/document-host/guest-bomb && cargo build --target wasm32-wasip2 --release)

cd testing/guest-runtime-p1/tool
cargo run -- convert \
  ../../../crates/script/document-host/guest/target/wasm32-wasip2/release/document_core_guest.wasm \
  ../web/document document
cargo run -- convert \
  ../../../crates/script/document-host/guest-bomb/target/wasm32-wasip2/release/document_core_guest_bomb.wasm \
  ../web/bomb bomb

cd ../web-host
cargo test                   # FetchGate and limitMemory, natively
# then build the host module as above (it now includes both)

cd ../web
node run-node-document.mjs   # one JSON object; exit 0 when every case and control passes
python3 -m http.server 8767  # then open http://localhost:8767/document.html
```

`document.html` sets `window.__result` with `passed` and one entry per case.


### guest-runtime-p2

Probe for the guest runtime plan
(`design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md`),
P2: Wasmtime's interpreter, Pulley, in place of its compiler.

Two questions, two halves.

#### The same hosts on Pulley, natively

Nothing here: the hosts and their tests run unchanged. Wasmtime's build script
sets a `default_target_pulley` cfg on machines its compiler has no backend for,
and every `Config::new()` then targets Pulley. Passing that cfg by hand, with
the `pulley` feature on, gives the same build on this machine:

```sh
# From host/. A short --target-dir: the linker fails on long paths on Windows.
RUSTFLAGS="--cfg default_target_pulley" cargo test --release --no-fail-fast \
  -p app-host -p document-host --features wasmtime/pulley --target-dir C:/t/pulley-target \
  -- --include-ignored --nocapture --test-threads=1 --skip discovers_native_mods
# The compiler, for comparison: the same line without RUSTFLAGS, --features and --target-dir.
```

`--include-ignored` runs three timing readings (`timing_of_...` in
`app-host/tests/projection.rs`, `document-host/tests/document_script.rs` and
`tests/guarded.rs`). Each prints one `timing:` line that starts with the
backend that ran, `pulley` or `compiler`, which is the check that the flags
took. Two ignored doctests and the skipped ignored test fail the same way on
both backends and are not part of this.

This is how the probe selects Pulley, not how a product would: a build that
wants Pulley calls `Config::target`.

#### Wasmtime itself as a wasm module

- `wasm-host/`: the smallest Wasmtime host, built for `wasm32-unknown-unknown`
  with the runtime and Pulley and no compiler. It takes a module already
  compiled to Pulley bytecode and calls its `run` export. It supplies the two
  thread-local functions Wasmtime's embedded build asks its host for.
- `tool/`: native. `precompile` writes the probe module (a 50 million turn
  loop) as Pulley bytecode for that host; `time` runs the same module natively
  on the compiler and on Pulley; `expected` prints the value `run` must return.
- `run-node.mjs`: loads the host in Node, hands it the bytecode, checks the
  value and times the call.

Each of `wasm-host/` and `tool/` is its own workspace root.

```sh
cd testing/guest-runtime-p2/wasm-host
cargo build --release --target wasm32-unknown-unknown --target-dir C:/t/p2-wasm-target
# Also builds with --features component-model. --features std does not compile.

cd ../tool
cargo build --release --target-dir C:/t/p2-tool-target
C:/t/p2-tool-target/release/guest-runtime-p2-tool precompile ../module.cwasm
C:/t/p2-tool-target/release/guest-runtime-p2-tool time

cd ..
node run-node.mjs C:/t/p2-wasm-target/wasm32-unknown-unknown/release/guest_runtime_p2_wasm_host.wasm \
  module.cwasm "$(C:/t/p2-tool-target/release/guest-runtime-p2-tool expected)"
```

`run-node.mjs` passes when `run` returned the expected value. The module it
runs is a core module, not a component: no Graphshell guest has been run this
way.


### guest-runtime-p3

Probe for the guest runtime plan
(`design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md`),
P3: wasmi, an interpreter written in Rust that runs plain wasm modules and has
no component model. Two parts: a written account of what one of our
components is underneath, and one plain module run on wasmi.

#### What the projection component is, as plain modules

Read from the converted guest (`../guest-runtime-p1/web/projection/`), which
is the component taken apart.

**The inner module** (1.76 MB) is the guest's own code. It exports 8 things:
`memory`, `_initialize`, the three functions of its world (`run`,
`echo-failure`, `echo-notice`), a clean-up function for two of them
(`cabi_post_run`, `cabi_post_echo-failure`), and `cabi_realloc`, through which
a host asks the guest for memory to write a value into. It imports 35
functions:

- 11 from `mere:script/projection-session`: `open`, `discover`, eight
  `[method]session.*` functions and `[resource-drop]session`. This is the
  contract.
- 24 from WASI (`wasi:io`, `wasi:cli`, `wasi:clocks`): what the guest's
  standard library reaches for at start. Stubs that grant nothing satisfy all
  of them (P1).

Every one of those 35 has a core signature of integers and floats only. A
string is a pointer and a length into `memory`; a record is its fields laid
flat; a variant is a number saying which case, then its payload; a result too
wide to return is written where a pointer argument says; a `session` is a
32-bit handle.

**Two small modules** (478 B and 391 B) are plumbing: a table of 19 functions
the inner module's imports go through, filled in after the inner module
exists, because some imports need the inner module's own `memory` and
`cabi_realloc` to do their work.

**The wrapper** is everything that turns those integers back into values:
for each import, read the arguments out of guest memory, call the host, write
the result back (asking `cabi_realloc` for space); for each export, the
reverse, then call its `cabi_post_*`; and a table from 32-bit handles to the
host's sessions. On Wasmtime this is the component model. Converted for a
browser it is 393 KB of generated JavaScript.

#### The layer a module-only runtime would need

wasmi (and Wasmer) run the inner module but know nothing of the wrapper. To
run a Graphshell guest on one, the host has to supply the wrapper itself.

`script-witgen` reads a WIT interface and writes two things today: a client
over a transport, and a `Handler` trait with a dispatcher that decodes a call
from wRPC's encoding and calls the handler. The module layer would be a third
output over the same parse and the same `Handler` trait:

- for each function of an imported interface, a host function with the core
  signature, which lifts its arguments from guest memory by the Component
  Model's layout rules, calls the `Handler`, and lowers the result into guest
  memory through `cabi_realloc`;
- for each exported function, the reverse, with the `cabi_post_*` call;
- a handle table per resource, and the `[resource-drop]` function;
- the names the inner module imports them under (`[method]session.fetch` and
  so on).

It would cover what `script-witgen` already covers (the synchronous model:
primitives, records, variants, enums, flags, options, results, tuples, lists,
resources) and refuse the same things (async, streams, futures). The layout
rules are the published Canonical ABI; the generator would have to follow
them exactly, and the test for that already exists in kind: the projection
transcript, byte for byte against a native run.

Beside it, the guest would need building as a plain module, not a component,
and the 24 WASI imports either stubbed, as in P1, or avoided by building the
guest for a target with no WASI.

None of this is built. It is a sketch of the work, not a measure of it.

#### The probe

One plain module, the 50 million turn loop P2 timed, run by wasmi natively
and by wasmi built as a wasm module in a page.

- `wasmi-host/`: the library. `run(bytes, fuel)` instantiates the module and
  calls `run`; with fuel, a run that spends it all is cut off.
- `tool/`: native. `emit` writes the module; `time` runs it natively, then
  with fuel counted, then with too little fuel, which must be cut off;
  `expected` prints the value `run` must return.
- `web/`: the page, the shared runner and a Node runner. `module.wasm` and
  `wasmi_host.wasm` are build products.

```sh
cd testing/guest-runtime-p3/tool
cargo build --release --target-dir C:/t/p3-target
C:/t/p3-target/release/guest-runtime-p3-tool emit ../web/module.wasm
C:/t/p3-target/release/guest-runtime-p3-tool time ../web/module.wasm

cd ../wasmi-host
cargo build --release --target wasm32-unknown-unknown --target-dir C:/t/p3-target
cp C:/t/p3-target/wasm32-unknown-unknown/release/wasmi_host.wasm ../web/

cd ../web
node run-node.mjs            # exit 0 when run() is right and short fuel is cut off
python3 -m http.server 8769  # then open http://localhost:8769/
```

The page sets `window.__result`; `passed` is the verdict.

Building `wasmi-host` for wasm with `RUSTFLAGS="-C target-feature=+tail-call"`
makes wasmi choose its faster dispatch and the unlimited run finishes sooner,
but a run with fuel counted then overflows the engine's stack. The probe uses
the plain build.


### guest-runtime-p4

Probe for the guest runtime plan
(`design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md`),
P4: Wasmer. A desk study, each claim with its source, and the P3 module run
through Wasmer.

#### Desk study

Read 2026-11-22. Wasmer 7.5.0 was released 2026-10-01 and is MIT licensed
(`Cargo.toml` on `main`; the release page).

- **No component model, and none planned.** Issue 4439 ("WASI Preview 2
  Support", closed as not planned on 2024-08-20) carries the maintainers' only
  statement: "we don't plan to support the Component Model", because only one
  server-side runtime had committed to it and Wasmer "follows strictly the
  features supported by browsers". No other tracking issue was found. So
  Wasmer runs a guest's inner module and needs the same wrapper wasmi does
  (`../guest-runtime-p3/README.md`).
- **Three flavours of the Rust crate** (`lib/api/Cargo.toml`): `sys`, with its
  own compilers (`cranelift`, `singlepass`, `llvm`), the default; `v8`, which
  links a V8 engine; and `js`, "where `wasmer` will be compiled to WebAssembly
  to run in a JavaScript host", built on `wasm-bindgen` and `js-sys`. Its
  README says of `js` that "there is no engines or compilers available": the
  browser's engine runs the module. The wamr and wasmi backends were dropped
  in 7.2.0.
- **Windows.** Release 7.3.0: "Windows support has been removed from the Sys
  compiler backends". On this machine the default build stops with "The
  Cranelift compiler backend is not supported on Windows. Use the V8 backend
  instead." The `v8` feature's build script downloads a prebuilt V8 archive
  from `wasmerio/wee8-custom-builds` (`build.rs`); the probe did not take it.
- **Guards under `js`.** Nothing documents fuel, a memory limit or
  interruption for the `js` flavour. The metering and memory-limit examples
  require `cranelift`, and the interrupt feature depends on the `sys` runtime.
  Treat them as absent there until shown otherwise.
- **Direction.** The README leads with "Lightweight sandboxes for your apps
  and AI agents": a CLI, an SDK it calls alpha, and running in a browser.

Not read: the changelog, and the `js` backend's source.

#### The probe

`wasmer-host/` is one library: `run(bytes)` instantiates a module with no
imports and calls `run`. Natively it takes Wasmer's default flavour; for
`wasm32` it takes `js-default` and is wrapped with `wasm-bindgen`. `web/` has
the page, the shared runner and a Node runner; `module.wasm` (P3's, copied)
and `pkg/` are build products.

```sh
cp ../guest-runtime-p3/web/module.wasm web/   # after P3's `tool emit`

cd wasmer-host
cargo build --release --lib --target wasm32-unknown-unknown --target-dir C:/t/p4-target
# The wasm-bindgen CLI must match the wasm-bindgen the build resolved (0.2.130 here).
wasm-bindgen --target web --no-typescript --out-dir ../web/pkg \
  C:/t/p4-target/wasm32-unknown-unknown/release/wasmer_host.wasm

cd ../web
node run-node.mjs            # exit 0 when run() returned the expected value
python3 -m http.server 8770  # then open http://localhost:8770/

# Natively, where Wasmer's compilers build (not Windows):
cd ../wasmer-host && cargo run --release --bin time-native -- ../web/module.wasm 1542256704
```

The native run has not been made: this machine is Windows.


### wasmtime-async-p1

Wasmtime 45 component-model-async maturity probe: can a host-fulfilled async
import suspend and resume a component call (the DocumentScript suspension
question). `guest/` builds to a component on `wasm32-wasip2`; `host/` runs it.

```sh
cd guest && cargo build --target wasm32-wasip2 --release && cd ..
cd host && cargo run
```

Origin: Mere's former `crates/probes/wasmtime-async-p1`, a local probe that was
never tracked. `guest/` and `host/` are each their own workspace root with their
own `Cargo.lock`, outside the host workspace.

## 2026-12-29: current async guests

Graphshell `224d829c1` plus this change, Windows, Wasmtime 51.0.0.
Ran [the P7 command with a browser and timings](../../../host/testing/guest-runtime-p7/README.md#run)
from the root. Local logs and component inputs in
`Code/testing/graphshell/2026-12-29-p7-carriers/` (`p7-qualified.txt`,
`qualified/`). Each original component was built once and checked by
SHA-256 across both Pulley compilations. The host imported only
`env.wasmtime_fiber_init` and `env.wasmtime_fiber_switch`.

- Native Pulley64, Node 24.11.0 with JSPI enabled and headless Chrome
  159.0.8154.113: 22 projection outcomes matched the generated pipe
  reference. One session closed and none remained. Changing entry 3
  produced the first mismatch at 3. The RPC reference uses the RC; the
  page actually runs the component.
- All 13 document cases in each JS runtime matched the native control,
  including fuel and peak memory. The import-free loop consumed 2,000,000
  fuel. Memory peaks were 26,279,936 and 59,834,368 bytes at the 32 and
  64 MiB limits. With persistent turns and overlapping entry, trap and
  fresh attach, cross-cap comparison and a wrong expectation, 17/17
  checks passed. The projection and document runs counted 7 and 160
  fiber switches and checked complete teardown. Separate controls rejected
  missing JSPI, an absent native report and a one-unit fuel discrepancy
  (`negative.txt`).

| Host | Projection run only, ms | Document set turn, ms |
| --- | ---: | ---: |
| Native compiler | 6.473 | 0.0079 |
| Native Pulley64 | 184.120 | 0.0507 |
| Node, Pulley32 | 165.361 | 0.072 |
| Chromium, Pulley32 | 168.000 | 0.072 |

Medians, 15 native rounds and seven JS projection rounds. The JS turn
measurement uses 200 turns per round. Treat as a single machine reading;
other runs varied with host load. The old browser-engine comparison
is archived above. This run does not replace it or time a real DOM or
network fetch.
