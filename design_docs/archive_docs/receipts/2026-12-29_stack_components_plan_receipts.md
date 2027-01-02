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

## 2026-12-30: large graph transfer

[Runner and prerequisites](../../../host/testing/service-carrier/README.md#large-graph-comparison).
Local evidence: `Code/testing/graphshell/2026-12-30-large-graph/`. Windows
x86-64, Chromium 159.0.8154.113 with JSPI, Wasmtime 51, unmodified
`wit-bindgen-wrpc` 0.13.0-rc.3 and `wrpc-core` 0.1.0-rc.3. The E3 producer
builds a ring of distinct nodes with the same number of `next` assertions
through MereHost. It checks items, relations, sources, bindings and offers
before and after sealing, plus public session, epoch and revision. Reuse
the one resulting file across paths per size, then discard it. Independent
runs have different graph identities.

### Where the browser host grew

One release run (`full2.txt`, `962943a2a` plus this work, before updating
the query code and extracting the connection helper). Same receiver
SHA-256 `aee9e1e3f5e4ce1d36c9cf12b01b6b0521b9ceb70ed9e89fa4bfdf9fa97a6d4f`
compiled natively, interpreted on native Pulley64 and interpreted by
Pulley32 in the page. All reached 1,114,112 guest linear bytes under an
8 MiB store limit. The receiver yielded after 16,384 bytes, answered a
progress call on that instance and resumed. Every append was at most
16 KiB. The host held the source separately and reserved the exact
payload length once per attempt. These byte counts exclude decoded data.

| Nodes | Sealed bytes | Browser host before first open | After first open | Full stage, refusal | First publication | Repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 1,172,121 | 9,043,968 | 15,663,104 | 24.9 ms | 48.6 ms | 26.9 ms |
| 10,000 | 11,756,201 | 30,277,632 | 140,705,792 | 39.1 ms | 1,317.2 ms | 234.8 ms |
| 100,000 | 118,141,749 | 243,007,488 | 1,411,121,152 | 157.8 ms | 128,758.8 ms | 2,327.4 ms |

The page fetched the source before these calls. Refusal staged all bytes
but did not open the envelope. Both publications ran on the same host,
each with a fresh store; the repeat did not grow host linear capacity.
Times include the call, not compilation, HTTP or graph construction.
Capacity is not live heap. The measurements bracket opening, checking
and hashing; they do not isolate every allocation or prove the cause of
the time difference. A prior single-publication run took about 148 s.
For 100k, the largest observed individual process RSS at 50 ms samples
was 1,498,697,728 bytes for the page run and 1,841,459,200 for the native
admission run. Neither is a hard bound or total process-tree memory.

### Integrity, flow control and allocation

- At 100k the sealed BLAKE3 in `full2` was
  `c2614844d5294d17ab16f9977bffa868b5f7bff17b3039d61179499bc5d70a07`.
  Build, seal and reopen took 7.97, 3.18 and 3.07 s. Verified plain,
  Yamux and two-hop relay calls took 2.88, 2.99 and 3.70 s respectively,
  including the sibling probe on multiplexed connections. First compiled
  guest and Pulley64 publications took 2.86 and 3.23 s. These samples
  compare behavior, not relative speed.
- Per size, require valid delivery, late refusal, last-byte corruption and
  grant lapse on each admitted path. Add a stream reset on both Yamux
  paths and a valid but wrong sealed session on the relay. The outbound
  direct window stalled at 262,144 framed bytes. With a relay, more than
  one window may be in flight. Complete a settings read before draining
  and another after reset. The relay uses two real local admissions, not
  an installed resident. Plain delivery remains serial.
- The three component hosts each published twice, refused after the last
  byte, detected the digest change, refused a revoked result and stopped
  a cancelled append with only the first chunk staged. Only verified
  successes returned a digest. `full1` identified a constant difference
  in guest fuel between compiled code and Pulley at 1k. Check fuel against
  the store limit on all engines and equality on both Pulley widths. Compare
  all other guest observations on all three.
- A ready stream announcing 2 MiB without a payload increased RC.3's
  input capacity from 8 to 1,048,576 bytes. The lower bounded decoder
  refused without growth. Reject over-limit and maximal u32 lengths at
  every prefix split, including the completion error string, before
  admitting the last octet. Drive both generated paths with fragmented
  frames and require the policy error, not EOF. A one-level path guard
  initially rejected a valid reply: the function result and tuple member
  are separate path levels. Boundary tests use actual sealed values
  around the 1 MiB encoded allowance and a staged total one byte below,
  at and above the required length.

### Regression and shutdown checks

- With the query-fragment changes integrated, `cargo test -p graphshell-endpoint
  --all-features --all-targets` passed 111 tests on Windows
  (`endpoint-integrated`). The eight streaming checks also passed on
  Ubuntu x86-64 under WSL (`linux-guard-post`). The separate regular P7
  runner passed the native reference and changed-entry control, Node and
  Chromium with 22 projection outcomes and 17 document cases
  (`p7-integrated`). The large-graph page runs a different component.
- An initial Ubuntu run passed the three sizes (`linux-sizes`). A second
  run (`linux-merged-sizes`) hit `BrokenPipe` on the server driver during
  teardown after verifying the 100k direct Yamux result. The new duplex
  control (`close-control`) reproduced the error deterministically without
  a graph. Flush the closing frame, then keep the underlying client's
  read half through peer EOF within the existing join deadline. Neither
  driver suppresses a connection-level error. The ten ordinary admission
  tests, including this regression, passed twelve consecutive times each
  on Windows release and Linux debug (`windows-close-stress` and
  `linux-close-stress`). The E3-only test is run separately with its
  required corpus and deadline.
- Final rerun with the shutdown fix and query changes: the release
  [comparison](../../../host/testing/service-carrier/qualify.py)
  (`integrated.txt`) passed at 1k, 10k and 100k. All 45 admitted
  cases and 54 component runs matched their expected outcomes. The
  118,141,749-byte keyframe's BLAKE3 was
  `2be6a7d22b2f0908052104f27208ec6b01487fa726478d3d0d0e15f7a9b41f69`.
  Guest and browser host capacities reproduced the table. The largest
  browser case took 131 ms for refusal, 98.32 s for the first success
  and 1.96 s for the repeat. Ubuntu independently passed the 45 admitted
  cases (`linux-fixed-sizes.txt`), with another temporary E3 corpus
  from the Windows producer. The WSL checks exercise Unix sockets;
  the browser and component controls ran on Windows.

## 2026-12-30: direct Chirograph reads

D26 and D27. Graphshell `af1fa233e` plus this change, Windows x86-64.
Chirograph, the P7 tool and the browser host resolved the
[classified reader](https://github.com/mark-ik/cbor-core/commit/b45abfee70dd91af7fb0181ef7748fbe2b66dfa0).
The host workspace's unrelated direct CBOR dependencies did not move.
Local evidence: `Code/testing/graphshell/2026-12-30-chirograph-cbor/`.

- `cargo test -p chirograph` passed 131 tests, up from 127. The four
  additions cover mixed errors, simple values, recovery at the next
  item and a rejected inner seal in a valid carrier. `cargo test -p
  graphshell-client -p graphshell-endpoint` passed 102. The separate
  `cargo test -p graphshell-endpoint --all-features --all-targets`
  passed 111.
- `classification.txt`: 917,760 typed record comparisons against the
  published 0.10.1 tree reader agreed on the structural error variant,
  type rejection or successful value. Of 248 CBOR simple encodings,
  245 stopped converting to JSON numbers; false, true and null stayed
  the same. The fork passed 784 release tests on Linux under WSL,
  15 direct reader tests and 182 doctests on Windows.
- `measure.py`, `measure.txt`: same 100k E3 input and equal snapshots.
  Peak additional live bytes requested from the native allocator,
  excluding the resident input, were 1,524,934,176 for the released
  tree plus conversion, 154,296,884 for `Envelope::payload`, 154,296,784
  for `wire::decode` on the payload and 154,297,312 on a carrier holding
  the sealed snapshot. A wrong-shaped array containing that payload
  followed by a noncanonical integer gave `Malformed` at a 36-byte
  peak. These figures are neither RSS nor an allocation limit.
- The [release comparison](../../../host/testing/service-carrier/qualify.py)
  (`integrated.txt`) passed 45 admitted native and relay cases and
  54 component calls. The 100k sealed BLAKE3 was
  `c7c7c6e3790da4900e380d12befbe2ee18d229eac23508e9b91bb69059d71869`.
  Same receiver and Chromium as above. Guest peak stayed at 1,114,112
  bytes. Browser host linear capacity and call timings:

| Nodes | Sealed bytes | Before first open | After first open | Full stage, refusal | First publication | Repeat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 1,172,121 | 9,043,968 | 9,043,968 | 37.5 ms | 69.5 ms | 32.7 ms |
| 10,000 | 11,756,201 | 30,277,632 | 36,896,768 | 42.6 ms | 279.8 ms | 193.8 ms |
| 100,000 | 118,141,749 | 243,007,488 | 373,096,448 | 207.7 ms | 7,184.8 ms | 2,221.9 ms |

At 100k the host grew by 130,088,960 bytes across the first open,
down from 1,168,113,664 in the earlier integrated run. The repeat did
not grow capacity. Another fresh 100k run (`repeat100k.txt`)
passed all paths with the same capacities and took 7.11 s and 2.51 s
for the two publications. The earlier tree reader took 98.32 s and
1.96 s. These are individual calls on a shared host, including transfer
and checks. There is no measured speedup for repeat publication.

## 2026-12-31: classified errors by default

D26. Graphshell `7a17d0ad4`, [cbor-core PR #18](https://github.com/mrothNET/cbor-core/pull/18)
at `086d12a6`. Local checks in `Code/testing/cbor-core/2026-12-31-review/`.

- The intermediate fork commit `1d81afc2` supported both Chirograph
  versions. With the final fork, a separate consumer needed a catch-all
  arm (E0004) and could no longer call the retired method (E0599).
  In an external build only, a third error variant reached both readers:
  both rejected the item as malformed and preserved its diagnostic.
  Adjacent valid inputs passed (`future.txt`).
- The two entry points agreed on 917,760 record inputs (`probe.txt`).
  The 100,000-point example retained a single 800,000-byte allocation.
  On Linux x86-64 under WSL, 769 unit and 16 integration tests passed
  with Serde in debug and release. The same ten Windows timestamp
  failures reproduced on unchanged upstream.
- With the published git dependency, `cargo test -p chirograph` passed
  131 tests. Client and endpoint passed 102 together; endpoint with
  `--all-features --all-targets` passed 111 separately. The contract,
  host and query Clippy checks passed.
- Compatibility check (`compatibility.py`, `compatibility.txt`): the
  previous E3 producer sealed fresh 1k, 10k and 100k graphs. The updated
  native, Pulley64 and Chromium hosts agreed on 54 component outcomes.
  At 100k the envelope, wire and nested carrier returned the same graph
  as the tree reader. Browser host capacity remained 373,096,448 bytes
  after opening; guest peak remained 1,114,112 bytes. This checks old
  producer to new readers, separate from the earlier carrier run.

## 2027-01-01: projection vocabulary and host costs

Local diagnostics on O-PC, Graphshell `6eb3121ca`, separate from
shipping code. Detailed sources and small logs under
`Code/testing/graphshell/2027-01-01-p7-vocabulary/` (`readout.md`,
`check.py`, `full-v1`, `matrix-v1`, `extension.txt`, `client`).
The preceding `2027-01-01-p7-profile` records the instrumented
single-pass reader. Decimal MB below. Rust allocation requests exclude
allocator overhead. Wasm linear capacity is not process RSS.

- Each of two fresh MereHost E3 rings contained 100,000 URL nodes and
  100,000 relations. Original sealed size 118,141,749 bytes. Sharing
  exact ordered action lists saved 42,499,567 bytes in the manifest;
  adding codec, required capability, role and bounds saved a further
  8,799,911. A single key table saved 3,831,353 more. Whole sealed
  trial: 63,010,918 bytes. Each run compared representations of its
  own generated input; hashes differ between generations and encodings.
  Native reopening and expansion matched every snapshot field. Bad
  indexes and unsorted slots were rejected. Actions with changed order,
  effect, form or label remained distinct. Native typed allocations
  fell from 154.30 to 76.70 MB, or 63.97 MB with sized vectors.
- The local full-frame trial used one whole profile and a key table.
  On synthetic updates to a separate 1,000-node ring, one replacement
  took 708 bytes inline vs 726 with a profile. For 1,000 replacements
  with one of two action labels varying by target, inline took 716,705,
  profiles 717,446 and separate action references 492,408 bytes.
  Reconstructed changes applied to the exact next manifest. The
  100,000-cell Chirograph sheet fell from 17.94 to 12.34 MB by sharing
  exact part kinds, action sets and edge descriptions. A scoped reading
  control checked excluded labels, actions, roles and sibling markers.
- Chromium 159.0.8154.113, 30 transfers at 1k and 66 at 100k, all
  expected outcomes. Private receiver, unchanged guest, 16 KiB chunks,
  1,114,112-byte guest peak. Checked published hashes, late refusal,
  corruption, revocation and cancellation. At 100k the original
  successful peak was 358.49 MB requested, 373.03 MB linear capacity.
  Four sized scene vectors saved 18.55 MB with original bytes.
  Checking returned ranges against an already private immutable source
  saved one input length. With compact tables and sized vectors, peak
  was 172.83 MB with separate source and stage, 109.82 MB with one
  backing store. The latter had 46.37 MB typed and 116.79 MB capacity.
  All eight combinations were checked.
- On the busy shared machine, first success after the stage-only refusal
  took 5.97–9.29 s original vs 2.69–2.98 s combined; repeats 3.06–3.19
  vs 2.14–2.15 s. Compact tables reduced first-decode growth from 1,075
  to 66 calls; tightening compact vectors raised that to 403. A temporary
  48 MiB reservation moved growth into one earlier call, with 113.79 MB
  peak, 120.06 MB capacity and 2.28 s first success. A calibration, not
  a host default. Inputs were resident; success included a reporting
  hash and drop, not network, retained mount or painting.
- Separate native client run, `client/client-100000-v2.txt`. The current
  accessibility tree took 3.63 s and retained 77.12 MB above the mount.
  A forward index took 93 ms and 0.80 MB. Collecting borrowed pairs
  took 12.4 ms and retained 1.60 MB more. Instances, labels, roles and
  actions matched on this graph with zero folds and empty local actions.
  This is a comparison of read models, not full accessibility parity.

These private shapes did not negotiate 1.4, change captures, qualify
over a relay, exercise producer optimizations or implement a product
budget. See [P6a](../../graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p6a-self-contained-projection-vocabulary)
for the outstanding checks.

## 2027-01-01: P6a implementation

O-PC, release Rust, Wasmtime 51.0.2, Chromium 159.0.8154.113.
[Qualification runner](../../../host/testing/service-carrier/qualify.py)
with the local browser and Playwright, 1k/10k/100k, 600 s deadline.
The final run in `Code/testing/graphshell/2027-01-01-p6a/last.log`
generated one ring at each size. The 1.3 column counts the original
representation of the same scene, without semantic links. At 1k it
also seals that representation and checks its length. The transmitted
bytes were the agreed 1.4 representation in envelope v1. Numbers are
observations on a shared machine, not latency guarantees.

| Nodes and edges each | 1.3 bytes | 1.4 bytes | Actions | Chromium first / warm ms | Linear capacity after first |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 1,172,121 | 574,482 | 2,000 | 47.8 / 20.0 | 7,274,496 |
| 10,000 | 11,756,201 | 5,776,562 | 20,000 | 263.0 / 189.3 | 14,745,600 |
| 100,000 | 118,141,749 | 58,411,040 | 200,000 | 2,069.1 / 2,017.7 | 131,989,504 |

100k sealed digest:
`d7e0b6df15d68c644eecc16da1195e5cede706e84f6fb6fb57ebdaa5044e9daf`.
The fixture's inspection action carries its owner link. The more
general application handoff is live-only, not a declaration that it
opens a web browser. Both remain callable subject to the owner's checks.

| Native phase at 100k | ms | Starting requested bytes | Peak | At return |
| --- | ---: | ---: | ---: | ---: |
| Build graph and snapshot | 11,531.0 | 219 | 756,053,673 | 88,542,746 |
| Count sealed bytes | 1,376.1 | 88,543,770 | 108,543,781 | 88,543,770 |
| Seal | 2,748.9 | 88,543,770 | 1,183,739,730 | 146,954,810 |
| Strict open | 1,252.1 | 58,683,625 | 142,946,643 | 137,646,503 |
| Mount after dropping input | 164.0 | 79,235,372 | 96,580,357 | 93,161,269 |
| Accessible tree | 146.6 | 93,161,293 | 104,447,335 | 102,350,204 |
| Drop tree and forget session | 126.1 | 102,350,204 | 102,350,204 | 280,998 |

These are Rust allocator requests. The final encoder still builds a full
cbor-core tree. The ring has neither folds nor local actions. Unit cases
exercise changing profiles, unique actions, different capabilities,
folds, diffs, tombstones and malformed references separately.

- The admitted plain, Yamux and two-leg Yamux relay paths verified 100k
  in 1.524, 1.530 and 1.343 s respectively. The runner checks all 15
  success and failure cases at each size, including cancellation on
  multiplexed paths and a wrong public session on the relay.
- Compiled guest and Pulley64 first successes took 2.054 and 1.795 s.
  Both host peaks were about 142.79 MB requested. Guest linear peak on
  every engine was 1,114,112 bytes under the same 8 MiB limit. The page
  used Pulley32, not wRPC. Both Pulley transcripts matched including fuel.
  Late refusal, corruption, revocation and cancellation published nothing.
- With one immutable source the page's first 100k success used one
  observed allocator growth event, 125,665,520 requested bytes at peak,
  then 117,669,728 on warm reuse with zero growth. A separate cold page
  declining eager storage returned the same result in 2,721.9 ms,
  395 growth events, peak 117,669,728 and capacity 131,858,432.
  Capacity difference: 131,072 bytes. The preceding run with exact
  tables but without preparing the allocator (`full.log`) grew 672
  times. Growth events count observed capacity changes, not pages.
  P7 verified privately. Native mount and tree were measured separately;
  these timings exclude drawing, a product browser mount and deployment.

## 2027-01-01: Resident agreement

O-PC, Graphshell `f33eeef4e` plus the D32 repair, before the RDF switch.
The broker offered 1.0 and the resident produced 1.3. The new strict host
correctly refused it. Seven Windows cases failed (`res-full-before.log`).
The following logs are under `Code/testing/graphshell/2027-01-01-p6a/`:

- `res-fix2.log`: 12 passed across `embedded_reservoir_two_process`,
  `embedded_reservoir_validation` and `resident_status`, including the
  seven regressions. Three subprocess entry points are not standalone tests.
- `res-libs4.log`: 5 door, 58 host and 30 resident tests passed in the
  targeted run. Real reservoir and resumable routes answered offers 1.0
  through 1.4 with the lower of the offer and 1.3. The identity carrier
  refused a pre-Open 1.3 request after agreeing to 1.0, then accepted
  the negotiated request. Separate controls reject a bad Open, a changed
  session, a mixed diff batch and a producer ignoring the agreement.
- `res-joint2.log`: 9 domain-store tests passed with `places`, including
  the opt-in two-owner review with `authoring_joint.wasm`. The first
  invocation stopped at the disposable directory name guard. The same
  binary ran with an unused `joint-test-settings` root.
