# Service carrier qualification

Run from Graphshell's root on Windows or Linux:

```sh
cargo test --manifest-path host/Cargo.toml -p service-carrier-qualification --features wrpc --test admission -- --nocapture --test-threads=1
cargo test -p graphshell-endpoint --features wit-ipc,wit-testkit,relay --lib --test dispatch --test transport --test relay_over_wit --test wit_carrier --test wit_verbs --test streaming -- --nocapture
```

The first command opens a fresh named pipe or Unix socket per binding.
Both ends live in the test process. Djinn checks the connected peer and
a route grant for this test app. Windows checks its image; Linux uses a
disposable launch handle issued by the test. Reject an ungranted app,
then a wrong channel. Complete the challenge and Ostiary's channel opening
on the successful attempt. This never contacts an installed resident.

After `ChannelOpened`, compare the **same generated calls** in two modes:

- **Plain:** request, response, repeat. A pending response holds up the
  next call. There is no extra length wrapper around wRPC.
- **Yamux:** open a stream per invocation. Drive the connection while calls
  wait. There are eight call slots and eight initial windows of receive
  credit in this fixture. wRPC paths *within* a call carry the body's
  stream and completion. A reset ends its own invocation. A disconnect
  ends the binding, including idle sessions. On orderly shutdown, keep
  reading after flushing Yamux's closing frame until the peer closes.
  Otherwise a final control write can fail even after a verified result.

`tests/admission.rs` checks both transcripts and provider state, waits,
release, retry after an unread acknowledgement, grant lapse and stale
handles. Byte totals include both directions from handoff through shutdown;
elapsed time runs to the last result. They exclude admission. The extra
Yamux bytes buy progress for a sibling, not faster individual calls.

`tests/large.rs` shares the endpoint's test WIT and sealed Chirograph
keyframe. Require completion and verification before returning it. Fill a
Yamux window, observe a pending write, complete a settings read, then drain
or cancel. The second command includes the controlled small-buffer test
and an intentionally eager encoder. Revisit the latter on any upstream
change: the RC can combine a whole ready stream into one value.

This is the [stack plan's P5/P6 comparison](../../../design_docs/graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p5-compare-the-wires-at-the-same-operation).
The routes, grant expiry, operators, multiplexing and large-result contract
are test fixtures. The public WIT, Chirograph wire and production resident
are unchanged. Transport credit and measured producer progress are not
limits on decoder allocations or total retained memory.

## Large-graph comparison

From the repository root on Windows or Linux, use the [P7 prerequisites](../guest-runtime-p7/README.md#run),
Python 3 with `psutil` and a local output directory. For example:

```powershell
$env:CARGO_TARGET_DIR = 'C:\t\cargo-targets\graphshell'
$out = "$HOME\Code\testing\graphshell\large-graph"
npm install --prefix $out --no-save --no-package-lock --ignore-scripts playwright-core
python -B -u host/testing/service-carrier/qualify.py --output $out --browser 'C:\Program Files\Google\Chrome\Application\chrome.exe'
```

Use `--playwright-root` to reuse a directory containing `node_modules/playwright-core`.
The default is `--nodes 1000 10000 100000` with a 300-second deadline per
admitted case, native component run and page (`--deadline`). Build once in release mode.
The runner keeps the graph and precompiled component in a temporary
directory. Do not substitute a downloaded precompiled component.

- `examples/e3-keyframe.rs` rebuilds the E3 ring using MereHost and seals
  an agreed projection 1.4 keyframe with a public session name. The small
  control spans several chunks. At 10k and 100k the graph must exceed
  the inline ceiling. The producer reports construction, exact sizing,
  seal, strict open, mount, accessible tree and release separately. It
  checks one shared list of two actions across all the ring's targets. Fresh runs can have different identities. Compare
  **one file per size** across every binding by digest and exact bytes.
- `tests/large.rs` requires both admitted bindings. The relay case opens
  two independently admitted Yamux connections and a live `Relay` leg.
  It copies the framed response without decoding the projection. Change
  the public binding and require the valid envelope to fail. A stalled
  producer must allow a settings call on Yamux. The plain control is
  serial. See the endpoint's `streaming` tests for inline and total
  boundaries, hostile length announcements and the eager-source control.
- The [same test WIT](../../../crates/graphshell-endpoint/tests/streaming/wit/transfer.wit)
  also drives one receiver component, compiled natively and interpreted
  by Pulley64 and P7 Chromium/Pulley32. On each fresh store, query progress
  while the first append is suspended. Require a late refusal, three verified
  publications (first, warm, then without eager reservation), a rejected last-byte change, a revoked result and a
  cancelled append. Compare outcomes, bytes, digest, progress and guest memory. Check fuel
  on each backend and require identical metering between Pulley widths.
  HTTP on loopback only supplies the fixture. The page uses component
  streams and futures, not wRPC.
- The resident input has one charge under a shared 256 MiB fixture
  ceiling. The guest receiver checks each chunk against this immutable
  source; it cannot publish a prefix. An incoming RPC stream instead
  reserves a separate private destination. The corruption control alone
  makes an altered copy. The decode reservation uses current headroom,
  including other calls. `hostAllocations` reports requested heap bytes,
  not the reservation. Growth events count allocations at which Wasm
  capacity increased, not the number of 64 KiB pages. A 16 KiB read window and an
  8 MiB guest store limit do **not** bound the memory used to decode a
  snapshot. `beforeVerify` and `hostMemory` are browser host linear
  capacities before and after verification, not live heap. The three
  publications share a host but use fresh stores. For the largest graph
  another fresh page runs without eager reservations, so a warm allocator
  cannot hide the cost of incremental growth. `max_sampled_process_rss`
  is the largest individual process observed at 50 ms intervals, not a
  peak guarantee or a sum. Keep large runs serial.
