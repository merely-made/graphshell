# Receipts: component contracts across the stack

## 2026-12-29: admitted local services and streamed results

Graphshell `224d829c1` plus this change. Windows and x86-64 Ubuntu
under WSL. `wit-bindgen-wrpc` 0.13.0-rc.3, `wrpc-core` 0.1.0-rc.3,
Yamux 0.14.1, Armillary `e8cd13a7`. [Commands and fixture](../../../host/testing/service-carrier/README.md).
Cross-compiled the Linux binaries for `x86_64-unknown-linux-gnu` and
ran them inside Ubuntu. Local logs under
`Code/testing/graphshell/2026-12-29-p7-carriers/`.

- Endpoint, both hosts: 57 passed across the library, dispatch,
  transport, relay_over_wit, wit_carrier, wit_verbs and streaming
  (`windows-final2`, `linux-final`). Pipe and transferred IPC exercise a
  generated pending notice, real wakeup, disconnect and illegal
  pipelining, including cleanup with two sessions held.
- Windows `cargo test -p graphshell-endpoint --all-features --all-targets`:
  105 passed including the above and both conformance suites. App-host
  and settings-wit with `settings-wit/wrpc`: 28 passed, one separate
  timing test ignored (`endpoint-full`, `host-final`).
- Admission: six tests passed on each OS, then 40 consecutive parallel
  suite runs each (`admit8`, `admit-linux3`). Windows verified the process
  image; Linux verified the test-issued launch handle. Both checked the
  OS peer PID, deliberately wrong app and carrier, and a valid exchange.
  Both endpoints were in the test process. This does not test a deployed
  launcher, consent store or installed resident.

| Binding | Outcomes | Request bytes | Response bytes | Total |
| --- | --- | ---: | ---: | ---: |
| Plain | 22 projection + 16 settings | 3,371 | 3,520 | 6,891 |
| Yamux | same | 4,247 | 4,384 | 8,631 |

Both OS runs counted writes after channel opening through driver shutdown.
The 1,740 extra bytes (25.3%) include multiplexing control traffic. Do not
extrapolate that percentage to large responses. The elapsed samples include
fixture work and scheduling and do not rank the carriers.

- A blocked notice allowed a settings read and another projection call
  on the same Yamux connection. Explicit release interrupted that wait.
  Expiry interrupted two more together. Discarding a committed release's
  acknowledgement and retrying did not close a successor. Reconnecting
  refused stale handles on both carriers. Check provider state after
  joining both drivers and providers.
- Both delivered the same sealed 1,049,285-byte keyframe (a fixture with
  a large label). A late refusal, final byte flipped or lapsed permission
  prevented successful return. At a real pending Yamux write, 262,144
  framed bytes had been accepted and 262,144 or 278,528 payload bytes
  produced. A settings read completed before draining. In the reset test
  another read completed *after* cancellation. Before the fix (`admit6`),
  the latter failed: the server propagated `WriteZero` from a reset
  invocation to the entire connection.
- A 4 KiB duplex separately tested a stalled reader, cancellation,
  missing/trailing bytes and a smaller total budget. An always-ready
  producer's 16 KiB chunks arrived as a single 1,049,285-byte value.
  Yielding between chunks reduced observed production while stalled to
  32,768 bytes. These are producer counters; the source was resident,
  and verifying the staged envelope still requires memory. This is
  neither a peak-memory result nor the 100,000-node workload.
