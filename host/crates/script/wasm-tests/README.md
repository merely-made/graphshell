# WebAssembly and WASI suites on Graphshell's hosts

`graphshell-wasm-tests` runs four upstream suites and compares what happened
with what is recorded here.

| Suite | What it runs | Host |
| --- | --- | --- |
| `core` | The [WebAssembly specification's](https://github.com/WebAssembly/spec/tree/main/test/core) language tests | The `guest-sandbox` engine every guest here runs on |
| `component` | The [component model's](https://github.com/WebAssembly/component-model/tree/main/test) tests | The same engine |
| `wasi-0.3` | The Rust programs for WASI 0.3 in the [WASI test suite](https://github.com/WebAssembly/wasi-testsuite) | `wasi-host`, with the files, sockets and servers each case names |
| `wasi-preview1` | The C, Rust and AssemblyScript programs for Preview 1 in the same suite | `wasi-host`, through the official adapter |

From `host/`:

```console
cargo run --release -p wasm-tests -- fetch ~/wasm-suites
cargo run --release -p wasm-tests -- run ~/wasm-suites
```

`fetch` needs git and the network. `run` needs neither. It exits with 0 only
if every result, every file and every claim is as recorded.

A machine without IPv6 cannot run eleven of the socket cases. Say so with
`--without ipv6`: they are then counted as skipped, and the claim about
sockets is reported as not disproved instead of holding.

`--features pulley` runs the suites on Wasmtime's interpreter instead of its
compiler. The interpreter has no shared memories, and one component case needs
them, so add `--without threads`. Every other result is the same.

## What is recorded

- `suites/*.sha256` name the upstream revision of each suite and hold a
  digest of every file in it. A missing case is `absent` and a different one
  `changed`, and neither is run. A file the inventory lacks is reported.
- `support.toml` holds the claims, the cases known not to pass with the
  reason, and what some cases require of the machine or the backend.

A known failure stays a failure in the report. A claim that covers one is
refused, and so is a claim whose cases did not all pass. `unsupported` means
the case passes once the features listed beside it are turned on, or the
host refuses the program before it starts. `list` prints every case with the
claim it supports, the reason it does not pass, or `no claim`.

Each case runs in a process of its own with a time limit, so `timed out` and
`crashed` are told apart from `failed`. The report of `--report FILE` has the
suite's revision, the host's build digest, Wasmtime's version, the compiler
backend and the target, then for each case its world, the grants it was
given, the digests of the component and the adapter, the checks made and
every one that was not met. A program's directory is a copy, compared with
the original afterwards. Keep reports out of the repository.

`--stock WASMTIME` runs the WASI programs on that executable instead. It
shows whether a difference is ours or Wasmtime's, and is not a result for
Graphshell.

## Taking a newer suite

```console
cargo run --release -p wasm-tests -- fetch ~/wasm-suites core --latest
cargo run --release -p wasm-tests -- record ~/wasm-suites crates/script/wasm-tests/suites core
cargo run --release -p wasm-tests -- run ~/wasm-suites core
```

Read the differences, then change `support.toml` where the new result is
right. `cargo test -p wasm-tests` checks that the driver notices each kind of
difference, and that the claims, known results and inventories agree.
