# Wasm components: use what the component model gives us

**Status: in progress, 2026-12-21.** W1 to W5 landed. W6 to W10 describe
the remaining work for WASI 0.3 and application conformance. Async WIT
on the current WASI 0.2 host does not establish 0.3 support.

Mark, 2026-12-17: "we're not making full use of webassembly, wasi, wit, wasm
component model… you keep dipping your toes in with dependencies then making
up half of what they give us or not wiring it. Follow through. Close the
loop. That's the goal: using these well, for modularity, sandboxing, etc., to
their best effect."

## Decisions

- **D1. WIT types at the component boundary (Mark, 2026-12-17).** New.
  Asked whether to type everything in WIT except bytes that are hashed or
  signed, replacing the payload rulings: “Go forth”
  The projection session's requests, replies and errors are WIT types, and so
  are the scenes block adapters and viewers return. Projection keyframes and
  diffs stay sealed deterministic CBOR, because their digest is over the
  bytes and the component model's value encoding admits more than one form
  of a value. That CBOR is cited to RFC 8949 section 4.2, with COSE (RFC
  9052) where it is signed, in place of the CBOR::Core draft.
  It replaces the opaque CBOR payloads of `mere:capability-door` D13 and D15
  and the part of engine split D209 that covers block and viewer payloads.
  The rest of D13 and D15 stands: one resource per Open holds the session id,
  every method rechecks authority, a lapse is a typed failure, drop is Close,
  a 1 MiB cap is checked on both sides, and native channels carry the calls
  in wRPC's value encoding.

  Links: area The stack · draws on mere:capability-door D18, mere:capability-door D19 · replaces mere:capability-door D13, mere:capability-door D15 · summary Type the component boundary in WIT and keep only hashed or signed bytes as sealed deterministic CBOR under RFC 8949

- **D2. Base portable application code on the standards (Mark, 2026-12-21).**
  Refines D1. “ever since like WASI 3, I feel like we should have just been
  like basing the stack on it” and “an application version of, you know,
  the web platform tests”. “Yeah, we're rust all the way.” Use Rust for the
  stack, its component tooling and reference guests. Use the Component Model
  for composition, WIT for contracts and the released WASI 0.3 interfaces
  for system services. Test the host as delivered. This leaves the application
  definition inspectable and permits other producers of compatible components.

  Links: area The stack · amends wasm-components D1 · draws on guest-runtime D12, pane-workspace D6, command-surfaces D28 · plans wasm-components W6, wasm-components W10 · summary Use Rust and WASI 0.3 for portable components and test the application platform against upstream and stack contracts

## What travels

The [application](2026-12-19_pane_workspace_plan.md) names a role and the
contract it needs. An installed provider offers an implementation. A Wasm
provider names a versioned WIT world (what it imports and exports) and the
host services it requires. A host profile says what this build can supply.
It cannot confer access. A live grant says what this invocation may use.

Incipit still reads the application before a provider runs. A declarative
mod, a copied workflow and a linked Rust provider need not be compiled into
components. Changing a provider must not rewrite the workflow. A codicil can
bring a separate verified provider package; opening it cannot run a build
script, start a daemon or install native code. A local process such as
`rnsd` remains outside the guest sandbox. A Rust provider can offer a
specific operation, with its own authorization, deadline and cancellation.

Keep ordinary calls inside one trusted Rust implementation. At a component
boundary use generated bindings and the Canonical ABI. For fixed component
imports, check composition using existing tooling such as
[WAC](https://github.com/bytecodealliance/wac); inspect the resulting imports
and preserve the individual grant boundaries. Keep independently revocable
providers independently hosted. Across a process or peer boundary the
[hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
governs. Component linking cannot authenticate a peer or grant a session.

## Phases

### W1. One sandbox (landed)

Every component host runs its guests in `guest-sandbox` on one `Budget`, and
`guest-build` builds their fixtures. Done when the five hosts hold no engine,
limit, WASI, log or watchdog code of their own, and the sandbox's tests pass
on the compiler and on Pulley.

### W2. A host for projection guests (landed)

`app_host::projection` hosts a `projection-provider` or `projection-relay`
and serves a native session to a component that imports one. Done when the
consumer and relay transcripts run through it and match the native one.

### W3. The typed contract

- The `projection-session` interface has no `payload`. Its requests and
  replies are records and variants, and an envelope is a named byte list used
  only for keyframes and diffs.
- One set of conversions between chirograph's types and WIT's serves the
  native bindings, Wasmtime's and a guest's, as `settings-wit` does.
- `block-adapter` and `viewer` return a typed scene and sheet.
- The native and component transcripts still agree, and values at the edges
  of each type cross every binding unchanged.
- `envelope.rs` and `projection.cddl` cite RFC 8949, and a test checks the
  published vectors against its section 4.2 rules.
- Turnstone, Woodshed and the other consumers build against it.

### W4. Waiting and fetching

- A guest can wait for a notice without a poll on either side, and an
  embedded wait ends when its session lapses.
- `net.fetch` does not block the host thread, and its time does not count as
  the guest's own running time.

### W5. More than one guest in a relay (landed)

- A relay component re-offers more than one mounted guest, and a lapse or a
  trap in one leaves the others served.

### W6. Know what a component actually requires

Use one Rust description for project builds, prebuilt packages, the
`mod-targets` table, preflight and the linker. Share the inspection code
between native and web without pulling Wasmtime into the browser. Extend
the [mod project](2026-11-25_mod_projects_plan.md) build and check path,
including `guest-build`, templates, the toolchain target and artifact paths.

- Declared: role, operation schema version, world and package version, host
  profile and required features. Keep those versions separate from the
  application revision, component digest and live provider generation.
- Observed: validate the component, decode its imports, exports and types,
  including resources, ownership and async calls. Check against the selected
  world **plus** its permitted system imports. Use
  [`wit_component::targets`](https://docs.rs/wit-component/latest/wit_component/fn.targets.html)
  to check the artifact and `wit_component::semver_check` to compare
  published worlds. Then check the concrete bindings (native:
  [`Linker::instantiate_pre`](https://docs.wasmtime.dev/api/wasmtime/component/struct.Linker.html#method.instantiate_pre)
  and generated export indices). Run these checks before initialization. A target
  triple, an unversioned name or a manifest assertion cannot substitute.
- Resolved: for each import, report the implementation and grant needed,
  or a reason: wrong shape/version, unavailable feature, policy refusal or
  missing provider. Type-only imports require compatibility but no grant.
  Recheck the digest and live grant before using the prepared instance.
  Do not reuse machine code across incompatible engines or targets.

Incipit's `Contract { version, input, output }` is an application interface,
not a WIT world. Bind the provider's role to the checked artifact. Keep the
binding and host generation with the offer; a replacement invalidates that
offer. A workflow can depend on a role without knowing its implementation.

**Done when** every published world has a consumer and a rejecting control.
Changing sync to async under the same name, mixing incompatible WASI imports,
changing a resource's owner or dropping a required export fails before any
guest runs. A compatible unused interface change leaves a working role alone.
Build the actual Turnstone starter, compare its declared worlds to the
canonical WIT and exercise install, linked reload, failed replacement and
last-good recovery. A missing target names the unmet toolchain dependency.

### W7. Host the released WASI interfaces

Track the [WASI 0.3 release](https://wasi.dev/releases/wasi-p3) by interface
and required Component Model features. Give each supported version a real
binding. The 0.2 poll/stream handles in `wasi:io` are not 0.3 streams and
futures. Test async lift/lower, error propagation, backpressure, concurrent
calls, early close, cancellation and cleanup across the Canonical ABI. Test
maps and annotated imports where required by the selected revision.

| Interface | What the host must exercise |
| --- | --- |
| CLI | Explicit arguments and environment, bounded standard streams, terminals and exit scoped to the invocation. |
| Clocks | System and monotonic time, deadlines and cancellation. Pure guests see the replay tick and cannot block waiting for it. |
| Random | Fresh secure random only where offered. Deterministic hosts omit it; repeatable draws and seeds use the insecure interfaces. |
| Filesystem | Only explicitly opened roots, effective rights, traversal and link confinement, stream closure and quotas. A project binding is not access to the checkout. |
| Sockets | DNS, TCP and UDP under explicit policy. A fetch grant must not confer socket access. |
| HTTP | Client, service and middleware, streaming bodies and trailers, cancellation, size and origin decisions. Sending an HTTP request is distinct from navigating a browser. |

Use the shared `guest-sandbox` and preserve its pure and interactive
policies. For each profile distinguish missing imports from operations on
an available interface denied by a grant. Connect standard HTTP and any
retained document fetch adapter to the same origin, redirect, credential
and offline checks. Keep other transports behind their actual providers.
Bound computation, memory, tables, instances, copies, logs and
outstanding work. Charge each wait to its own allowance. A host operation
must itself time out or cancel; stopping guest instructions cannot stop
an external service. Do not silently escalate a pure guest to interactive.

**Done when** offers, actual linkage and operation results agree in each
profile. Test an allowed operation, a declined import and a withdrawn
permission during an outstanding call. Verify the host still serves another
guest. Replaying a pure turn reproduces its output; an import of
`wasi:random/random` there must fail before execution. An interactive guest
with that import must reach a secure source.

### W8. Carry the component contract through the stack

Exercise all the worlds from
[`graphshell-endpoint`](../../../crates/graphshell-endpoint/wit/world.wit)
through their actual callers. Keep application policy out of the standard
system interfaces.

| Worlds | Observable contract |
| --- | --- |
| `app-core`, `app-settings`, `settings-provider` | Commands, settings, readings and results survive a provider change only under the recorded generation and scope. Refuse a stale ticket, double completion and export of a private reading. |
| `document-core`, `parser-guest`, `viewer-guest`, `block-guest` | The host owns the document, origin, provenance, trust and mutations. Compare parse results, capped scenes, sheets, edits and actions. Refuse stale changes and ungranted redirect hops. |
| `authority-guest`, `causal-authority-guest` | The owning source checks each proposed write, revision and causal context. A rendered view cannot increase authority. |
| `projection-provider`, `projection-relay` | Match discovery, routed open, notices, resume, typed errors and close on WIT and native carriers. Preserve digest and signature bytes. |

Take the mount through stdio and local `CarrierRequestBody::Open` with
explicit version handling. Preserve the unrouted endpoint; an unknown route
must not fall back to it. Check access at every mount. Keep a busy guest
from blocking other mounts, including when a consumer stops reading.
Keep the signed or hashed values under D1. Audit other byte parameters by
meaning: raw source bytes and a domain's declared graph format are data,
not a reason to encode a known method signature as a blob.

**Done when** the same approved transcript crosses generated Rust guest and
host bindings and, where applicable, the native wRPC value bridge. Include
async functions and methods in `script-witgen` conformance. Exercise borrowed
and owned resources, drop during a pending call, trap, lapse, suspension
and disconnection. Check an unsupported type at generation time rather
than silently lowering it to bytes. Continue to test signed envelopes
against independent deterministic CBOR vectors.

### W9. Run in the applications that ship

Exercise Wasmtime on the compiler and on Pulley. On the web, keep the
[browser engine and worker](2026-11-21_guest_runtime_plan.md) route.
Derive bindings from the verified component, bind the generated files to
that input and tool version, and test them in a real browser. Async
instantiation does not establish async calls. Preserve the second P7 route
as a separate comparison. A Node result is not browser evidence.

The [command and workflow plan](2026-12-14_command_surfaces_plan.md)
owns operation schemas, taint checks, terminal outcomes and active runs.
Incipit resolves admitted providers into its inventory. Turnstone supplies
the browser operations and the reference definition. Mere retains source
authority, project drafts and persisted state. Genet renders documents,
Scenograph scenes and Cambium the containing surfaces. Keep the device,
window, credentials and unrestricted OS handles host-side.

**Done when** a general host and branded Turnstone run the same definition.
Compare startup, command completion, edits and resulting data, including
a suspended or revoked provider. Run installed, copied and linked definitions;
an update cannot confer a grant, move a pin or redirect an active request.
Test a missing optional provider and an unavailable mandatory role before
startup. Retain the last working revision. A claimed web role must survive
worker restart and reject late replies from the old generation.

### W10. Application platform tests

Follow Genet's `ports/genet-wpt/src/manifest.rs`: use the authoritative
inventory, not a directory walk over tests that happened to run. Keep
test inputs portable and independent of the implementation. A Rust driver
in the host workspace runs these separate comparisons:

| Reference | What a result establishes |
| --- | --- |
| [Core tests](https://github.com/WebAssembly/spec/tree/main/test/core) and [Component Model WAST](https://github.com/WebAssembly/component-model/tree/main/test) | Engine and toolchain behavior on the selected features. Preserve upstream case identities. |
| [WASI testsuite](https://github.com/WebAssembly/wasi-testsuite) | Run the upstream Rust P3 programs with their declared resources via an adapter to the embedded host. Run stock Wasmtime as a reference, not as the Graphshell result. Track 0.2 compatibility separately. |
| Graphshell worlds | Run identical input, grants and expected public effects against real hosts. Test policy refusals separately from upstream tests that require the resource. |
| Application behavior | Exercise Turnstone and the general runner, compare externally visible outcomes and authoritative state. Leave web page semantics to Genet's WPT run. |

Each test identifies its source revision, case, world, required features,
profile, input, grants, expected observations and cleanup. Record observed
result separately from expectation, with host build, backend, component
digest and target. Keep absent, unsupported, skipped, failed, timed out,
crashed and passed cases distinguishable. A known failure is still a failure.
A policy denial can pass its denial test, never the missing positive test.
For example, revoke a mounted source during `wait-notice`. The expected
outcome is a typed lapse, a released wait, no further write on that session
and an unaffected second mount. Deliberately route the reply to the wrong
mount and verify that the test fails even if the rendered scenes match.

**Done when** every advertised combination has passing positive, negative
and cleanup checks. List all unclaimed and unrun rows. A missing case,
changed upstream inventory, unexpected pass or failure, corrupt reference
or false support claim must be detected. Compare independent expectations,
not just two ports that share the same bug. Keep captures local.

## Findings

- 2026-12-21: [Rust's target](https://doc.rust-lang.org/rustc/platform-support/wasm32-wasip3.html)
  is available in the stable 1.100 distribution. The repository toolchain
  requests `wasm32-wasip2` and `wasm32-unknown-unknown`. In
  `host/crates/script/`, `document-host/src/builder.rs` and
  `guest-build/src/lib.rs` select P2. `guest-sandbox/src/floor.rs` links P2
  even though Wasmtime 51 includes P3. Its
  [P3 implementation](https://docs.wasmtime.dev/api/wasmtime_wasi/p3/index.html)
  is marked incomplete. Async `fetch`, `handle-event` and `wait-notice`
  in our WIT are distinct from WASI imports.
- 2026-12-21: `document-host/src/check.rs` strips versions; its export
  check is by name. `turnstone/src/mod_projects/files.rs` embeds
  `turnstone/tests/fixtures/mod-projects/starter/wit/world.wit`. Its
  `projection-session` lacks `mounts`, the two mount arguments and async
  `wait-notice` under the same `mere:script@0.1.0`. The document starter
  need not import that interface, so a starter build alone misses drift.
- 2026-12-21: `guest-sandbox/src/floor.rs` seeds the **secure** source too.
  `tests/sandbox.rs` asserts repeatability using that import. Both
  [WASI 0.2](https://github.com/WebAssembly/wasi-random/blob/v0.2.0/wit/random.wit)
  and [0.3](https://github.com/WebAssembly/WASI/blob/main/proposals/random/wit/random.wit)
  require deterministic hosts to omit it. D23's replay requirement applies
  to nonsecure randomness. Correct the offer, linkage and test together.
- 2026-12-21: `app-host/src/lib.rs` still takes strings in `ActionSink`.
  Command surfaces D24 is planned. `mod-host/src/parser.rs` decodes the
  versioned document and resets address, provenance and trust. In the
  resolved Inker dependency, `document.rs` has recursive `Block::Quote`
  and list items. A typed WIT document would need indirect references.
- 2026-12-21: `host/crates/script/mod-targets/src/lib.rs` still classifies
  browser document, parser and viewer components as planned. It describes
  mod kinds, not the imports of an individual artifact.
  `crates/script-wire/tests/wit/conformance.wit` is synchronous.
  The earlier browser probe in `host/testing/guest-runtime-p1/web/` uses
  the earlier projection contract. In the product,
  `turnstone/ports/graphshell/web/applets/wasi.mjs` supplies zero clocks
  and rejects blocking polls and timers. The block adapter path does not
  qualify other worlds. The [upstream Rust tests](https://github.com/WebAssembly/wasi-testsuite/blob/main/tests/rust/wasm32-wasip3/BUCK)
  include commands and HTTP services; the Wasmtime adapter invokes a
  separate executable, not our embedded linker.

- 2026-12-17: the Component Model's `Binary.md` defines an encoding for
  values, gated as unreleased. wRPC uses it and `script-wire` implements it.
  Its LEB128 lengths may be padded, so equal values can have unequal bytes.
- 2026-12-17: WIT types cannot be recursive. `sceno::Scene` is flat tables
  that name each other by id, so it needs no recursion.
- 2026-12-17: RFC 8949 (STD 94) and RFC 9052 (STD 96) are Internet
  Standards. CBOR::Core is an individual draft whose revision 25 expired on
  2026-07-29.
- 2026-12-17: WIT's `take-notice` could not report a lapse, so a host that
  waited on a guest's session had to call the blocking `wait-notice`. Since W3
  it returns a `failure`, and `WitServer::poll_notice` is gone.
- 2026-12-17: wit-bindgen leaves out types a world never names, so a guest
  that invokes a `cross_*!` macro sets `generate_unused_types`.
- 2026-12-17: a component built against an interface of types alone imports it
  by name. `document-host`'s check reads the import's own type and asks for no
  grant when it holds nothing to call.
- 2026-12-17: Wasmtime caps what a guest hands over in one call with
  `set_hostcall_fuel`, 128 MiB unless set. `Budget::transfer_bytes` sets it to
  32 MiB, above the largest value any host takes, so that a host still refuses
  an oversized value by name.
- 2026-12-17: the pinned envelope vectors conform to RFC 8949 section 4.2.1,
  checked by a reader written from the RFC and not by the encoder
  (`chirograph/tests/deterministic.rs`). No byte changed. The one choice
  section 4.2.2 leaves open is now written in the schema: a float stays a
  float when its value is whole.
- 2026-12-17: on Pulley an unoptimized host runs a guest slowly enough for
  ten seconds to pass before 5e7 units of fuel. `Budget::pure` therefore
  keeps its fuel at 5e9, so that a release build exhausts the fuel first.
  That order on a release Pulley build is estimated from the guest runtime
  plan's readings and has not been measured.

- 2026-12-17: wit-bindgen 0.58's `inter-task-wakeup`, which lets one guest call
  wake another's wait, trapped: it cancelled a stream read that was still in a
  waitable set. 0.64 takes it out first, so every guest here is on 0.64.
- 2026-12-17: a synchronous export may not block, and dropping an async import
  that is still running blocks. A relay therefore lets go of its inner wait in
  `end_wait`, from the wait's own task, and never from the session's drop.
- 2026-12-17: Wasmtime refuses to drop a session a call still borrows, so
  `ProjectionGuest` closes by suspending, letting the wait end, and dropping.
- 2026-12-17: `guest-build` only warned when a guest failed to build, and the
  tests then ran the last component that had. It now removes that component, so
  they fail.

- 2026-12-17: `WitServer` asked its endpoint for every session's notices on each
  look, so a relay waiting on one guest called into all of them.
  `poll_notice_for` names the session, and a relay asks only the guest behind it.

## Open

These are design choices, not approvals. W6 to W10 give the checks
independent of which releases claim them.

- Expose standard `wasi:cli/command`, `wasi:http/service` and
  `wasi:http/middleware` as providers in their own right, or require a
  stack world to expose a role? A service handler need not open a listener.
- Does a portable role promise a single component across hosts, or
  independently qualified artifacts? Determine the P2 compatibility
  commitment alongside [command surfaces](2026-12-14_command_surfaces_plan.md) D23.
- W3 to W5 changed `mere:script@0.1.0` in place. Decide between rebuilding
  incompatible guests and maintaining explicit historical adapters.
- Command surfaces D24 and mod projects D36 govern command and parser
  payloads until amended. WIT can type the operations and a flat table
  of document nodes. Dynamic commands still need schema validation.

## Progress

- 2026-12-17: W1 landed in `d1cdc403`.
- 2026-12-17: W2 landed. D1 ruled; W3 started.
- 2026-12-17: W3 landed in this repository. `graphshell_endpoint::values` holds
  the generated types and their conversions to sceno's, vector-sheet's and
  chirograph's; `script-witgen` generates the conversion to wit-bindgen's and
  Wasmtime's types, which also replaced `settings-wit`'s hand-written bridge;
  `import_session!` and `export_session!` are the projection session inside a
  component. The tests of the six guest hosts pass on the compiler. Not yet run
  since: Pulley for `app-host`, `mod-host` and `document-host`.
- 2026-12-17: Woodshed (`c5bdce22`) and Turnstone (`f794e70f`) are on W3.
  Woodshed's signed component, transpiled with jco 1.37.0 and run in Turnstone's
  own worker in a browser, gave the same claim, rows, choices, attributes, scenes
  and sheets as `GuestAdapter` did natively. Two faults showed up there and were
  fixed in Turnstone: its WASI shim lacked `exit-with-code` and the two clocks'
  `now`, which a std guest built with Rust 1.100 imports, and JSON needs
  `JSON.rawJSON` for the 64-bit `generation` of a scene.
- 2026-12-17: W4, fetching. `net.fetch` and `handle-event` are WIT async
  functions, WASI 0.3's form, which Wasmtime runs by default since 46. The host
  implements `fetch` without holding the store, so a script can have several open.
  `guest_sandbox::Waits` leaves the time a guest stands still for a fetch out of
  its deadline, up to `Quota::fetch_wait`; a script that computes while a fetch is
  open still meets the deadline. Tested on the compiler.
- 2026-12-17: W4, notices. `wait-notice` is a WIT async function.
  `ProjectionNoticeSource::poll_wait` and `Carrier::poll_wait` replace the
  blocking wait, so a provider or a relay is woken by what it waits on, and a
  session's other calls go on meanwhile. A lapse ends the wait, and `suspend` ends
  it too, refused. An endpoint that cannot wake its waiter is asked again on a
  timer. Tested natively over OS pipes and with a component relay
  (`app-host/tests/waits.rs`): a quiet wait wakes nobody until a notice is raised.
- 2026-12-17: W5. `projection-session` gains `mounts`, and `discover` and `open`
  take the route of one, so a component reaches any number of guests through the
  one interface and offers them again by the same routes. `Relay::mount` adds a
  guest, and `Connect` is told which to reach. A gate refuses a mount unless it
  implements `open_mount`, so admission to an endpoint is not admission to what it
  mounts. `SharedRelay` may cross threads, so a native relay over component guests
  can serve a component. `app-host/tests/mounts.rs` runs a relay component over
  three component guests: one traps and one lapses, with waits open on two of them,
  and the third is served throughout.
- 2026-12-17: app-, mod- and document-host pass their suites on Pulley and on the
  compiler, in release, at `c7a3b240`.
- 2026-12-18: `document-host` is ready for a networked embedder. `PageScript`
  splits a turn into `run_turn` and `replay`. A fetch address is parsed once, by
  the WHATWG parser, and the backend is given that parser's serialization: the
  hand-written reading let `http:/other.test://named.test/` pass as `named.test`
  while a browser client would have gone to `other.test`.
- 2026-12-18: Turnstone gives its mods the network (`1f73bfa4`). Each turn runs on a
  thread of its own, and the window's thread only replays a page turn. Its
  `NetFetcher` is netfetcher with credentials omitted, `BrowserClientLimits`'
  resource limits, and `host_in_origins` on every redirect hop;
  `TURNSTONE_OFFLINE` refuses and counts. Driven in the real app off-screen on
  Linux (`scenarios/mod_projects_network.scn`): a fetched heading reached an open
  page, a redirect to an unnamed site was refused, and the settings pane opened
  while a slow site was still answering.
