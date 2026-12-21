# Running a WASI command in Graphshell

From the Graphshell checkout, use the native Rust host:

```console
cargo run --manifest-path host/Cargo.toml -p wasi-host -- inspect program.wasm --wit
cargo run --manifest-path host/Cargo.toml -p wasi-host -- run program.wasm --stdin input.bin --env LANG=en -- --verbose
```

`inspect` reads one snapshot. It reports imports, exports, the candidate
role and whether the native command host can link it. `--wit` requests the
decoded contract. A compatible command still needs permission to run.
Libraries, HTTP services and middleware can be inspected; this host runs
commands only. It does not install a mod.

The host runs WASI 0.2 and 0.3 commands. With both entries it selects 0.3
and never retries the other entry. For recognized Preview 1 commands it
preserves the original, reports the Wasmtime adapter, ABI and digests on
stderr, and checks the resulting component. The standard
[adapter](https://github.com/bytecodealliance/wasmtime/blob/release-51.0.0/crates/wasi-preview1-component-adapter/src/lib.rs#L2216-L2225)
turns a nonzero Preview 1 `proc_exit` into failure (status 1).

## Explicit inputs and repeat launches

The command sees its filename as the first argument. Put guest arguments
after `--`. Repeat `--env NAME=VALUE`, `--ro /guest=HOST_DIR` or
`--rw /guest=HOST_DIR` to supply only the variables and directories you
intend. The last option allows writes. Host environment variables, working
directory and sockets are not inherited. The CLI buffers `--stdin FILE`
(or `--stdin -` through EOF); otherwise input is closed. It writes separate
bounded stdout and stderr after completion. It is a pipe, not a terminal.

For a repeat launch, save the key from **bind**. In PowerShell:

```powershell
$key = cargo run --quiet --manifest-path host/Cargo.toml -p wasi-host -- bind program.wasm --ro /data=./data
cargo run --manifest-path host/Cargo.toml -p wasi-host -- launch $key program.wasm --ro /data=./data
```

Binding does not execute the guest. A key checks the artifact, selected entry,
adapter, arguments, environment, stdin and directory mappings. It names a
directory, not a snapshot of its contents. Keep it private when inputs are
sensitive. The invocation must supply the grants again. Changed bindings
require fresh inspection and a deliberate new launch.

## Embedding in a workspace

Use `Artifact::inspect` and `Command::prepare` off the UI thread. Call
`RunBook::launch` only on explicit dispatch. The host supplies the current
authorization check and a sandbox `Budget`. Keep one book per local authority,
not per window. The CLI uses `Budget::interactive()`.

- Store the returned `RunId` separately from each attached `ViewId`.
  Keep the view when moving it. Duplicate and restore with `attach`, which
  checks access again. A missing run stays unbound.
- Poll `read` for bounded bytes, capacity and completion. Maintain a cursor
  per view. Use `wait` only away from the UI, after input is complete.
- With `Inputs::live_stdin`, call `focus_input` before `write`. Retry
  any unwritten bytes later. Only the current writer can send `end_input`.
- Call `close` after a committed removal. `Ask` keeps the last view attached
  pending `Stop` or `KeepLocal`. Stop requests cancellation; check the actual
  outcome. Detached runs remain in `runs()`. Dropping the book requests
  cancellation. Use `forget` to release completed, detached output.

## Verification

From `host/`, `cargo test -p wasi-artifact -p wasi-host` includes commands
built by Rust for the repository's wasm32-wasip2 target. To include Preview 1,
0.3 and the supported [upstream Rust cases](https://github.com/WebAssembly/wasi-testsuite/tree/prod/testsuite-base/tests/rust/testsuite/wasm32-wasip3),
point `WASI_P3_CASES` at that precompiled directory including its JSON files:

```powershell
rustup target add wasm32-wasip1 wasm32-wasip2 wasm32-wasip3
$env:WASI_P3_CASES = 'C:\path\to\tests\rust\testsuite\wasm32-wasip3'
cargo test -p wasi-artifact -p wasi-host --tests -- --include-ignored
```

`tests/upstream.rs` lists the cases and checks their operations against the
embedded provider. This is a subset, not a whole-suite conformance claim.
