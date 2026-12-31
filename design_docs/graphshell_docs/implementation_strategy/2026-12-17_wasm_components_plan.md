# Wasm components: use what the component model gives us

**Status: in progress, 2026-12-23.** W1 to W5 landed. W6, W7, W9 and W10
now include a [native host and retained pane](../../../host/crates/script/wasi-host/README.md)
for WASI commands, with network grants and HTTP services, and a
[driver for the upstream suites](../../../host/crates/script/wasm-tests/README.md).
Turnstone registration, project and mod integration, HTTP middleware,
browser execution and the application rows of W10 remain open.
How a component is named, and how a change is traced to it, is in the
[script identity plan](2026-12-22_script_identity_plan.md).
The [stack component plan](2026-12-29_stack_components_plan.md) now
governs ownership, native use, service admission and retirement across
repositories. W6 to W10 here remain the host and application checks.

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

Mark on D3 to D6, 2026-12-21: “yeah, i agree with the recommendations on
all four.” The accepted options, in question order:

- **D3. Ordinary WASI software is a provider (Mark, 2026-12-21).** Refines
  D2. “Support both (Recommended). Run standard commands and HTTP handlers
  as grant-bound providers, alongside Graphshell-specific components.”
  A standard world is enough. The host supplies the pane and workflow
  bindings. Installing a mod is a separate choice.

  Links: area The stack · amends wasm-components D2 · draws on pane-workspace D3, pane-workspace D7 · plans wasm-components W7, wasm-components W9 · summary Accept standard WASI commands and HTTP handlers alongside application-specific component worlds

- **D4. One component for each portable role (Mark, 2026-12-21).**
  Refines D2. “One component per portable role (Recommended). Qualify the
  same component on native and web. Allow explicitly target-specific roles.
  Keep 0.2 compatibility while 0.3 qualifies.” Compare the original component
  digest across hosts; generated browser bindings or local compiled caches
  are derived artifacts. A different provider build cannot stand in for a
  failing portable one.

  Links: area The stack · amends wasm-components D2 · draws on command-surfaces D23, mod-projects D46, guest-runtime D12 · plans wasm-components W6, wasm-components W9, wasm-components W10 · summary Qualify the same portable component on native and web while retaining WASI 0.2 compatibility

- **D5. Correct the version and rebuild incompatible worlds (Mark, 2026-12-21).**
  Refines D1. “Version the corrected contract and rebuild (Recommended).
  Keep working old worlds where compatible. Reject incompatible artifacts
  before activation with an exact diagnosis and rebuild path.” Compare the
  actual types used. Do not guess which `mere:script@0.1.0` contract a
  producer meant or maintain two historical implementations under one name.

  Links: area The stack · amends wasm-components D1 · draws on mod-projects D10 · plans wasm-components W6 · summary Version corrected WIT and diagnose incompatible components before activation without breaking unaffected worlds

- **D6. Typed commands and document trees (Mark, 2026-12-21).** Refines D1,
  command-surfaces D24 and mod-projects D36. “Use typed WIT for both
  (Recommended). Generate operation bindings for known schemas, use checked
  values for dynamic commands, and represent document trees as validated
  node tables. Preserve signed or hashed bytes.” Changes the component
  payload representation only. Keep the target, schema, effects, disclosure,
  size limits and host ownership checks.

  Links: area The stack · amends wasm-components D1, command-surfaces D24, mod-projects D36 · plans wasm-components W8, command-surfaces C1, mod-projects MP7 · summary Use generated and checked WIT command values and validated document node tables at component boundaries

- **D7. Inspect a file or launch a saved binding (Mark, 2026-12-21).**
  Refines D3. “Inspect unfamiliar files; allow one-click launch for an
  explicitly saved binding (Recommended). Recheck the exact component
  and grants. Restore never repeats a run.”

  Links: area The stack · amends wasm-components D3 · draws on pane-workspace D7, pane-workspace D10 · plans wasm-components W9, wasm-components W10 · summary Inspect unfamiliar components and recheck saved bindings before explicit launch without replay on restore

- **D8. A run can outlive its views (Mark, 2026-12-21).** Refines D3.
  “Own runs separately from views (Recommended). On last close, offer
  Stop or Keep running locally, with a configurable choice. Resident
  work requires its own admission.”

  Links: area The stack · amends wasm-components D3 · draws on pane-workspace D2, command-surfaces D27 · plans wasm-components W9, wasm-components W10 · summary Offer stop or local continuation at last close without turning a local run into resident work

- **D9. Adapt Preview 1 commands locally (Mark, 2026-12-21).** Refines
  D3 and D4. “Adapt recognized Preview 1 commands locally (Recommended).
  Preserve the original, disclose the adapter and check the result under
  the same rules.”

  Links: area The stack · amends wasm-components D3, wasm-components D4 · draws on wasm-components D7 · plans wasm-components W6, wasm-components W9, wasm-components W10 · summary Preserve the original Preview 1 command and check the disclosed local adaptation as a component

## What travels

The [application](2026-12-19_pane_workspace_plan.md) names a role and the
contract it needs. An installed provider offers an implementation. A Wasm
provider names a versioned WIT world (what it imports and exports) and the
host services it requires. A host profile says what this build can supply.
It cannot confer access. A live grant says what this invocation may use.

Incipit still reads the application before a provider runs. A declarative
mod and a copied workflow remain data. Self-contained portable first-party
features build and execute as `.wasm` components by default (backed by
host-verified `.cwasm` AOT caches on desktop and `jco` on web) on minimal
floor worlds so every product's portable features cross-mount across the
family; direct native WIT `Handler` linking is reserved for services attached
to live in-process truth and for JIT-less native builds where Pulley misses a
budget ([stack-components D28 and D29](2026-12-29_stack_components_plan.md#decisions),
[portable application components](../technical_architecture/2026-12-31_portable_application_components.md)).
Changing a provider must not rewrite the workflow. A codicil can
bring a separate verified provider package; opening it cannot run a build
script, start a daemon or install native code. A local process such as
`rnsd` remains outside the guest sandbox. A native Rust provider beside its
own truth can offer a specific operation, with its own authorization, deadline
and cancellation.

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

**Preview 1 (D9).** Distinguish a core module from a component. Recognize
the Preview 1 command ABI by its imports and command entry signature;
an arbitrary core module or reactor is not a command. Preserve the input
bytes. Use the [Wasmtime command adapter](https://docs.rs/wasi-preview1-component-adapter-provider/latest/wasi_preview1_component_adapter_provider/)
with `wit_component::ComponentEncoder` locally to produce a WASI 0.2
component without running it. Show the original, adapter identity and
version, and resulting component. Bind their digests together. Check the
result through W6 and W7 just like a supplied component. Never carry
a signature on the original over to the derived bytes. If adaptation or
the required profile is unavailable, show why and leave the source intact.

Incipit's `Contract { version, input, output }` is an application interface,
not a WIT world. Bind the provider's role to the checked artifact. Keep the
binding and host generation with the offer; a replacement invalidates that
offer. A workflow can depend on a role without knowing its implementation.

Publish incompatible changes under a new WIT package version (D5). Generate
or check templates and bindings from that release. For a mismatch, name
the interface, required and found shapes and the matching SDK or rebuild
action. Rebuild affected fixtures and providers. A prebuilt artifact
without available source stays inspectable. Keep a compatible installed
version running when a replacement fails.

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
| `authority-guest`, `causal-authority-guest`, `domain-change-check`, `checking-authority-guest` | The owning source checks each proposed write, revision, causal context and changed resources under the selected world. A rendered view cannot increase authority. |
| `projection-provider`, `projection-relay` | Match discovery, routed open, notices, resume, typed errors and close on WIT and native carriers. Preserve digest and signature bytes. |

Under D6, generate bindings for known command schemas. Carry the operation
and schema identity with checked WIT values for open-ended commands. Reject
wrong types, bounds, unknown cases and stale targets before invoking the
owner. A bridge to Hest's internal invocation is not a byte-oriented guest
API. Keep the controls in [C1](2026-12-14_command_surfaces_plan.md#c1-definitions-providers-and-live-offers).

Represent recursive parser output as ordered roots and typed node tables
with child indices. Validate indices, node kinds, parentage, reachability,
cycles, depth and total size before building the Inker tree. Test nested
quotes, lists and inline content plus malformed and over-budget variants.
Keep raw input bytes, diagnostics and host-assigned trust as in
[MP7](2026-11-25_mod_projects_plan.md#mp7-parser-and-viewer-mods-gb6-p4).

Take the mount through stdio and local `CarrierRequestBody::Open` with
explicit version handling. Preserve the unrouted endpoint; an unknown route
must not fall back to it. Check access at every mount. Keep a busy guest
from blocking other mounts, including when a consumer stops reading.
Keep the signed or hashed values under D1. Audit other byte parameters by
meaning: raw source bytes and a domain's declared graph format are data,
not a reason to encode a known method signature as a blob.

**Done when** the same approved transcript crosses generated Rust guest and
host bindings and, where applicable, the native service binding. Compare
both upstream wRPC lines against the [frozen test oracle](2026-12-29_stack_components_plan.md#how-the-two-crates-were-retired).
The local generator and wire crates have been removed.
Cover async functions, methods, streams and completion futures under
[stack-components D6 to D8](2026-12-29_stack_components_plan.md#decisions).
Keep Chirograph CBOR for projection streams. Exercise borrowed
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
[The restored P7 page](../../../host/testing/guest-runtime-p7/README.md)
runs real async calls on Wasmtime/Pulley with JSPI. It does not qualify
the generated browser-engine binding, worker limits or a shipping application.

The [command and workflow plan](2026-12-14_command_surfaces_plan.md)
owns operation schemas, taint checks, terminal outcomes and active runs.
Incipit resolves admitted providers into its inventory. Turnstone supplies
the browser operations and the reference definition. Mere retains source
authority, project drafts and persisted state. Genet renders documents,
Scenograph scenes and Cambium the containing surfaces. Keep the device,
window, credentials and unrestricted OS handles host-side.

#### Open an ordinary component in a pane

D3 gives the host enough information to make a view without a Graphshell
project, an application definition supplied by the author or a mod manifest.
Read one immutable snapshot. Validate its actual import and export types.
Do not run a start function, `describe`, a help command or a sample HTTP
request to discover what it is. Offer only matching roles, with an
explanation for each unmet requirement. A library without an entry point
can be inspected and bound to a compatible caller. A `.wasm` suffix by
itself says nothing about how to launch it.

**Open (D7).** An unfamiliar file opens for inspection. Show the entry,
inputs and requested access before **Run** or **Start**. An explicit
launch of a saved binding can take one click. Recheck the exact bytes,
entry, input bindings, compatible host and current grants at dispatch.
A changed component or adapter goes back to inspection. Missing authority
keeps the run stopped and names the unmet requirement. A matching path,
previous use, copied recipe or restored pane is not launch consent.

| Matched world | What the host supplies |
| --- | --- |
| `wasi:cli/command` | Arguments as a list, selected environment entries, inputs and preopened directories with explicit rights. Run with stdin, separate stdout and stderr, status and Stop. A command need not ship a UI. |
| `wasi:http/service` | A private request route to the exported handler. Show a response according to its media type: Genet for a page, a data view for JSON, a byte stream for a download. Provide request and response inspection even if there is no home page. |
| `wasi:http/middleware` | Bind an admitted downstream handler to its imported handler. Show the chain and the request result. Explain a missing next handler instead of treating it as a standalone site. |
| Graphshell world | Use the matching host: a viewer needs a compatible source, a parser needs input, a projection needs a session. Preserve the world-specific view or operation. |

Use a distinct, isolated origin for a service preview, including its
subresources. Keep the outer host's cookies, storage and privileged APIs
out of it. Route relative requests back to that service. Check outbound
access independently. Rendering a response neither binds a listening
socket nor publishes a site. Browser navigation and intentional request
submission are distinct from repainting the last response. A host unable
to enforce the isolation must report the affected capability unavailable.

For a command, standard streams carry bytes. Text, a terminal, a saved
output and a workflow input are different consumers. Advertise a terminal
only for a real terminal binding. Preserve binary bytes; rendering text
does not authorize interpreting output as active content. Bound buffering,
propagate backpressure to actual data sinks and expose truncation or gaps
in a display. Keep stderr separate from the result. Exit, trap, refusal,
cancellation and lost contact must not all look like end-of-file.

**One run, several views.** Keep these identities separate:

- Source: exact artifact digest, matched world and version. A saved recipe
  names the source and input bindings, never live handles or grants.
- Execution: the owning host's run ID and generation, selected entry,
  admitted resources, streams and completion. For a service, correlate
  each request separately. This does not require one Wasm instance per pane.
- View: pane ID, source binding, selection and output cursor. Bind to the
  run rather than just the file path. A move retains the binding; another
  view gets its own cursor. Only one foreground writer owns interactive
  stdin at a time. **New run** creates an independent invocation.

Use [C1a and C2](2026-12-14_command_surfaces_plan.md#c1a-readings-and-context-bindings)
for latest status, ordered stream events and one final workflow outcome.
An admitted workflow can use the same provider with zero visible panes.
A run result is not an implicit write to Mere. A binding can pass admitted
output to a parser or another step. Committing parsed data is a separate
operation checked by its owner. Reattaching after restore requires a live
matching owner and current authority. Never repeat a launch, request or
write to reconstruct a view. Resident work uses Servitor's gate.

**Last close (D8).** Count attached views of this run across windows
after a placement change commits. Hiding a tab, moving a pane and closing
one of two views leave the run alone. When the last view of a live local
run closes, offer **Stop** or **Keep running locally** and let the user
configure that choice. Stop requests cancellation from the owner; report
its actual outcome. Keeping a run releases the pane's input binding but
leaves the same run discoverable for reattachment or stopping, within its
existing grants and limits. This promises neither restart after host exit
nor transfer to a resident. Recheck the run and generation if it finishes
or gains a new view while the choice is open.

**Done when** a general host and branded Turnstone run the same definition.
Exercise the same input component on both targets for each portable role
(D4). Report a target-specific provider as such. Keep the P2 path working
while P3 qualifies. Verify opening a bare standard component, attaching a
second view and invoking the same provider in a workflow without a pane.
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

For standard providers, run the upstream CLI stream, terminal and HTTP
service cases through the embedded host. Also perform one counted write,
then resize, reparent, reveal, duplicate and restore the pane. Check at
the destination that the count remains one. Check that an explicit second
run has a new identity. Repeat with a counted HTTP request. Inspecting the
artifact must leave the count at zero. Exercise a binary stdout stream,
a closed reader, a stale stdin writer, an absent downstream handler and
revocation mid-response. Verify the other run remains usable. A deliberately
repeated write must fail the test even when the final display is identical.

Check that an unchanged saved binding launches once on an explicit click.
Substitute another file at the same path, revoke a grant, change only the
adapter, and restore with the original run gone: each must launch zero
times. Exercise both last-close choices and their configured forms. Reattach
to the same local run and verify that no resident job was created. Adapt a
Preview 1 command, compare its streams and exit with the reference, check
the original byte for byte and reject a reactor and a denied derived import.

**Done when** every advertised combination has passing positive, negative
and cleanup checks. List all unclaimed and unrun rows. A missing case,
changed upstream inventory, unexpected pass or failure, corrupt reference
or false support claim must be detected. Compare independent expectations,
not just two ports that share the same bug. Keep captures local.

## Findings

- 2026-12-23: WASI 0.3.2 has neither maps nor annotated imports in its WIT,
  so W7 needs no test of them yet. The component model's own tests of both
  are gated, and Wasmtime 51 keeps those features off.
- 2026-12-23: `guest-sandbox` put no limit on host handles. A guest with a
  directory or a network grant could have used up the file descriptors of
  the whole host process. `Budget::handles`, 256, now caps its resource
  table, and `wasi-host` allows as many open HTTP requests.
- 2026-12-23: An HTTP grant is a whole origin. A `document-host` grant names
  a host and covers every scheme and port on it, which on this machine is
  every local server. The two are not joined yet.
- 2026-12-23: Neither generation of `wasi:http` follows a redirect. The
  guest gets the 3xx answer, so each hop is a request that meets the same
  check. `wasmtime-wasi-http` trusts the Mozilla roots it bundles instead of
  the machine's store, and reports `http` as the scheme of every request a
  service receives.
- 2026-12-23: One component may export a command and a service. All fourteen
  upstream cases for the service world do. `Artifact::roles` lists every
  entry, `as_command` and `as_service` choose one, and the choice is part of
  a binding.
- 2026-12-23: Eleven of the upstream socket cases need IPv6 and pass on a
  machine that has it. The two WASI 0.3 cases that fail here fail on stock
  Wasmtime 51.0.2 too: one sends a request without a path, the other puts a
  user name in the address. Four AssemblyScript cases for Preview 1 pass on
  stock Wasmtime, which runs such modules directly, and fail through its
  official adapter, which we use.
- 2026-12-21: The previous output pipe cloned the entire capture on each
  read. `wasi-host/src/output.rs` now copies only the requested bytes per
  stream from a bounded capture. A fast view cannot consume a slow view's
  bytes. `wasi-pane/src/check.rs` validates and links on a worker that has
  neither grant authority nor a run book. Only a pending explicit launch
  can turn a fresh check into a run on the host thread.

- 2026-12-21: The [upstream Rust P3 programs](https://github.com/WebAssembly/wasi-testsuite/tree/prod/testsuite-base/tests/rust/testsuite/wasm32-wasip3)
  can import 0.2 and 0.3 and export **both** command entries.
  `wasi-artifact/src/interface.rs` selects 0.3 for this pair.
  `wasi-host/src/command.rs` links both sets of imports and checks the
  selected export without instantiation. A failed check or run does not
  cause a second call through the compatibility export. The upstream
  flush case reads a prompt before sending input, which requires live pipes.
- 2026-12-21: The [Preview 1 adapter](https://github.com/bytecodealliance/wasmtime/blob/release-51.0.0/crates/wasi-preview1-component-adapter/src/lib.rs#L2216-L2225)
  lowers nonzero `proc_exit` to failure. `wasi-host/tests/rust_commands.rs`
  distinguishes that result from a numeric exit via `exit-with-code`.

- 2026-12-21: `InstallRecord::verify_component` in
  [wasm_admission.rs](../../../host/crates/script/document-host/src/mod_loader/loader/wasm_admission.rs)
  skips hash comparison in development mode. Its success alone cannot
  establish the exact saved binding required by D7. Platen's
  [`transfer_to`](../../../host/crates/platen/platen/src/panes.rs) stages
  both workspaces; removing the old placement during a move is not a close.

- 2026-12-21: Turnstone's `src/app/mod_project_arms.rs` opens a viewer
  project; `src/app/contributed_pane_arms/open_contributed_pane.rs` reveals
  an existing pane by kind and source. `src/mod_viewer.rs` calls the pure
  viewer again on width changes. Reuse the placement machinery, not that
  execution trigger, for a command or service. Incipit's
  [application runner](../../../host/crates/incipit/src/application.rs)
  correlates a pending ticket with an outcome; a live stream and service
  route still need an owner outside the pane.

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
- 2026-12-21: `guest-sandbox/src/floor.rs` previously seeded the **secure**
  source too. Both
  [WASI 0.2](https://github.com/WebAssembly/wasi-random/blob/v0.2.0/wit/random.wit)
  and [0.3](https://github.com/WebAssembly/WASI/blob/main/proposals/random/wit/random.wit)
  require deterministic hosts to omit it. D23's replay requirement applies
  to nonsecure randomness. `Floor::offers`, linkage and document-host
  preflight now distinguish the two profiles. `tests/sandbox.rs` checks
  pure refusal, repeatable insecure draws and the interactive secure source.
- 2026-12-21: `app-host/src/lib.rs` still takes strings in `ActionSink`.
  Command surfaces D24 is planned. `mod-host/src/parser.rs` decodes the
  versioned document and resets address, provenance and trust. In the
  resolved Inker dependency, `document.rs` has recursive `Block::Quote`
  and list items. A typed WIT document would need indirect references.
- 2026-12-21: `host/crates/script/mod-targets/src/lib.rs` still classifies
  browser document, parser and viewer components as planned. It describes
  mod kinds, not the imports of an individual artifact.
  `crates/script-wire/tests/wit/conformance.wit` is synchronous.
  The earlier browser probe in `host/testing/guest-runtime-p1/web/` *(historical citation)* <!-- doc-audit: historical-path --> used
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
- 2026-12-21: W6/W7 (partial). `wasi-artifact` inspects components and derives
  Preview 1 commands without Wasmtime. `wasi-host` checks and runs native
  0.2 and 0.3 commands. The pure sandbox omits secure random.
- 2026-12-21: W9/W10 (partial). `graphshell-wasi` exposes inspection, explicit
  launch and saved binding checks. `RunBook` owns local runs, stream access,
  view attachment and last-close handling. Rust command tests and selected
  upstream cases exercise the embedded provider, not a graphical application.
- 2026-12-21: W9/W10 (native Graphshell). `graphshell-wasi-pane` embeds
  the command host in a retained Cambium/Genet view and a native window.
  `tests/controls.rs` drives inspection, saving, last close, reattachment
  and live stdin through the controls. `tests/native_window.rs` exercises
  presentation and readback. This is separate from Turnstone and web delivery.
- 2026-12-23: W7, network. `wasi-host` links sockets, name lookup and HTTP
  for 0.2 and 0.3 and refuses each call that no grant covers. Calling out,
  answering, datagrams and HTTP requests are separate grants, and a host
  name reaches only the addresses the run's own lookup found. HTTP services
  answer requests that the host hands them, each from an instance of its
  own, and nothing listens on a socket. The command line and the pane take
  and show the grants. Every rule was broken on purpose once, and a test
  failed each time. Open: middleware with its next handler, one origin check
  shared with `document-host`, and an offline switch.
- 2026-12-23: W10, upstream suites. `graphshell-wasm-tests` records each
  suite's revision and files, the claims and the known results, and runs
  every case in a process of its own. Passing: all 260 core language files,
  42 of 81 component files, 53 of 55 WASI 0.3 programs and 68 of 72
  Preview 1 programs. Of the component files 32 need features Wasmtime 51
  keeps off, and the 7 failures are the files the suite itself lists as not
  yet working on Wasmtime. The 2 WASI 0.3 failures are the same on stock
  Wasmtime 51.0.2. The 4 Preview 1 failures come from the official adapter.
  Wasmtime's interpreter gives the same results, except that one component
  file needs shared memories, which it lacks. Open: a service that calls a
  missing next handler, a reply sent to the wrong mount, and the
  application rows.
