# P7: Wasmtime in a browser

This is the [guest runtime plan's second web route](../../../design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md#p7-a-guest-on-wasmtime-in-a-page-d9).
The browser runs a Wasmtime host as Wasm. That host interprets the actual
component guests as ahead-of-time Pulley32 bytecode. The control uses
the same Rust host on native Pulley64. The separate projection reference
runs generated wRPC calls over OS pipes. Only the reference uses the RC.

For [large keyframes](../service-carrier/README.md#large-graph-comparison),
the separate P6 runner sends the same sealed graph through a fourth
guest on the compiled native, Pulley64 and in-page Pulley32 hosts. The
ordinary projection and document checks below do not run that workload.

## Run

From Graphshell's root, with Rust targets `wasm32-wasip2` and `wasm32-unknown-unknown`,
a JSPI-capable Chromium, Node 24 or later and a 64-bit native host. For
example in PowerShell:

```powershell
$env:CARGO_TARGET_DIR = 'C:\t\cargo-targets\graphshell'
$out = "$HOME\Code\testing\graphshell\p7"
npm install --prefix $out --no-save --no-package-lock --ignore-scripts playwright-core
node host/testing/guest-runtime-p7/qualify.mjs --output $out --browser 'C:\Program Files\Google\Chrome\Application\chrome.exe' --time
```

The runner materializes the current ignored WIT from `graphshell-endpoint`,
uses the checkout's contracts for the projection guest, builds all three
guests once, saves their original bytes outside the served directory, builds
both hosts and checks the same component digest across both Pulley widths. Keep the two standalone Cargo workspaces on matching Wasmtime
versions. Wasmtime checks the target and configuration at load. Use only
locally produced, trusted artifacts: `Component::deserialize` is unsafe on
untrusted bytes. Do not accept a precompiled guest from a caller.

The runner writes import lists and reports under the output directory.
Omit `--time` to skip the timing runs. Omitting `--browser` avoids the
Playwright dependency and runs native and Node only. This does not
qualify a page. For a manual page, serve only the staged `site/` directory
on loopback and visit `/web/index.html` or `/web/timing.html`. Both expose
`window.__result`. To run just the RPC reference:

```powershell
cargo run --manifest-path host/testing/guest-runtime-p7/tool/Cargo.toml --no-default-features -- reference "$out\pipe.json"
```

## What counts

- Compare every projection outcome to the independent pipe transcript,
  including the session close. Require one closed and zero open. Alter
  reference entry 3 and require the first difference there.
- Require rather than optionally load the native control. Compare every
  document case against both its expectation and the control, including
  fuel, memory, denied growths and WASI calls. Exercise a pending fetch,
  refusal, persistent turns, reentry rejection, terminal traps and a fresh
  attach. Verify that an intentionally wrong expectation fails.
- Exercise fiber switches and require all stacks returned on teardown.
  Timings cover this probe, the compiler and native Pulley. The retired
  browser-engine probes are not dependencies or a current comparison.

## What the page supplies

- Wasmtime's `component-model-async` scheduler runs the typed async exports.
  `shared/projection_host.rs` shares the app host's typed imports and
  resource destructor. `shared/document_host.rs` checks the real origin rule
  against a deterministic fetch fixture. The finite fixture executor
  accepts self-wakes and reports an idle wait instead of parking JS.
- The wasm32 host provides Wasmtime TLS. Its two imports are Wasmtime's
  custom fiber hooks. `web/fibers.js` uses JavaScript Promise Integration
  (JSPI) to suspend Wasm execution and switches the Rust linear-memory
  stack pointer separately. Calls into a given host are exclusive, including
  store destruction. Node 24 needs `--experimental-wasm-jspi`; the runner
  passes it only where the API isn't already enabled.
- `shared/stubs.rs` links the narrow WASI 0.2 fixture, including zero
  clocks. The guests retain their actual async WIT. Neither stack switches
  nor deterministic fetch responses grant network access. Epoch ticks are
  generated at imports, not by a wall clock; the import-free loop needs fuel.
