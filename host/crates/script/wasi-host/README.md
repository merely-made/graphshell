# Running WASI programs in Graphshell

## Open in a native pane

From the Graphshell checkout:

```console
cargo run --manifest-path host/Cargo.toml -p graphshell-wasi-pane -- program.wasm
```

This opens a Cambium window with the [reusable Graphshell pane](../../views/wasi-pane/src/lib.rs).
It is a direct host, independent of Turnstone's pane registry. Check the
source digest, the adapter if present, arguments and access. **Show
interfaces** lists the component's imports and exports. **Run** checks the
file again before starting it. A replacement returns to inspection.
**New run** deliberately starts a separate execution.

For a command that waits for a line, allow time to type:

```console
cargo run --manifest-path host/Cargo.toml -p graphshell-wasi-pane -- --live --timeout-ms 120000 program.wasm -- --verbose
```

**Send line** adds a newline. **End input** closes stdin for the whole run.
The pane shows standard output and diagnostics separately as text, with an
omitted-byte count for earlier output outside the display. It doesn't
interpret HTML or terminal control sequences. Use the CLI for binary output.

**Close view** asks whether to stop or keep the last live run. Set
`--last-close ask|stop|keep` before the filename to choose that behavior.
**Reattach to run** follows the original execution, including any output
written while detached. Closing the application window exits this local
host and ends its runs. Keeping a run does not make it a resident job.

Use `--save-to PATH` before the filename to enable **Save binding**, which
creates a new file containing the comparison key. To explicitly launch
it later, supply the same inputs and use the key itself:

```powershell
$key = Get-Content -LiteralPath ./program.key -Raw
cargo run --manifest-path host/Cargo.toml -p graphshell-wasi-pane -- --launch $key.Trim() program.wasm
```

## Use the command line

```console
cargo run --manifest-path host/Cargo.toml -p wasi-host -- inspect program.wasm --wit
cargo run --manifest-path host/Cargo.toml -p wasi-host -- run program.wasm --stdin input.bin --env LANG=en -- --verbose
```

`inspect` reads one snapshot. It reports imports, exports, the candidate
role and whether this host can link it as a command and as an HTTP service.
`--wit` requests the decoded contract. A compatible program still needs
permission to run. Libraries and middleware can be inspected but not run.
The host does not install a mod.

The host runs WASI 0.2 and 0.3 commands and HTTP services. With both entries
of one kind it selects 0.3 and never retries the other entry. A component
that is a command and a service as well is entered as the mode asks: `run`
enters the command and `request` the service. For recognized Preview 1 commands it
preserves the original, reports the Wasmtime adapter, ABI and digests on
stderr, and checks the resulting component. The standard
[adapter](https://github.com/bytecodealliance/wasmtime/blob/release-51.0.0/crates/wasi-preview1-component-adapter/src/lib.rs#L2216-L2225)
turns a nonzero Preview 1 `proc_exit` into failure (status 1).

## Explicit inputs and repeat launches

The command sees its filename as the first argument. Put guest arguments
after `--`. Repeat `--env NAME=VALUE`, `--ro /guest=HOST_DIR` or
`--rw /guest=HOST_DIR` to supply only the variables and directories you
intend. The last option allows writes. Host environment variables, working
directory and network are not inherited. The CLI buffers `--stdin FILE`
(or `--stdin -` through EOF); otherwise input is closed. It writes separate
bounded stdout and stderr after completion. It is a pipe, not a terminal.
A run ends after one second unless `--timeout-ms N` before the file name
gives it longer.

For a repeat launch, save the key from **bind**. In PowerShell:

```powershell
$key = cargo run --quiet --manifest-path host/Cargo.toml -p wasi-host -- bind program.wasm --ro /data=./data
cargo run --manifest-path host/Cargo.toml -p wasi-host -- launch $key program.wasm --ro /data=./data
```

Binding does not execute the guest. A key checks the artifact, selected entry,
adapter, arguments, environment, stdin, directory mappings and network grants.
It names a directory, not a snapshot of its contents. Keep it private when
inputs are sensitive. The invocation must supply the grants again. Changed
bindings require fresh inspection and a deliberate new launch.

## Network grants

A run reaches nothing on the network unless an option names it. Each grant
stands alone: leave to send HTTP requests opens no socket, and leave to call
out does not permit answering.

| Option | What it allows |
| --- | --- |
| `--tcp HOST:PORT` | Calls to this address. A host name also allows looking that name up, and calls then reach only the addresses the run's own lookup found. |
| `--tcp-listen HOST:PORT` | Answering calls on this address of this machine, whoever calls. |
| `--udp HOST:PORT` | Packets to and from this address. |
| `--udp-listen HOST:PORT` | Receiving packets on this address, from anyone. |
| `--http ORIGIN` | HTTP requests to one origin, such as `https://example.com`. |

`*` stands for any host or any port. Repeat an option for more grants.
`wasi:http` hands a redirect back to the guest, so each hop is a request of
its own and needs its own grant. No request carries cookies or credentials
of the host. HTTPS trusts the Mozilla roots that `wasmtime-wasi-http` bundles,
not the certificates of the machine. A run holds at most `Budget::handles`
host resources and as many open requests. To withdraw a grant, stop the run.

## Ask an HTTP service

```console
cargo run --manifest-path host/Cargo.toml -p wasi-host -- request --header accept=text/plain GET http://service.test/hello service.wasm
```

`request` hands one request to the service and writes the answer's body to
standard output. The status, headers, trailers and what the guest logged go
to standard error. `--stdin FILE` supplies the request's body. The URL is
what the service sees: the host neither looks it up nor listens on a socket.
The exit status is 0 only if the answer arrived whole and the guest ended
without a trap.

## Embedding in a workspace

Use `Artifact::inspect` and `Command::prepare` off the UI thread. Call
`RunBook::launch` only on explicit dispatch. The host supplies the current
authorization check and a sandbox `Budget`. Keep one book per local authority,
not per window. The CLI uses `Budget::interactive()`.

- Store the returned `RunId` separately from each attached `ViewId`.
  Keep the view when moving it. Duplicate and restore with `attach`, which
  checks access again. A missing run stays unbound.
- Poll `read_next(view, limit)` for new bytes and capacity. Each view starts
  at zero and advances separately for each stream. Completion arrives when
  both streams have drained. `read` takes a full snapshot without advancing
  these cursors. Use `wait` only away from the UI, after input is complete.
- With `Inputs::live_stdin`, call `focus_input` before `write`. Retry
  any unwritten bytes later. Only the current writer can send `end_input`.
- Call `close` after a committed removal. `Ask` keeps the last view attached
  pending `Stop` or `KeepLocal`. Stop requests cancellation; check the actual
  outcome. Detached runs remain in `runs()`. Dropping the book requests
  cancellation. Use `forget` to release completed, detached output.
- For an HTTP service use `Service::prepare` and `RunBook::serve`. The service
  runs no code until `ask` hands it a request, and each request gets a fresh
  instance with its own budget. `answer(id, from)` returns the status,
  headers, trailers and the body after `from` as they arrive, `cancel` ends
  one request, and `release` gives its place back. `Answer::handler` tells how
  the guest's own work ended, which may be after its answer. Showing an
  answer neither listens on a port nor publishes a site.

To embed the graphical pane, depend on `graphshell-wasi-pane` with
`default-features = false`. Keep a `Workspace` per authority, supply launch
and read checks, and keep the `Pane` model across renderer changes.
Use `Workspace::open` for a user-selected local file. Only use
`launch_saved` for an explicit activation. Restore with `attach`; a stale
run stays unbound. Render with `render` and `CSS`; call `Pane::poll` while
busy and refresh on change. A view close returning `Close::Choose` defers
removal until resolved. Hosts may set a preference with `set_close_policy`.

## Verification

From `host/`, `cargo test -p wasi-artifact -p wasi-host` includes commands
and a service built by Rust for the repository's wasm32-wasip2 target. The
other two targets and the pane's prompt test need more:

```powershell
rustup target add wasm32-wasip1 wasm32-wasip2 wasm32-wasip3
$env:WASI_P3_CASES = 'C:\path\to\wasi-testsuite\tests\rust\testsuite\wasm32-wasip3'
cargo test -p wasi-artifact -p wasi-host -p graphshell-wasi-pane --tests -- --include-ignored
```

[`graphshell-wasm-tests`](../wasm-tests/README.md) runs the upstream suites
against this host, fetches the cases named above and records what is claimed.
