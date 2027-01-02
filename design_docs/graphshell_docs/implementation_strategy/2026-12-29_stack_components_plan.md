# Component contracts across the stack

**Status: in progress, 2027-01-01.** The fourth commitment is adopted. This is the
family plan for deciding which service contracts, adapters and protocols
survive it. A retirement below is a target, not a claim that code has gone.
The [projection vocabulary and host memory plan](#p6a-self-contained-projection-vocabulary)
has a negotiated implementation and a qualification harness. See also [owner declarations](2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once).

Transport and protocol independence lets us change the connection. Data
orientation and projections let us change the view. One wgpu device lets
the parts of a frame share graphics resources. The fourth commitment lets
us change who implements a service without rewriting the caller.

A useful test is Knot's sync host asking for a vault's lock state. Today the
client asks for a custody answer and then checks whether it got a lock
state. The resident knows enough about this particular call to wait for a
disconnect differently. The target is a typed operation returning the lock
state or a refusal. A caller can still tell that its link broke. Changing
the custody implementation should not require changing the caller, the
resident's dispatch loop or the rules for every other service.

For the concrete cuts see [Armillary](#p3-armillary-binds-a-service-without-learning-the-domain),
[the three service tunnels](#p4-retire-the-application-specific-plumbing),
[the wire comparison](#p5-compare-the-wires-at-the-same-operation),
[how the two crates were retired](#how-the-two-crates-were-retired)
and the [retirement ledger](#retirement-ledger).

## Decisions

- **D1. Fourth architectural commitment (Mark, 2026-12-29).** Refines
  `mere:stack.3`. Adopted: “Component-oriented software composition through
  WebAssembly, WIT and WASI.” Mark: “yeah, let's make that the fourth
  architectural commitment. let's put together a stack-wide plan for this,
  including what we can actually retire. hit me with the real forks.”
  WIT describes the callable contract, the WebAssembly Component Model
  composes portable implementations and WASI supplies standard system
  interfaces. Apply this across the family, including our own software.

  Links: area The stack · draws on mere:stack.1, mere:stack.2, mere:stack.8, wasm-components D2, wasm-components D4, pane-workspace D6 · stack · summary Component-oriented software composition through WebAssembly, WIT and WASI is the fourth architectural commitment of the Merely stack.

- **D2. What must have a contract (Mark, 2026-12-29).** Refines
  `mere:stack.3`. Selected: “Every independently replaceable service,
  including native and resident providers, has a WIT contract. Keep direct
  Rust calls inside a trusted implementation.” Mark: “1, but look into how
  far we can go in the 3 direction. if there's no cost and it allows
  reuse/reassembly in new ways... that's better modularity, no?” Account
  for services even when they only have native consumers. D9 settles
  the extension to APIs released together across repositories.

  Links: area The stack · draws on stack-components D1, mere:stack.1, mere:engine-split D1 · plans stack-components P1, stack-components P2 · stack · summary Every independently replaceable service has a WIT contract, including native and resident services. A contract need not put a runtime or serialization on a native call.

- **D3. Package ownership (Mark, 2026-12-29).** Refines `mere:stack.9`.
  “Domain owners publish independently versioned WIT packages. Graphshell
  owns presentation and hosting interfaces, shared tooling and composition.”
  The original C0 placement describes the implementation we are leaving.

  Links: area The stack · draws on stack-components D2, mere:engine-split D22 · amends mere:capability-door D14 · plans stack-components P1 · stack · summary The owner versions its domain packages independently. Graphshell owns presentation, hosting, common tooling and composition.

- **D4. Authority at binding and at use (Mark, 2026-12-29).** Refines
  `mere:capability-door D8`; applies `mere:stack.2`. “A generic door admits
  a caller and binds a scoped service. Dramatis and other owners provide
  typed adapters and enforce domain policy; Djinn can still revoke the
  binding.”

  Links: area The stack · draws on stack-components D3, mere:stack.2, mere:stack.8 · amends mere:capability-door D8, armillary:djinn-slimming D13 · plans stack-components P3, stack-components P4 · stack · summary Djinn admits, binds and revokes. The service owner interprets and enforces domain authority at each use.

- **D5. Services outside a view (Mark, 2026-12-29).** Applies
  `mere:stack.3`. “Give all three typed service interfaces. Reserve
  projection intents for actions on a presented view. Retire the service
  tunnels after caller parity.” The three are blobs, log access and
  reservoir creation. This also governs future service introductions.

  Links: area The stack · draws on stack-components D2, stack-components D4 · plans stack-components P4 · stack · summary Blob, log and reservoir callers bind services without opening a view. Projection intents act on a presented view.

- **D6. Keep the two wires distinct (Mark, 2026-12-29).** Refines the
  carrier choice of `mere:capability-door`. Selected: “One WIT contract,
  separate bindings. Keep Chirograph CBOR for projection streams; use
  generated service RPC on admitted channels. Keep sealed bytes intact.”
  Mark: “1, but compare chirograph and the rpc encoding's approaches”.
  See the comparison under P5. This supersedes the planned wholesale
  replacement of local and stdio projection carriers.

  Links: area The stack · draws on stack-components D2, mere:engine-split D210, mere:engine-split D225, mere:engine-split D227 · amends mere:capability-door D19, mere:capability-door D21, mere:capability-door D23 · plans stack-components P5 · stack · summary One WIT contract can have direct, component and generated RPC bindings. Chirograph CBOR stays on projection streams. Preserve sealed bytes.

- **D7. Retire by demonstrated coverage (Mark, 2026-12-29).** Applies
  `mere:stack.1`. “Target upstream Rust tooling. Test today's wRPC against
  real callers, fix or contribute missing pieces, and retain only
  demonstrated gaps. Keep lightweight direct Rust builds.”

  Links: area The stack · draws on stack-components D6, mere:stack.1 · amends mere:capability-door D17 · plans stack-components P2, stack-components P5 · stack · summary Replace local native binding and RPC machinery with upstream Rust tooling where current callers demonstrate parity, keeping only measured gaps.

- **D8. Large results (Mark, 2026-12-29).** Applies `mere:stack.6` and
  `mere:stack.8`. “Keep small values inline. Transfer large sealed envelopes
  through bounded streams with a completion result and verify before
  exposing them.”

  Links: area The stack · draws on stack-components D6, mere:stack.6, mere:stack.8, wasm-components D1 · plans stack-components P6 · stack · summary Keep small results inline. Stream large sealed envelopes under explicit bounds and require successful completion and verification before use.

- **D9. Joint releases (Mark, 2026-12-29).** Refines D2 and
  `mere:stack.3`. Mark, on D9 to D12: “1 on all four.” Selected:
  “Prefer WIT for jointly shipped cross-repo services when it enables a
  named second assembly and the direct binding preserves cost and
  semantics. Require it for independently replaceable services.”

  Links: area The stack · amends stack-components D2 · plans stack-components P2 · stack · summary Prefer WIT for joint releases where a named second assembly benefits and the direct binding preserves cost and semantics. Independent replacement requires it.

- **D10. Saved roles (Mark, 2026-12-29).** Applies `mere:stack.3`;
  refines pane-workspace D7. Selected: “Save the versioned WIT operation
  plus any domain meaning the type cannot express. Resolve the provider
  separately so users can swap it.”

  Links: area The stack · draws on stack-components D2, pane-workspace D6 · amends pane-workspace D7 · plans stack-components P7, pane-workspace W7 · stack · summary Save a role's versioned operation and domain meaning separately from provider selection and live authority.

- **D11. First-party door cutover (Mark, 2026-12-29).** Applies
  `mere:stack.2` and `mere:stack.8`; refines D4 for `app-connect/v1`.
  Selected: “Use a coordinated version cutover for our own apps and
  resident. Refuse stale pairs with a clear update or restart path.
  Preserve verified data and grants.”

  Links: area The stack · draws on mere:stack.2, mere:stack.8 · amends stack-components D4 · plans stack-components P3, stack-components P4 · stack · summary Upgrade first-party clients and resident together. Refuse mismatches with recovery instructions and preserve verified data and grants.

- **D12. Package delivery (Mark, 2026-12-29).** Refines D3 and
  `mere:stack.9`. Selected: “Publish language-neutral versioned WIT
  bundles from the owner's source. Let Cargo and other tools consume
  the same bundles, including offline.”

  Links: area The stack · draws on stack-components D2 · amends stack-components D3 · plans stack-components P1 · stack · summary Publish one versioned WIT bundle per owner package for Cargo and other tools, including offline use.

- **D13. Release one remote resource (Mark, 2026-12-29).** Applies
  `mere:stack.6`; refines D7. “Keep release private to the RPC binding
  until upstream provides it. Preserve the portable session API and let
  retirement proceed independently.”

  Links: area The stack · draws on stack-components D6, mere:stack.6 · amends stack-components D7 · plans stack-components P5 · stack · summary Release individual resources through a private RPC adapter until upstream covers the behavior. Keep the portable world unchanged. Crate retirement does not depend on upstream acceptance.

- **D14. Native data bindings (Mark, 2026-12-29).** Refines D7.
  “yeah, let's decouple native type generation from rpc generation.
  what can we use upstream for the native side? i'd really rather not
  maintain our own wit generator.” Selected: “Use upstream generation
  at build time. Keep a small Rust syntax filter for plain data only,
  plus our Serde settings. Never generate fields or variants ourselves.”

  Links: area The stack · draws on stack-components D9 · amends stack-components D7 · plans stack-components P2, stack-components P5 · stack · summary Upstream generates native records and variants. Keep only data selection and format policy on the native path, independently of RPC.

- **D15. Opt in to adapters (Mark, 2026-12-29).** Applies D9 and D14.
  “Make values itself lean, move conversion and wire callers to explicit
  features now, and coordinate any affected external callers.”

  Links: area The stack · draws on stack-components D9, stack-components D14 · plans stack-components P2, stack-components P5 · stack · summary The values feature means plain native data. Callers explicitly select conversion, guest crossings and wire support.

- **D16. Retire the standalone generator (Mark, 2026-12-29).** Applies
  D7 and D14. “yeah, let's retire the standalone generator too. keep the
  conformance tests, obviously.” Run the golden fixture and arbitrary
  interface coverage on upstream declarations with the same adapters as
  production. Keep comparison against an independent upstream codec.

  Links: area The stack · draws on stack-components D7, stack-components D14 · plans stack-components P2, stack-components P5 · stack · summary Conformance and coverage use upstream declarations. Retire the standalone emitter while retaining independent tests of the wire.

- **D17. Upstream service bindings (Mark, 2026-12-29).** Refines D7.
  “Target 0.13’s generated calls and codecs. Use the RC for qualification
  and keep stable as the comparison until the release.” Mark: “1 on both.
  let's go ahead and replace everything we can with upstream wrpc. what
  would it take to retire both crates outright?”

  Links: area The stack · amends stack-components D7 · plans stack-components P5 · stack · summary Target upstream wRPC 0.13 for service calls and codecs. Compare the release candidate against stable, without shipping the candidate.

- **D18. Release acknowledgement (Mark, 2026-12-29).** Refines D13.
  “Acknowledge completion only after cleanup or a verified repeat.
  Distinguish refusal from a lost reply, without exposing other callers’
  handles.”

  Links: area The stack · amends stack-components D13 · plans stack-components P5 · stack · summary A binding acknowledges release after cleanup or a verified repeat. Refusal differs from an unknown outcome after disconnection.

- **D19. Which paths ship (Mark, 2026-12-29).** Applies D15 and D17.
  “Keep direct and component bindings in normal builds. Move every RPC
  caller to opt-in upstream 0.13 qualification, without shipping the old
  RPC implementation.”

  Links: area The stack · draws on stack-components D15, stack-components D17 · plans stack-components P2, stack-components P5 · stack · summary Direct and component builds remain independent of RPC. Qualify the upstream service path explicitly.

- **D20. Native byte budgets (Mark, 2026-12-29).** Applies D15.
  “Use checked Postcard counting only for the supported native shapes.
  Verify encoded lengths against upstream, including limit and integer
  boundaries. Don’t change any bytes on the wire.”

  Links: area The stack · draws on stack-components D14, stack-components D15 · plans stack-components P2, stack-components P5 · stack · summary Count supported native values without allocating a wire payload. Check the count against upstream wRPC. Postcard does not encode the RPC.

- **D21. Independent oracle (Mark, 2026-12-29).** Refines D16.
  “Keep the old codec and necessary fixture data only under tests as a
  frozen independent oracle. Retire its generator and all shipping code.
  Compare both upstream lines against it.”

  Links: area The stack · amends stack-components D16 · draws on stack-components D17 · plans stack-components P5 · stack · summary Keep a frozen, test-only value oracle against both upstream lines. Retire the generator, production codec and dispatch.

- **D22. Compare admitted carriers (Mark, 2026-12-29).** Applies D6,
  D17 and D19. “Qualify both plain delivery and one wRPC invocation per
  Yamux stream on a real Djinn-admitted local connection. Keep Yamux
  test-only, without choosing a production carrier.”

  Links: area The stack · draws on stack-components D6, stack-components D17, stack-components D19 · plans stack-components P5, stack-components P6 · stack · summary Compare plain service delivery and one invocation per Yamux stream after Djinn admission. Yamux is a test dependency, not a production selection.

- **D23. Large-graph qualification (Mark, 2026-12-30).** Applies D8,
  D19 and D22. Mark, on D23 to D25: “1 on all three. how far can we
  generalize that decoder without effectively maintaining our own codec
  again?” Selected: “Qualify a separate versioned transfer interface on
  the real hosts. Stream the full keyframe through the same component
  on native and P7 Chromium, with a bounded guest and host-owned staging
  and verification. Keep the shipping world unchanged.”

  Links: area The stack · draws on stack-components D8, stack-components D19, stack-components D22, guest-runtime D15 · plans stack-components P6 · stack · summary Qualify a versioned large transfer with one component on native and P7 Chromium. Hosts stage and verify the bytes. Keep the shipping world unchanged.

- **D24. Session identity on a relay (Mark, 2026-12-30).** Applies
  D6 and D8. “Bind the public session name at the producer before
  sealing. Keep each hop’s resource handles private, forward the
  envelope intact and reject mismatches.”

  Links: area The stack · draws on stack-components D6, stack-components D8 · plans stack-components P6 · stack · summary Seal the public session at the producer. Keep handles hop-local and reject a different sealed name even with a valid digest.

- **D25. How far to adapt the decoder (Mark, 2026-12-30).** Refines
  D7. “Guard the specific transfer’s framing, lengths and totals ahead
  of the generated decoder, with allocation tests. Leave general per-type
  limits to upstream. Keep the RC unmodified.”

  Links: area The stack · amends stack-components D7 · draws on stack-components D17, stack-components D23 · plans stack-components P6 · stack · summary Guard the bounded transfer before generated value decoding. Keep arbitrary WIT layout and decoder allocation controls upstream.

- **D26. Open Chirograph items directly (Mark, 2026-12-30).** Applies
  D8 and D23. “let's go ahead and adopt the fork in chirograph.”
  “Extend our fork with a classified single-pass API. Validate unread
  bytes even on a schema error, keep byte errors first, and use it at
  both sites.” The sites are a typed envelope payload and an ordinary
  wire item. Check the outer digest over the unsigned fields, including
  the exact payload bytes, before decoding the typed payload. Both
  `serde::from_slice` and `DecodeOptions::deserialize` return the
  non-exhaustive `DeserializeError` directly.

  Links: area The stack · draws on stack-components D8, stack-components D23 · plans stack-components P6 · stack · summary Decode typed Chirograph items directly. Keep errors classified by default and preserve structural error precedence and the sealed format.

  *Refined 2026-12-31, Mark, on the [upstream API review](https://github.com/mrothNET/cbor-core/pull/18#issuecomment-8256399675): “1 and 2 make good sense” and “wise to keep it non exhaustive.”*

- **D27. Simple values are not integers (Mark, 2026-12-30).** Applies
  D26. “Accept main’s correction at both sites. Keep actual integers,
  booleans and null unchanged, and test the distinction.”

  Links: area The stack · draws on stack-components D26 · plans stack-components P6 · stack · summary Do not turn arbitrary CBOR simple values into numbers through Serde.

- **D28. First-party portable features run as components (Mark, 2026-12-31).**
  Refines D2, D9 and `mere:stack.3`; amends wasm-components D4. Asked whether
  portable first-party features link natively by default or always execute in
  `guest-sandbox`: “I am into 2 but curious if and where that breaks. If so,
  then 1.” Shown the live-truth, `.cwasm` cold-start and iOS Pulley seams:
  “I'm okay with jitless native builds linking the wit provider.” Self-contained
  portable first-party features across the family are authored against WIT,
  compiled to `wasm32-wasip2` / WASI 0.3, and execute as `.wasm` (with
  host-verified `.cwasm` AOT caches on desktop and `jco` on web) in
  `guest-sandbox` by default so sibling apps and peers can cross-mount, pin
  and hot-swap them. Services sitting beside live in-process truth (`MereHost`,
  `knot_endpoint`) stay native WIT `Handler` providers, and JIT-less native
  builds may link a WIT-shaped first-party provider directly when Pulley's
  8x to 32x cost exceeds a budget, while `.wasm` overrides still shadow the slot.

  Links: area The stack · amends stack-components D2, stack-components D9, wasm-components D4 · draws on guest-runtime D8, guest-runtime D12 · plans stack-components P2, stack-components P7, stack-components P8 · stack · summary Execute self-contained portable first-party features as .wasm / .cwasm components by default; keep native WIT providers beside live truth and as a JIT-less native build fallback.

- **D29. Minimal portable worlds across heterogeneous hosts (Mark, 2026-12-31).**
  Applies D10, wasm-components D4 and mod-projects D2. Selected: “(Recommended)
  Keep portable component worlds minimal (such as Floor::Pure) so the exact
  same .wasm instantiates in every app, and express medium-specific powers
  (like live audio/MIDI playback) through separate typed operations or saved
  roles (stack-components D10 / command-surfaces D1) that hosts with the engine
  fulfill and other hosts omit or mark unavailable.” Required imports remain
  unlinked when unoffered or ungranted and fail preflight and instantiation.

  Links: area The stack · draws on stack-components D10, stack-components D28, wasm-components D4, mod-projects D2, command-surfaces D1 · plans stack-components P7, stack-components P8 · stack · summary Keep portable component worlds minimal so one .wasm mounts in every app, and bind medium-specific host engines through separate typed roles.

- **D30. Component runtime scope (Mark, 2026-12-31).** Applies D1,
  guest-runtime D12 and guest-runtime D13. Selected: “Specify only the WIT
  component runtimes here (Wasmtime Cranelift / .cwasm, Pulley, and browser
  jco) and cite Genet by path, leaving genet-wasm's choice of wasmi vs.
  Wasmtime an internal Genet decision.”

  Links: area The stack · draws on stack-components D1, guest-runtime D12, guest-runtime D13 · plans stack-components P7 · stack · summary Scope stack component execution to Wasmtime (Cranelift / .cwasm and Pulley) and browser jco, citing Genet separately for page WebAssembly.

- **D31. Vocabulary lifetime (Mark, 2027-01-01).** Refines D6 and D10.
  “yeah, 1 for the wire, persistent owner-published semantic definitions across the stack.”
  Option 1 was a self-contained vocabulary in each keyframe or diff
  with immutable definitions shared in the mounted client. See
  [command surfaces C1b](2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once)
  for persistent declarations.

  Links: area The stack · draws on command-surfaces D43 · amends stack-components D6, stack-components D10 · plans stack-components P6a, command-surfaces C1b · stack · summary Share definitions inside each sealed message; persist owner-published meanings separately from local references and live authority.

- **D32. Peer agreement (Mark, 2027-01-01).** Refines D31.
  “(Recommended) Negotiate projection 1.4 end to end, retaining envelope v1. Only agreed 1.4 sessions get the new payload. Serve existing bytes on older sessions, including through mixed relays.”

  Links: area The stack · draws on stack-components D24, stack-components D26 · amends stack-components D31 · plans stack-components P6a · stack · summary Negotiate projection 1.4 before sealing; keep envelope v1 and the established payload on older sessions.

- **D33. Compact representation (Mark, 2027-01-01).** Refines D31.
  “(Recommended) Define one table format with individually shared complete actions and ordered profiles, plus inline for small or unique batches. Choose deterministically by size and keep the presentation key once per keyframe.”

  Links: area The stack · draws on stack-components D32 · amends stack-components D31 · plans stack-components P6a · stack · summary Use complete actions and ordered profiles in one local table format, or inline by deterministic size.

- **D34. Unfamiliar actions (Mark, 2027-01-01).** Applies D31 and
  command-surfaces D43. “(Recommended) Keep the complete disclosed live offer usable without a catalog; allow a durable semantic link only when explicitly published and checked. Unknown or incompatible links cannot become saved bindings.”

  Links: area The stack · draws on stack-components D31, command-surfaces D43, command-surfaces D44, command-surfaces D45 · plans stack-components P6a, command-surfaces C1b · stack · summary A disclosed action can work live without a catalog; saving requires a verified explicit semantic link.

- **D35. Other data (Mark, 2027-01-01).** Refines D31.
  “(Recommended) Cover projections, diffs and separately versioned document readings. Keep independent resources self-contained, preserve existing capture bytes and verify replay of both generations.”

  Links: area The stack · draws on stack-components D32 · amends stack-components D31 · plans stack-components P6a · stack · summary Apply typed tables to projections and separately versioned readings while preserving resource independence and capture formats.

- **D36. Shared representation (Mark, 2027-01-01).** Refines D31.
  “(Recommended) Make shared immutable definitions and indexed bindings the normal producer and mounted model. Coordinate the Rust API change across consumers. Materialize owned copies only at boundaries that require them.”

  Links: area The stack · draws on stack-components D33 · amends stack-components D31 · plans stack-components P6a, stack-components P8 · stack · summary Share definitions from construction to mounted views and index validated bindings rather than expanding every offer.

- **D37. Host memory (Mark, 2027-01-01).** Refines D8.
  “(Recommended) Let each host reserve within its configured, shared budget using checked table sizes and current headroom. Keep a measured low-memory path and refuse over-budget work before publication.”

  Links: area The stack · draws on stack-components D23, stack-components D25 · amends stack-components D8 · plans stack-components P6a, guest-runtime P7 · stack · summary Reserve within host budgets using checked sizes and measured headroom, with a low-memory path and atomic refusal.

- **D38. Producer cost (Mark, 2027-01-01).** Refines D33.
  “(Recommended) Include producer construction, sizing and sealing. Reuse measured or sealed work and pursue upstream counting or writing support if needed. Require byte parity; keep one CBOR codec.”

  Links: area The stack · draws on stack-components D26, stack-components D36 · amends stack-components D33 · plans stack-components P6a · stack · summary Account for production and resume sizing as well as decoding; reuse encoder work without introducing a second CBOR implementation.

## Scope and related plans

This plan owns the cross-repository decisions, consumer cuts and deletion
criteria. The detailed work has one home per subject:

- `mere/design_docs/doctrine.md`, Stack 1 to 4, 6, 8 and 9: reuse, identity,
  interfaces, platforms, lifetime, bounded work and the two roots. A Wasm
  component is an independently bound artifact. The source-level “component”
  of Stack 1 can still be a module in a Rust crate.
- [Wasm components](2026-12-17_wasm_components_plan.md), W6 to W10:
  preflight, WASI, generated bindings, product integration and application
  platform tests. [Guest runtime](2026-11-21_guest_runtime_plan.md) D12
  governs browser execution. [Script identity](2026-12-22_script_identity_plan.md)
  governs the artifact and its updates.
- [Applications and panes](2026-12-19_pane_workspace_plan.md) D6 and D7,
  [commands](2026-12-14_command_surfaces_plan.md) D23 to D28 and D33,
  and [mod projects](2026-11-25_mod_projects_plan.md): one runner, editable
  workflows, permissions, inspection, replacement and recovery.
- [Authoring handoff](2026-12-29_common_authoring_plan.md#from-a-command-to-an-owner-result):
  Graphshell distributes the five scoped `propose` interfaces (common-authoring
  D1). They do not replace independently versioned domain services (D3).
  Cargo metadata locates the WIT source. Check language-neutral, offline
  bundle delivery under D12 separately from guest execution under P7 and
  product integration under P8.
- [Hosting contract](../technical_architecture/2026-12-06_hosting_contract.md),
  [portable application components](../technical_architecture/2026-12-31_portable_application_components.md)
  and [projection offers](2026-10-30_app_projection_offers.md): mounting,
  relay, the native-core versus portable-component boundary across products,
  disclosures and the current application-provider exchange.
  `mere/design_docs/mere_docs/implementation_strategy/2026-10-30_capability_door_plan.md`
  owns admission, introduction and service channels.
  `armillary/design_docs/armillary_docs/implementation_strategy/2026-10-31_djinn_slimming_plan.md`
  records the split between the door, client and resident.
- `mere/design_docs/mere_docs/implementation_strategy/2026-11-07_engine_split_plan.md`
  D209, D210 and D225 to D229 distinguish the sealed projection bytes,
  the application door and browser native messaging. The older door plan's
  discussions of replacing JSON describe an earlier wire.
- [Domain change checks](2026-12-25_domain_change_check_plan.md) own
  validation semantics and limits. Genet's
  `genet/design_docs/2026-11-25_webassembly_pages_plan.md` owns the
  `WebAssembly` object in a page or worker. A page gaining that object does
  not acquire the host application's imports.

## Phases

P1 to P8 are responsibilities with acceptance criteria, not a build order.
P1 supplies the contracts. P2, P3 and P5 bind them. P4 names the consumer
cuts that depend on those bindings. P6 applies wherever a result can be
large. P6a covers projection representation, publication and mounting.
P7 covers loading and assembly. P8 closes the work in the products.

### P1. Publish the owner's contract

A [WIT world](https://component-model.bytecodealliance.org/design/wit.html)
says which interfaces a participant needs and which it supplies. A package
is the versioned collection they come from. Neither names a running provider.
A world is a useful contract even if both parties are ordinary Rust programs.

Replace the single release unit at
[world.wit](../../../crates/graphshell-endpoint/wit/world.wit) by imports
from the owners. Account for all 13 existing worlds. The proposed grouping
below identifies maintainers and dependencies, not new package names or
a requirement to publish one crate per world.

| Existing worlds | Source of truth and change |
| --- | --- |
| `app-core`, `app-settings`, `document-core` | Graphshell owns app and document host functions, lifecycle and command exchange. The settings variant imports the settings owner's interface. Standard WASI imports are dependencies, not rewritten here. |
| `block-guest`, `parser-guest`, `viewer-guest` | Graphshell owns the portable roles. A parser can change without republishing a viewer. The reader owns document meaning, the host the permitted edits and source identity. |
| `projection-provider`, `projection-relay` | Graphshell owns the session and presentation contract. Reuse the scene, score and sheet definitions with their suppliers (including Scenograph); the relay imports and exports the same session interface. |
| `settings-provider` | Source the revisioned operations with Cambium's `surface-api` contract. Graphshell owns the host binding. Each app owns the settings, validation and grants. |
| `authority-guest`, `causal-authority-guest`, `domain-change-check`, `checking-authority-guest` | Source the shared graph validation and change vocabulary with the Mere record contract. Keep the combinations of imports and exports distinct. Each product supplies its own validator. A change check need not bring a projection or UI. |

Apply the same rule to custody (Dramatis), log and blob storage (Eidetic
and the backing service owners), domain creation (Mere), carriers (Murm,
Retinue) and computation (Distillery). An owner need not be the process
that happens to serve a request. Keep host dependencies out of contract
packages. Neither root imports a product to describe its own interface.

- Publish a language-neutral bundle from the owner's source (D12).
  Include the WIT, package ID and version, exported worlds and the
  exact import closure by version and digest. Make the closure available
  offline. Cargo can deliver those same bytes, not a separately edited
  copy or a Rust build script that other languages must execute.
- Resolve the selected world and its transitive type imports, including
  versions and resource identity. Record the resolved contract identities
  and content digests with the build. Keep artifact identity, interface
  version and the active instance's generation separate. A release with
  unchanged names and altered types must be detected.
- Generate guest, host and native bindings from that resolution. Retire
  product-authored copies of a sibling's world, whole-file copying and
  local edits to generated bindings. A portable starter can carry an
  exact, reproducible dependency snapshot for offline work.
- Check [the candidate against its world](https://docs.rs/wit-component/latest/wit_component/fn.targets.html)
  and [compatibility between world revisions](https://docs.rs/wit-component/latest/wit_component/fn.semver_check.html)
  separately. Also compare imports to the host's actual supply and grant.
  A compatible type change cannot silently extend authority. Version and
  rebuild incompatible worlds under wasm-components D5. Keep old projects
  inspectable with the reason a rebuild or new binding is needed.

**Done when** a parser, relay, settings owner and each authority variant
resolve only the dependencies they use from clean checkouts. Resolve the
same release offline with Cargo and a non-Rust consumer. Compare the
resolved worlds and digests; reject a missing or altered import. Change a
projection type: affected clients see the change, a standalone authority
does not. Incompatible ownership, option, result, async and required-import
changes fail even with the original package and export names. A change of
artifact or grant invalidates the corresponding saved approval.

### P2. Use WIT without paying for a boundary twice

The right question for a service released with its caller is: *could
another provider use this operation unchanged?* Separate the cost of
maintaining a schema, generating Rust, adapting values and crossing a
process or sandbox. Only the last two have to affect an invocation.

| Binding | What the caller does | Cost to check |
| --- | --- | --- |
| Same trusted implementation | Call ordinary Rust with its normal borrowing and dispatch. | Baseline. A trait or a source file boundary is not a service. |
| Replaceable, linked natively | Compile against common value types and a generated or mechanically checked trait. Pass values directly to the bound provider. | Build dependencies, type identity, copies, adapters, allocations, validation and any new dispatch. Keep authority checks. |
| Portable component | Bind the approved world; lift and lower values through the Component Model's Canonical ABI. | Guest memory, copies, resource table, traps, interruptions, host calls and isolation. |
| Another process or device | Bind the same operations to the admitted channel, with P5's choice of wire. | Encoding, buffering, backpressure, authorization, latency and loss. |

Independent replacement requires WIT even if every caller is native.
For jointly shipped cross-repository services prefer WIT when a named
second assembly benefits and the direct path preserves cost and semantics
(D9). A repository boundary alone does not require it. Inventory the
functions and assemblies. Where an owned record is the entire input,
generate it once or reuse the existing type with a checked mapping. A
native call should not serialize a record just to prove it fits. Use
compile-time checks for a source-level boundary and enforce configured
bounds before allocating at an actual trust boundary.

- **Good candidates for wider use.** A revisioned settings owner usable
  in a branded app and a general host; a parser or authority callable by
  a local editor and the resident; a query, export or job description
  used by an embedded engine and a worker. Substitute the provider without
  forking the command, its result or its refusal types.
- **Split control from data.** Expose an admitted query, subscription,
  scene producer, rendering request or job. Keep the engine's indexes,
  transaction callback, shared frame buffers and command encoder local.
  A handle across an instance boundary identifies bounded access, not a
  Rust reference, a process address or a durable object ID.
- **Poor candidates for wrapping as-is.** A family crate's internal traits
  with lifetimes, generic callbacks, borrowed slices or GPU handles; DOM,
  layout and paint internals; per-sample DSP and per-tick body updates.
  Forcing an owned list into these signatures changes the algorithm and
  lifetime. Expose a coarser service if another assembly needs it.

**Done when** each candidate names two real assemblies or explains why it
stays internal. Compare existing Rust, direct typed Rust, RPC and component
paths where applicable on the same workload. Report normal and build
dependencies separately, binary size, allocations and bytes copied,
latency distribution, throughput and peak memory. Verify identical domain
results, errors, cancellation and permissions. Count any forced clone,
blocking executor or runtime dependency against the native path. Delete
parallel public type definitions where one contract covers both.

#### Native data bindings (D14 and D15)

Use [wit-bindgen-rust](https://docs.rs/wit-bindgen-rust/latest/wit_bindgen_rust/struct.Opts.html)
as a build dependency for the six endpoint interfaces and for settings.
Select data only. Keep the published worlds unchanged. Apply our JSON
field and variant spelling through upstream attributes. Exclude guest
functions, component metadata and unsafe lifting from the native modules.
The RPC build converts between native and generated service types at
its boundary. Keep it independently removable.

| Need | `graphshell-endpoint` feature | `settings-wit` feature |
| --- | --- | --- |
| Native values | `values` | default |
| Domain conversions and validation | `value-convert` | `convert` |
| Matching guest and host Rust types (`Cross`) | `value-cross` | `cross` |
| Checked native byte budget | `value-size` | not required |
| Direct, object-safe provider | `wit` (includes conversion and size) | `provider` (includes conversion) |
| Native RPC qualification only | `wrpc`, plus `wit-ipc` for a transferable endpoint | `wrpc` |

Select crossings separately from RPC, even for app-host. Block-host
needs the crossings; block-adapter needs conversion and the byte limit;
mod-host's viewer needs all three. The viewer, block and Woodshed notation
guests need conversion and crossings, not a local wire. Settings' guest
uses `testkit` and `cross`. Keep the root `cross` trait usable by settings
without generating a second set of scene types.

**Done when** `graphshell-endpoint/values` and plain `settings-wit`
build without either local binding crate, an executor or a component
runtime. Check their build dependencies too. Exercise domain conversion,
guest crossings and byte limits separately, including the shipped block,
viewer, projection and settings callers and Woodshed notation. Compare
the existing JSON representations, refusal cases and wire transcripts.
The old RPC generator's test fixture must not be mistaken for a caller.

### P3. Armillary binds a service without learning the domain

Keep Ostiary's portable declarations and admission protocol, Djinn's OS
peer checks, authenticated app identity, consent, registration, supervision,
lapse and withdrawal. Keep Armillary's task ownership, cancellation and
joined shutdown. Component instantiation does none of this for another
process. Change what is declared and what travels after admission.

The following is a **proposed logical schema**, not a new serialization:

| Record | Required information |
| --- | --- |
| Service requirement or offer | Provider selection or route, package/interface and supported version, expected role, requested or offered scope, permitted introduction modes. |
| Admitted binding | Caller and retained subject, provider identity and generation, resolved interface, narrowed grant reference, lifetime, revocation source, channel and limits. Created by the admitting side, never trusted from the caller. |
| Domain scope | Owner-defined vocabulary and verified version, requested versus granted subset, trusted description for consent. An unknown scope cannot grant access. |
| Live call | Binding, operation and arguments, call identity where needed, deadline, cancellation, outstanding bytes and completion. Keep transport failure apart from a typed domain refusal. |

An app declares a need. Djinn authenticates it, matches an offer and
intersects the app grant with the subject's live authority. The trusted
domain adapter further narrows that value and describes it for consent.
Djinn binds the result. The provider checks the live grant, operation,
arguments and its own domain rules on every use. A deputy passes the
caller's narrower authority, never its own. A WIT import describes a need;
a resource references a live instance. Neither is proof of permission.

On revoke, replacement, expiry or loss, refuse new work on the old
generation. Wake waiters, cancel or resolve outstanding calls according to
the operation's commit point, close resources once and join before reuse.
An already committed write cannot be made uncommitted by dropping a stream.
Direct introductions require a provider-side revocation path. Where one
cannot be enforced, the revocable binding must stay mediated. A copied
channel or a stale handle cannot establish a new principal.

**Installed pairs (D11).** Replace Ostiary's `app-connect/v1` in a
coordinated release of our apps and resident. Check the door version
before binding or sending domain calls. Test old app/new resident and
new app/old resident, including a running old process after an update.
The updated end must explain which side to update or restart. Verify
reconnection with a fresh binding and the same verified data and grants
under P4. Retire v1 rather than carrying a fallback in Djinn. This does
not set the compatibility policy for guest artifacts or remote protocols.

**Done when** the same admission path binds a projection, custody and a
non-view service (P4) on Linux, macOS and Windows. Adding another domain
changes its package, adapter and registration, without a new Ostiary
operation, Djinn dispatch arm or resident broker branch. Test a claimed
identity, wrong recipient, stale offer, broader scope, lost provider,
revoke during wait and a second unrelated caller that keeps working. Run
the portable contract and Djinn's native `door-serve` gates, including
the direct and proxied introductions in capability-door N1.

### P4. Retire the application-specific plumbing

**Custody.** Move the meaning of operations, labels and scope checks out
of `ostiary/src/declaration/{operation,authority}.rs` and the resident's
consent formatting into Dramatis-owned typed facets. Replace the
app-facing `CustodyCall`/answer dispatch and `expect_*` downcasts by
generated method results. A lock watch is cancellable work on a binding,
rather than a branch in `mere-resident/src/door/app_broker.rs`. Preserve
the difference between release and signing, namespace and persona limits,
pairing policy and acting as a profile. Keep custody in the protected
custodian. The separate `dramatis/crates/custody-wire` protocol is not
retired by changing the app-facing connection.

**Application offers.** Bind a provider's typed projection service through
its existing outward connection. Retire the hand-paired
`ProviderCall::Next(completed)` and work/result unions when a provider can
answer requests and notices, stop and reconnect without a reverse listener.
Keep offer, accept, withdraw, provider permission distinct from viewer
permission, session limits, deadlines, attribution, generation and lease
loss. Preserve the resident's route and disclosure checks. Compare Knot's
`knot_endpoint` and Retinue's `station-route` against their existing hosts.

**Services that impersonate views.** Bind these operations directly. A
visible ledger or card can still be a projection of the same service.

| Delete after parity | Replacement owned by the service | Behavior that must survive |
| --- | --- | --- |
| `graphshell-door/src/log_door/client.rs`: open a view, send `log.call` to a dummy instance, hash the call into a resource key and fetch the answer in chunks | A scoped log with typed operations, generation and a bounded reader for long results | Held log, generation conflict, busy versus refused, ordering, history, transactional writes and owner scope. |
| `graphshell-door/src/blob_door.rs` and `blob_door_source.rs`: `blob.call` intent and a ledger lookup solely to recover an answer | Scoped blob operations and owned read/write handles; explicit progress, result and close | Range, offset, quota, digest and Bao proof checks, cleanup, visible ledger and browser card formats. |
| `graphshell-door/src/domain_door.rs` and `mere-resident/src/resident_reservoir.rs`: obtain projection state just to send `mere.reservoir.ensure` | Ensure a named domain for the admitted persona and return the authorized route or a typed refusal | Existing versus new, idempotence, per-persona access and refusal of an inadmissible route. |

Do not translate a failed or unsupported service bind back into a less
restricted intent. A click on a graph object still uses a projection
intent with its actual observed instance, epoch and revision.

**Done when** Knot sync and its resident evidence path, the resident's
two-process Mere and reservoir callers, held-log and blob consumers and
Cleromancy's divination route work without dummy views. Include Turnstone,
Knot, Woodshed, Hocket, Isocosm, Retinue, Distillery and the resident's
own custody callers. Compare every existing permission and refusal,
including mismatched scopes, a lost watch, unknown operation, replaced
provider, double completion and revocation during transfer. Preserve an
old grant only when the owner can verify equivalence; ask for fresh consent
rather than silently widening it. Search callers, manifests, examples,
fixtures and browser bridges before removing any legacy entry point.

### P5. Compare the wires at the same operation

For discovery, a Chirograph client sends `CarrierRequest { id, body:
Discover }`. It can receive a `Notice` before the matching
`Response { id, body: Ok(Descriptor(...)) }`. A WIT client calls
`discover(none)` and receives `result<endpoint-descriptor, failure>`.
It can select a mount with `some(name)`. The latter call need not have a
wire at all. The two contracts overlap but their traffic is not identical.

For the same one-offer descriptor, upstream wRPC spends more bytes on the
request and fewer on the response (see discovery bytes in Findings). This favors a generated call for asking
for a lock state, for example. It is not a reason to recode a projection.
For a large sealed keyframe the payload stays the same size either way;
bounded transfer, avoiding copies and resuming rather than resending it
matter much more than the outer header.

| Question | Chirograph projection stream | Generated service RPC |
| --- | --- | --- |
| What travels? | A [CBOR Sequence](https://www.rfc-editor.org/rfc/rfc8742.html) of self-delimiting request and output items. The protocol defines the named variants, IDs, sessions and meaning of notices. | Interface/function and values in WIT order. [wRPC](https://github.com/bytecodealliance/wrpc/blob/main/SPEC.md) uses Component Model value encoding, not the in-memory Canonical ABI. Native code can use generated clients without running Wasm. |
| What can a reader infer? | Generic CBOR tools can see fields, variants and lengths. A correct reader still needs the Chirograph version, envelope rules and meaning. | Types drive decoding. Records need not repeat field names. Lists have lengths, cases have discriminants. Peers must agree on the resolved signature and order. A small value need not imply a smaller framed exchange. |
| Where is concurrency? | The session spans calls. Notices can arrive while input is quiet. Resume, negotiated revisions, disclosure, replay and re-opening belong to the projection protocol. | A method has a result and can carry streams and futures. Upstream frames async values by path within an invocation. How many invocations can progress together depends on the transport. The local blocking bridge does not supply that machinery. |
| What evolves? | Explicit carrier and envelope versions, CBOR representation, independent vectors and old-reader behavior. | Package versions, generated signatures, resource lifetime and transport support. An export of the right name is insufficient. |
| What stays? | The projection wire, sealed keyframes and diffs, notices, lateness rules and relays. | A scoped typed service at either end. The channel's authentication, authority, limits and recovery are still ours. |

The retired pipe sent a name followed by value bytes. The new qualification
path uses the [upstream invocation protocol](https://github.com/bytecodealliance/wrpc):
a versioned interface and function header, argument frames and a closed
root, then result frames and a closed root. A pipe prefixes the complete
message with its length; IPC preserves message boundaries itself. This
is not a claim that a raw wRPC socket understands the pipe prefix. Browser native
messaging has its own JSON boundary. Keep versioned deterministic bytes
where identity, a digest or signature depends on them; an RPC adapter must
not decode a sealed envelope and construct a lookalike.

**Retirement test for D7.** Generate today's upstream Rust clients and
servers for projection sessions, settings and domain services. Exercise
both directions against real implementations, not just the codec. Compare
the native-only build, existing bridge and upstream toolchain on Windows
and Unix. Test owned and borrowed resources, close on drop, explicit close,
disconnect, async methods, cancellation, transport loss, interleaved values
and a blocked reader next to a live one. Include P6 and the browser binding.
A destructor that only frees a local ID fails the test. Track exceptions
by missing behavior and a failing test, not by preference.

**Release on the RPC binding (D13).** Keep the portable session world
unchanged. Generate a private operation equivalent to
`release: func(held: own<session>) -> result<_, failure>;` on the RPC side, sharing the exact
session resource identity. Give this extension its own binding version.
An owner close or component destructor takes the handle out of local
use and hands it to that binding. The provider checks scope and
generation, removes the live entry once and wakes its waiters. Releasing
the same handle again must never affect a successor. Do not equate a
lost reply with a successful close; retain binding-loss cleanup. Replace
this operation when upstream passes those checks. Neither crate has to
wait for that change.

**Done when** one transcript produces equivalent domain outcomes across
direct, Wasmtime, browser and applicable service bindings. Compare on-wire
bytes including framing, allocations, first-result latency, transfer rate
and backlog with and without simultaneous notices. Maintain independent
CBOR vectors. Remove custom `Wire` implementations, generated client and
dispatch templates, local async polling and transports wherever covered.
Remove the crates only when their last users, including value generation,
size checks, `Cross` conversions and lightweight builds, have replacements.
Preserve Chirograph's session adapter. Do not stack two RPC envelopes.

#### How the two crates were retired

**Replacement under D17 to D21.** Both packages are removed. The app host keeps direct
providers and the Wasmtime resource table. Guest builds still use the
portable world. Neither the RC nor an RPC transport is needed on either
path. The following is the actual division of work:

| Responsibility | Implementation |
| --- | --- |
| Records, variants, enums and aliases | Upstream `wit-bindgen-rust` and the [native filter](../../../crates/graphshell-endpoint/build/native.rs). [Crossings](../../../crates/graphshell-endpoint/build/cross.rs) only convert between independent generated Rust types. |
| Calls, response types, resource representations, value codecs and dispatch | `wit-bindgen-wrpc` 0.13.0-rc.3 in [projection](../../../crates/graphshell-endpoint/src/wit/client.rs) and [settings](../../../host/crates/system/settings-wit/src/rpc.rs). The build derives [private RPC views](../../../crates/graphshell-endpoint/build/rpc.rs) from the published WIT, without publishing another copy. |
| Direct native and component providers | The object-safe projection [Handler](../../../crates/graphshell-endpoint/src/wit/bindings.rs) and [settings provider](../../../host/crates/system/settings-wit/src/provider.rs) keep application policy. The generated async traits are not usable as the app host's boxed mutable providers. Each call reuses that policy. |
| Lifetime | The private `mere:script@0.1.0-lifecycle` binding adds acknowledged release. A per-binding random prefix scopes the issued, monotonic keys. Only a successfully opened session advances the counter. An absent key in this binding's issued interval proves a repeat; malformed, foreign and never-issued keys receive the same refusal. End the wait, close the gate and wake waiters before success. Refuse counter wrap. A lost reply is a disconnect, not confirmation. Drain this binding's remaining sessions on EOF or error. |
| OS delivery | [Bounded unary pipe and IPC](../../../crates/graphshell-endpoint/src/channel/mod.rs) survive only for qualification. Validate a single completed root before dispatch. A pending call can be interrupted by EOF. The generated service releases the provider lock between polls. One blocking channel serializes its calls; concurrent invocations at the handler are not multiplexing on one pipe. This adapter rejects nested paths. P6 requires a streaming transport. |
| Size without RPC | [Count](../../../crates/graphshell-endpoint/src/values/budget.rs) the supported shapes with checked arithmetic; fail closed on overflow. [Build-time validation](../../../crates/graphshell-endpoint/build/budget.rs) rejects unqualified shapes including flags and chars. Postcard's signed varint widths match signed LEB for these values, not their bytes. Only the generated wRPC codec writes wire values. |
| Independent comparison | [Frozen value oracle](../../../crates/graphshell-endpoint/tests/oracle/mod.rs) and its fixture under tests only. Run the [same properties](../../../crates/graphshell-endpoint/tests/oracle/suite.rs) against stable 0.12 and the RC, including mutated values. The [golden test](../../../crates/graphshell-endpoint/tests/golden.rs) checks upstream native declarations against the fixture. The [dispatch fixture](../../../crates/graphshell-endpoint/tests/dispatch.rs) uses real generated calls. There is no regeneration switch for the oracle. |

**Checks** from Graphshell's root:

- `cargo test --workspace --all-features --all-targets` includes both
  upstream lines, malformed calls, release, the 240 native samples and
  both view limits. Run `cargo check -p graphshell-endpoint --features values`
  separately to check the lean build.
- `cargo test --manifest-path host/Cargo.toml -p app-host -p settings-wit -p block-adapter -p block-host -p mod-host --features settings-wit/wrpc --tests`
  compares actual callers, gate decisions and component guests.
- `cargo run -p graphshell-endpoint --example coverage -- --smith 1000 crates/graphshell-endpoint/tests/wit crates/graphshell-endpoint/wit --compile`
  renders all interfaces and compiles the named inputs plus up to 500
  randomized interfaces with the upstream generator.
- [P7](../../../host/testing/guest-runtime-p7/README.md) runs the same
  guests on native and browser Pulley. Only its independent projection
  reference uses RPC. Turnstone removed both Cargo patch entries in
  `f1491f16`.

#### Admitted local carriers (D22)

The [test host](../../../host/testing/service-carrier/README.md) uses
Djinn's real local listener, peer facts, app admission and challenge.
Check an ungranted app and a refused channel before the successful
exchange. After Ostiary's `ChannelOpened`, both ends have one byte
stream. Compare two bindings of the same generated clients and servers:

| Binding | Unit of delivery | What happens to another call? |
| --- | --- | --- |
| Plain | One wRPC request through its root close, then the response. Repeat on the same connection. | A waiting call holds the connection. End it on loss. |
| Yamux, test only | One invocation per independently flow-controlled stream. wRPC paths belong to values **inside** the invocation. | Keep driving the connection and polling other calls. A stalled or reset stream does not end a sibling. |

The provider and its authority live for the binding, not the stream.
Recheck on use. Interrupt pending waits on release or lapse. On transport
loss clean up the whole binding and reject its keys on reconnect.
Cancellation stops the waiter; it does not roll back a committed operation.
A caller missing a release acknowledgement can retry on the same binding
without closing the successor.

**Still open for shipping RPC:** rerun against the released upstream line.
Select and qualify the actual application carrier, including real launch,
service/version negotiation and grant changes, end-to-end cancellation
and resource budgets under load. D22 tests a local app and provider in one
process with a disposable grant. It neither installs a resident nor
implements P3 or the product paths in P6. Keep D13's private release.
These are not reasons to retain the retired crates. The Chirograph CBOR
stream is unchanged.

**Upstream scope.** [wRPC #265](https://github.com/bytecodealliance/wrpc/issues/265)
tracks resource drop for Rust and Go. The [wire specification](https://github.com/bytecodealliance/wrpc/blob/main/SPEC.md#resources)
leaves resource bytes opaque. The [Rust handle](https://github.com/bytecodealliance/wrpc/blob/main/crates/core/src/value/resource.rs)
can be cloned. Dropping a local copy, returning a borrow or closing a
single call cannot safely trigger provider cleanup. A proposal for #265
is an explicit, awaitable release of an owned handle with a generated
provider hook. Agree on dispatch and old-peer behavior across languages;
exercise transfer, duplicate release and lost acknowledgement. Keep
authorization, generation checks and cleanup after loss with the provider.
This is a design question for upstream, not a feature of today's bindings.

### P6. Carry large sealed results safely

[WASI 0.3](https://wasi.dev/releases/wasi-p3) uses Component Model
streams and futures. Use the pattern of a byte stream and a separate
completion result, including in bindings whose implementation is native.
The proposed shape for a result that can be large is an inline sealed
value **or** a bounded byte stream with terminal `result<_, failure>`.
Version the affected world. Transport must preserve the exact sealed
bytes. Only the producer selects a negotiated payload under
[P6a](#p6a-self-contained-projection-vocabulary); the envelope stays v1. A logical
stream can use bounded native chunks where a binding lacks native streams;
advertise the supported binding rather than pretending a whole vector
streams. Existing range reads stay useful for actual random access.

- Negotiate the smaller permitted inline size. Configure and enforce
  separate per-chunk, total, concurrent, queued, retained and time bounds
  in explicit units. Charge staged bytes, not just guest linear memory.
  Check overflow and advertised length before reserving; enforce the
  actual limit incrementally even without a declared length.
- Drain data and completion concurrently. In particular,
  [upstream wRPC warns about serialized readers](https://github.com/bytecodealliance/wrpc#readme).
  Backpressure the producer. Stage privately in bounded memory or an
  authorized store. Preserve order and exact bytes. Publish atomically
  only after end of stream, successful completion, length, envelope and
  applicable digest/signature checks and a final live-grant check.
- Fail on early success with missing bytes, trailing bytes, invalid
  envelope, refusal after the final chunk, trap, timeout, cancellation,
  revoked grant or loss. Release reservations and discard private staging.
  Never apply a partial diff or advance the last acknowledged revision.
  Reuse the session's resume rules. A stream is not a new replay protocol.

**Qualification binding (D23).** The [private WIT](../../../crates/graphshell-endpoint/tests/streaming/wit/transfer.wit)
defines `keyframes.read` once. Its result is `tuple<stream<u8>, future<result<_, string>>>`.
The native binding uses generated wRPC. The same receiver component runs
on native Wasmtime and on [P7's browser host](2026-11-21_guest_runtime_plan.md#p7-a-guest-on-wasmtime-in-a-page-d9)
using the Component Model. It reads into a reusable buffer and appends
to private host staging. The guest cannot publish. Probe the stalled
receiver with another call on the same instance. Compare all paths
against the producer's sealed bytes, not a fresh serialization.
[Run the E3 comparison](../../../host/testing/service-carrier/README.md#large-graph-comparison).
The shipped world and inline ceiling are unchanged.

**Relay (D24).** A decoded projection can have its session rewritten;
an already sealed projection cannot. Supply the public name to `MereHost`
before asking for the snapshot. Resolve the live relay leg by that name.
Copy the response through a bounded buffer without opening or resealing
it. Check the opened name at the receiving host against the binding.
Comparing the digest alone would accept a valid answer for another session.

**Where local enforcement ends (D25).** Reuse per-call accounting,
deadlines, connection and queue limits, path depth, and the place to apply
a check. The [guard](../../../crates/graphshell-endpoint/tests/streaming/guard.rs)
uses the RC's `Invoke::invoke_with`, `Codec` and `Receive`. The upstream
frame decoder delivers fragments. Require a pending stream and a pending
completion. For exactly those two result paths, ask upstream to read the
lengths and result tag. Reject an excessive announcement before passing
the last prefix byte to the generated decoder. Commit the charge only
when it takes the input. This profile also requires paced writes: a ready
stream can become one encoded value.

Other operations can share this check **only with the same result shape
and framing restrictions**. A call's byte count cannot tell whether an
inner length denotes bytes, elements or a nested allocation. Walking WIT
types or tracking arbitrary fields, variants and list elements here would
recreate a codec. A general solution belongs in the upstream constructors
and generated bindings: propagate limits to nested decoders, check before
reserving, and account for aggregate allocation as well as individual
lengths. Keep the allocation control until those guarantees are testable.

**Opening a staged item (D26 and D27).** Use the
[cbor-core fork](https://github.com/mark-ik/cbor-core) for the
[wire reader](../../../crates/chirograph/src/wire.rs) and the
[typed payload](../../../crates/chirograph/src/envelope.rs). Both use
`serde::from_slice` with the default strict limits. Only an explicit
`DeserializeError::Value` establishes that the item was valid but the
type rejected it. Preserve the diagnostic for an unknown error and
reject the input as malformed.

Require one complete strict item, including skipped values. A malformed item
wins over a type error even after an early visitor return. Keep the
outer header map for its exact field, identity and digest checks. A
visitor may see unverified fields; only return a successfully checked
result. Keep framing and publication decisions outside the decoder.

This removes an intermediate tree, not the input or the typed result.
Do not infer a bound on user-defined allocations from a size hint.
Return to upstream when a release provides equivalent strictness,
borrowing and error classification and passes the same wire, envelope
and large-graph checks.

**Done when** transfers below, at and above the inline and total limits
behave as specified. Replay the large graph workload on the actual
native, guest, browser and relay paths, including a stalled reader,
concurrent small request, failing completion and last-byte corruption.
Check a stable memory bound and zero visibility on failure. Retire the
whole-value ceiling as a reason to reject an otherwise admissible large
projection, without raising the allowance for every ordinary call.

### P6a. Self-contained projection vocabulary

**In progress, 2027-01-01. D31–D38.** A graph with a hundred thousand links can
offer the same two commands on every link. Describe the two commands
once. Preserve which link was shown, which actions it actually offered
and which revision a person acted on. A client can inspect a new
endpoint without installing the endpoint's catalog.

Three identities must survive different events:

| Identity | Survives | Example |
| --- | --- | --- |
| Owner declaration, [C1b](2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once) | Compatible updates, a provider swap or reopening a saved surface | Qualified operation, semantic revision and versioned type references |
| Local table reference | Only decoding this sealed item | Action 0 in a profile, or a key slot in a binding. A diff defines its own numbers. |
| Current offer | Only this admitted showing and revision | Provider generation, session, instance, observed epoch/revision, eligible actions and fields |

An explicit semantic link on an advertised action identifies a declaration
to check. It never supplies authority, replaces the complete action or
requires resolving a package to open a frame. Unrecognized links stay
live-only, subject to the usual host and owner checks. Do not infer durable
meaning from an intent string, schema, menu position, display label or
matching table contents. An invalid local reference is a malformed
presentation, not an unfamiliar command.

#### Agreement and replay

Bind the agreed projection version to the admitted session at
[Open](../../../crates/chirograph/src/carrier.rs). Carry it into
discovery, the projection request, the producer's answer, resume and
client validation. Check what both ends actually accepted. A major-only
check, an echoed request or a rendering capability cannot prove support.
Without affirmative agreement on 1.4, use a mutually supported older
version or refuse. Reject a response outside the agreement before
mounting. A change of negotiated version needs fresh agreement and a
keyframe. Within 1.4 each message may independently use inline records
or tables, including an inline diff after a table-based keyframe.

Take the common supported version through every
[relay leg](../../../crates/graphshell-endpoint/src/relay_shared.rs)
before the producer builds the response. D24 still applies. For an older
leg the producer emits the existing payload. A relay that cannot obtain
the agreed version refuses; it cannot transcode a sealed response.
Retain envelope v1, its exact unsigned fields, digest domain, identity
checks and strict byte-error precedence. Specify a distinguishable payload
shape in [CDDL](../../../crates/chirograph/wire/projection.cddl), including
offline decoding; never retry a damaged new payload as an older one.
The [projection WIT](../../../crates/graphshell-endpoint/wit/world.wit) already
carries sealed bytes. Format selection is independent of inline versus
stream delivery under P6. Compact graphs can still require streaming.

**Done when:** direct, native carrier, component and mixed relay pairs
agree in both directions with supported older peers. Check 1.4 to 1.4,
older capture/replay, reconnect, stale bases, incompatible majors, false
agreement and version substitution. Preserve old vectors byte-for-byte;
add independent 1.4 inline and table vectors for keyframes and diffs.
Require the same sealed bytes at each hop of a run.

#### Tables and changes

**Logical records for the 1.4 specification.** Apply
disclosure, filtering and redaction before collecting any definitions.
Collect only what the disclosed records use. Keep local numbers scoped
to each keyframe or individual diff, even in a multi-diff reply.

| Record | Data and invariants |
| --- | --- |
| Action | The complete [advertisement](../../../crates/chirograph/src/lib.rs): intent, label, explanation, payload schema, optional form including ordered fields and choices, effect, icon and optional declaration reference. Share only exact matches, including the link. |
| Profile | Codec including parameters, required capability, role, bounds and ordered action references. Preserve action order and multiplicity. |
| Offer row | Profile reference, this item's accessible label, resource hash and byte size. Preserve fallback order. Inline rows carry the full description instead of table references. |
| Key slot | One presentation key and optional ordered offers. Distinguish a bound key without offers, an empty list and a key with offers but no current binding. Multiple instances can share a key. |
| Binding | Scene instance and key slot, preserving binding order. Never use a slot as a scene instance. |

Specify a deterministic traversal and size comparison. For example,
sort the union of keyframe keys by key bytes, visit their offers and
actions in order, number unique definitions by first use and retain
the ordered binding list. Compare complete encoded alternatives including
tags, tables and index widths. Use tables when smaller, inline otherwise.
Keep the key once in either 1.4 keyframe shape. Exercise exact ties and
integer-width transitions in shared vectors. An encoder's hash iteration
order, machine word size or available RAM must not change the bytes.

Keep [changes](../../../crates/chirograph/src/presentation.rs) addressed
by the original semantic keys and instances. Process operations in order.
Only the changed descriptions need a local vocabulary. A diff still
requires its scene base, never an earlier dictionary. Resolve references
to immutable definitions before comparing, retaining or applying offers.
Renumbering alone produces no changes. Changing one shared description
must not mutate unmentioned rows or historical revisions. Keep removals,
last-use resource invalidation, label updates and terminal status changes
atomic with the scene. Compute [resume selection](../../../crates/chirograph/src/resume.rs)
from the actual agreed representation.

**Done when:** compare expanded logical fields against the original for
shared, mixed, unique and empty lists. Include the same intent with a
different effect, form, choice, link, locale or order. Reject ambiguous
or unreachable definitions, dangling or overflowing references, duplicate
bindings, tombstoned targets and codec mismatches. Preserve label-only
changes, unchanged resources, and removal of the last resource user.
Reject a bad final change without advancing any part of the last good view.

#### Document readings and captures

Give [document readings](../../../crates/chirograph/src/document.rs)
their own negotiated/versioned representation with independent tests.
Share repeated part kinds and exact action sets; share role or edge
descriptions only when their evidence and disclosure match. Preserve
edition, occurrence paths, IDs, text, native identity, roles, selectors,
assets, order, roots and limitations. A scoped reading builds a fresh
table from its authorized parts. Remove all clues to unapproved siblings
and private labels, role evidence or selectors. Keep paging bounded.
Document action strings are not implicit declarations.

Leave [capture V1 and V2](../../../crates/chirograph/src/capture.rs)
and independently hashed cards and resources readable in isolation.
Keep their original byte contracts. Adapt at the boundary; never make an
old capture depend on a session dictionary or silently discard new
semantics on export. Do not intern arbitrary strings across disclosures.
Query pages already name columns once. Scenograph owns scene layout.

**Done when:** round-trip old and new readings, including wide and sparse
ones, reordered occurrences and scoped selections. Prove hidden values
absent from the entire output. Replay existing capture fixtures without
an installed provider and check projections from either generation against
representable capture fields. Refuse a lossy export explicitly.

#### Shared model from producer to client

Use one immutable logical model behind old payload adapters, 1.4,
direct calls and mounted views. Construct shared definitions at the
[producer](../../../host/crates/graphshell/graphshell-host/src/mere_host.rs),
not by first cloning every offer. Keep immutable data distinct from a
session's mutable eligibility and grants. Supply borrowed iteration,
lookup and explicit owned export where an API must outlive a mount.
Coordinate Rust callers of `PresentationManifest`, `PresentationOffer`,
`PresentationSemantics` and `AdvertisedAction` across both workspaces,
Turnstone native and web, and other consuming owners before removal.
Check stable ordering and logical equality independent of pointer identity.

Build the forward instance lookup from validated scene slots, not a
maximum untrusted ID. Keep it consistent with the reverse
[label index](../../../crates/graphshell-client/src/accepted_labels.rs).
Share unchanged definitions across staged updates without mutating the
last accepted state. Commit indexes, labels, resources and acknowledgement
together. Invalidate on replacement, tombstone, expiry or revocation;
preserve editable-text memory-only and purge rules.

[Accessible views](../../../crates/graphshell-client/src/lib.rs) should
borrow or share actions. Preserve fold names, hidden targets, local
actions, ordering and the accessible fallback when no codec is supported.
[Opening one form](../../../crates/graphshell-client/src/core.rs) needs a
targeted lookup, not the entire tree. A readable fallback is not proof
that the action can run. Submission still checks the complete current
advertisement, observed target and revision. Recheck live owner authority.

**Done when:** all shipping producers and mounts use shared definitions;
neither reading an item nor drafting its form expands the graph. Check
replacement, reorder, folds and local actions against the existing visible
tree, including accessible names. Count lookups and retained definitions
on growing scenes. One pass over a dense view cannot scan every binding
per visible item. Test a document displayed twice and a stale gesture
after a session change under [C1b](2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once).

#### Production, staging and verification budgets

Measure construction, candidate sizing, [sealing](../../../crates/chirograph/src/envelope.rs),
transfer, verification, mount, retention and release separately. Count
the exact canonical bytes or reuse a bounded encoder result; do not build
two complete candidate trees just to pick the smaller one. Reuse sizing
or sealed work for the identical version, session, disclosure, identity
and immutable content only. Compare with the established encoder for
each shape. Seek counting or writing support in the upstream codec
where needed. Do not add a parallel CBOR writer or change a WIT decoder
to account for a projection's heap.

The host owns one shared accounting limit across concurrent work.
Charge resident input, private staging, tables, nested values, indexes,
transient copies, retention and rollback state. Bound aggregate decoded
work and logical fan-out even when repeated references are cheap.
Check counts, products and additions before fallible reservation. Treat
a length hint as untrusted. Grow incrementally where the host cannot
justify a larger reservation. Track allocator requests and available
linear capacity separately; reusing free capacity is different from
growing Wasm memory. Reserve early only within configured headroom,
including other active calls. Measure constrained hosts and first use
separately from warm reuse. The bench's fixed reserve is not a default.

When the host already owns private immutable input, use a single backing
allocation only if it can verify each returned chunk against that exact
range, progress, total, completion and all P6 checks. A true incoming
stream still needs a bounded private destination. Keep D25's transport
guard and D26's strict reader. Staging, a valid digest and a decoded
value are each insufficient for publication. Recheck grant and session
at commit. Release reservations and private data on every failure.

**Done when:** run the [large graph comparison](../../../host/testing/service-carrier/README.md#large-graph-comparison)
on native direct and carrier paths, through a relay, compiled and Pulley
guests, and [Chromium P7](2026-11-21_guest_runtime_plan.md#p7-a-guest-on-wasmtime-in-a-page-d9).
Compare the same generated graph within each run at 1k, 10k and 100k.
Include unique-heavy and mixed actions, singleton updates and highly
shared tables. Report wire bytes, live and peak requested bytes, growth
calls and capacity, guest peak, phase timings, retained mount and release.
Require a smaller repeated graph and lower host peak without dropping
actions or raising the ordinary guest allowance. Test below, at and above
configured budgets, concurrent requests, forged counts, exhausted
headroom, late refusal, cancellation, corruption and revocation. Require
bounded refusal, zero partial visibility and a usable last accepted state
subject to revocation. A private verification run does not qualify a
shipping carrier, real app mount, accessibility pass or drawing.

### P7. Assemble, inspect and run

**Structural checks.** Replace duplicated export-name tables as proof
in `document-host/src/check.rs` and `mod-host/src/kind.rs`. Resolve the
world, validate the artifact and check actual imports, versions, functions
and resource types. For Wasmtime use [linker pre-instantiation](https://docs.wasmtime.dev/api/wasmtime/component/struct.Linker.html#method.instantiate_pre)
and the generated typed export checks. Keep a name hint for routing, the
platform matrix for support, and semantic checks for MIME claims, schema,
trust and grants. Inspection must not run a guest. A `describe` that needs
execution belongs to an explicitly admitted, limited run. An incompatible
artifact stays inspectable with an actionable reason.

**Composition.** [WAC](https://github.com/bytecodealliance/wac) can link a
fixed graph of components into one package where the trust and replacement
boundaries agree. It cannot select a user's live vault, move their grants
or retarget an active invocation. Incipit retains the editable application,
workspace, workflow, failure paths and the live binding generation. Retain
its ticket checks across stop, revision change, provider replacement and
late completion. A bundled provider and a dynamically bound provider must
obey the same role in the one runner. Do not fuse independently revoked
participants into one undifferentiated grant.

**Saved roles (D10).** Give a required operation its package, interface,
version and function. Reference an input or result schema or format where
the type alone leaves room for different meanings. Check these against
the resolved interface and the advertised domain contract. For example,
two `list<u8>` results with different graph formats are not substitutes.
Keep the selected provider, live grant and generation out of the role's
operation identity. Report what is missing for an older role with only
`version/input/output`; those strings cannot prove a match.

**Standard imports.** Reuse command, HTTP, clocks, random, filesystem,
I/O and socket interfaces where offered, with the host's actual grant.
Use the existing `wasi-host` and `guest-sandbox` paths. Share equivalent
linking and restriction code. Keep pure validation separate from interactive
execution. Replace custom `net.fetch` only where the adapter preserves
origin, redirect, credential, offline, size and time policy and response
meaning. Preserve the scoping policy even if the transport becomes
`wasi:http`. A standard import does not entitle a guest to the machine's
files, cookies, terminals, network or clocks.

**On the web.** Compare Turnstone's `web/applets/wasi.mjs` one import at
a time against restricted jco [Preview 2](https://bytecodealliance.github.io/jco/wasi/preview2-shim.html)
and [Preview 3](https://bytecodealliance.github.io/jco/wasi/preview3-shim.html)
implementations. Keep deterministic behavior and explicit refusals; remove
the matching emulation, not the sandbox. Keep browser workers, termination
and origin isolation. Genet owns web content's core Wasm and JavaScript
semantics. Graphshell owns an application's component graph and granted
WASI services, even when Genet displays its UI. A document loading Wasm
does not become an admitted application. Preserve the browser execution
paths already settled by guest-runtime D12 and wasm-components D3 to D9.

**Done when** the same application definition resolves in a branded and
a general host. Replace a provider without changing the workflow. Reject
the right shape with the wrong meaning before dispatch. Run
a standard command, HTTP handler and middleware and the portable app,
document, reader, settings, projection and authority roles under W6 to
W10. Replace stringified known actions and event payloads with typed
operations. Keep schema identity and checked values for open vocabularies,
validated node tables for recursive documents and exact bytes for source
material. Test a correctly named but mistyped export, unauthorized import,
stale result, changed artifact, consent refusal and unsupported platform.
The same rejected case must stay rejected through every adapter.

### P8. Qualify the stack, not just the runtime

For [P6a](#p6a-self-contained-projection-vocabulary), inventory producers,
readers, stored values and host adapters for these owners. Include the
headless contract workspace and `host/` separately. Check native and
packaged-web Turnstone with two showings of a document, a changed
provider and a restored command. Check owner review and the correlated
result under [common authoring](2026-12-29_common_authoring_plan.md#from-a-command-to-an-owner-result).
Exercise a host that knows only the live offer. Do not require a new
catalog deployment to inspect an older or unfamiliar endpoint.

The inventory below assigns the work to the implementation that owns it.
These are service boundaries to account for, not assertions that the
corresponding WIT packages or product ports exist today.

| Owner and consumers | Candidate substitution and what remains local | Acceptance in the product |
| --- | --- | --- |
| Graphshell, Cambium, Scenograph, Netrender, Emblem and Seiche | Bind settings, commands, projection and scene producers. Keep scene traversal, layout, icon decoding, physics loops, caches and the shared wgpu device with their implementations. | Rebind a producer in a running host. Keep retained views, device ownership, frame budget, accessible controls and input routing. |
| Genet, Inker, Errand and Turnstone | Supply swappable document readers, parsers, block adapters, viewers and explicitly granted fetch services. Keep URL routing, non-HTTP protocol behavior, page isolation, DOM, JS engines and paint native to the engine. | One document target survives changing reader. Test unavailable network, navigation, cross-origin denial and detach. A page script cannot acquire app imports. |
| Mere, Eidetic, Knot and the resident | Separate query, subscription, bounded read, change check, history, authoring proposal and reservoir services. Keep indexes, transaction callbacks, witnesses, graph ownership, undo and causal validation local. | The same authorized change through embedded and resident owners yields the same revision and history. Reject stale base, unauthorized graph and replay. Test offline draft and recovery. |
| Dramatis, Gemot, Eidetic's Servitor and Armillary | Bind custody facets and participation services. Keep keys, identity, grants, membership, governance, process supervision and revocation in their respective owners. | Switching the serving process preserves the participant and cannot broaden a capability. A stale binding cannot sign or publish. |
| Murm and Retinue | Offer delivery, route and station services. Keep carrier negotiation, peer authentication, store and forward, radio hardware and timing with their owners. The optional OCapN gateway remains a distinct remote protocol decision. | A transport change preserves the admitted subject and bounded delivery outcome. A local handle cannot be replayed as a peer credential. |
| Distillery and its callers | Bind an admitted job, progress, cancellation and result. Keep board leases, placement, model residency, inference kernels and scheduling local to the worker. | The same job description works with a local and a separately admitted provider. Cancellation joins work and returns the reservation. Interface compatibility alone never permits off-device execution. |
| Isocosm, Cosmograph, Mesocosm, Eponym and Cleromancy | Bind campaign and consultation authorities, document and projection services and replaceable tools. Keep world state, simulation, motion, deterministic step and rendering loops inside their engines. | Check the campaign and consultation guests against their actual worlds. Swapping the view cannot change the authoritative record or simulation. |
| Woodshed, Hocket, Redshank and Ringdown | Bind project, analysis, annotation, arrangement, recording control and device services where replaceable. Keep sample buffers, realtime callbacks and device deadlines local. | Substitute a tool on the same project. Check edit conflict, refusal and cancellation. Prove the audio callback did not acquire a guest call, allocator or blocking channel. |

Keep data packs, scripted policies and native libraries where these are the
intended extension forms. Self-contained portable first-party features build
and run as `.wasm` components by default (with host-verified `.cwasm` AOT
caches on desktop, minimal floor worlds for cross-app mounting, native WIT
`Handler` providers beside in-process truth, and direct WIT provider linking
permitted on JIT-less native builds under D28 and D29; see
[portable application components](../technical_architecture/2026-12-31_portable_application_components.md)).
Exposing a service does not require compiling core engines, device drivers or
beside-truth adapters into components. The web and native host must use the
**same original artifact** for a portable role. Test target-specific roles as
declared rather than relabeling them portable.

**Done when** each named consumer has a checked contract or a recorded
reason the call is internal, a shipping binding, a replacement test and
a deliberate failure. Exercise authorized success, refusal, failure and
cancellation, with explicit visible diagnostics for unsupported hosts.
Run the host suites and product journeys from W10, including real browser
execution and native headed integration where visible. A Rust unit test
cannot close a browser, radio, audio or device row.

## Retirement ledger

A deletion is earned when the replacement is in every shipping caller
and the old path can be removed while the positive and deliberately
broken controls still give their expected results. Check dependency and
feature graphs as well as text. Generated code replacing a hand-maintained
copy counts as less maintenance, not as eliminating the underlying work.

| Target | Disposition | Gate |
| --- | --- | --- |
| Repeated descriptions in new payloads; owned copies per target; full scans and building the entire accessibility tree to open one form | Replace with P6a size selection, shared immutable definitions, indexed lookups and scoped action resolution. Keep old bytes for older peers and independent captures. | P6a, P8; field parity, accessible fallbacks and stale checks across all consumers. |
| Duplicate local staging of already private identical input and redundant serialization for sizing | Remove only when exact range checks or identical encoder work replace them. Keep private receipt of incoming streams and final verification. | P6, P6a; byte vectors, memory accounting and negative controls. |
| Copies of unrelated worlds, whole-file build scripts, duplicate public shape definitions | Delete where owner packages and generated bindings supply them. | P1, P2; clean builds and changed-type control. |
| First-party `app-connect/v1` | Retire at the coordinated client and resident cutover. | P3, P4; refuse both stale pairs, recover after update or restart, preserve verified data and grants. |
| Export-name lists as contract checks, repeated ABI glue for known schemas | Replace with structural validation and generated types. Keep user-facing diagnostics and domain checks. | P1, P7; same name, wrong type fails before execution. |
| Ostiary's custody operation inventory, resident special cases and mismatched-answer helpers | Remove from the generic path. Move the policy and consent vocabulary to Dramatis. | P3, P4; live lapse during watch and permission parity for each operation. |
| Work/result polling to dispatch an offered projection | Replace the handwritten exchange, keep offer lifecycle and the projection protocol. | P3 to P5; provider reconnect, stale completion and lost viewer. |
| `blob.call`, `log.call` and `mere.reservoir.ensure` as intents, invented targets and answer-only snapshots | Delete after service cutover. Keep genuine view intents, history, ledger views and verification. | P4; the operations work with presentation unavailable. |
| `script-witgen` | Retired. Upstream generates the native declarations and RPC bindings. | [P5](#how-the-two-crates-were-retired); structural conversions remain. |
| `script-wire` | Retired. Test-only oracle, native byte budgets and qualification transports have separate owners. | [P5](#how-the-two-crates-were-retired); P6 still governs large values. |
| Handwritten standard imports and duplicated sandbox plumbing | Retire only equivalent parts. Keep the capability and isolation policy. | P7; deterministic and denied profiles, both host families. |
| Chirograph, Incipit, OS admission, custody, scheduling, domain semantics, real-time and shared-device paths | Retain. They solve different problems from a component ABI. | P3 to P8; host and domain invariants survive every binding. |

## Findings

**2027-01-01, P6a.** [Chirograph](../../../crates/chirograph/src/vocabulary.rs)
builds a message-local action and profile table. Equal descriptions
include the optional qualified operation. The uses list follows offer
order. The canonical size comparison includes tags and integer widths;
inline wins ties. [Keyframes](../../../crates/chirograph/src/vocabulary/frames.rs)
sort the union of keys; [diffs](../../../crates/chirograph/src/vocabulary/changes.rs)
preserve edit order. [Document readings](../../../crates/chirograph/src/document/wire.rs)
choose their own format. Captures refuse a linked export they cannot
represent. Cards and the envelope digest domain are unchanged.

[Session agreement](../../../crates/chirograph/src/carrier.rs) clamps
the producer's descriptor before use. MereHost builds a shared action
list per address kind and minor. [Shared offers](../../../crates/chirograph/src/shared.rs)
retain the original owned construction interface. The client uses
[forward and reverse indexes](../../../crates/graphshell-client/src/accepted_labels.rs)
and shares the selected list into accessible views. An action can work
live without a catalog. Saving checks the complete advertisement,
witness and admitted provider against C1b, never a table position.

**2027-01-01, resident agreement (D32).** The
[app broker](../../../host/crates/graphshell/graphshell-door/src/projection.rs)
offers 1.3. Its returned descriptor is the source for requests, not the
owner's unbound catalog. Resident card producers build the agreed minor,
including for a 1.0 peer. A resume cursor carries position, not protocol:
the [session](../../../host/crates/graphshell/graphshell-host/src/session_loop.rs)
supplies the agreement separately to `resume_at`. This also works before
the first snapshot. A shared observation may serve different minors to
different peers. Validate the session and minor of each emitted keyframe
and diff before sealing. Reject a mismatch rather than relabeling it.
See [resident tests](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md#2027-01-01-resident-agreement).

[Host accounting](../../../crates/chirograph/src/budget.rs) charges
private input, checked dense tables and expansion separately from
allocator observations. A lease follows a staged value; a rejected open
returns its reservation. P7 checks exact immutable ranges instead of
building another staging buffer. The admitted stream still stages into
private storage. These are application limits, not a hard ceiling on
every nested Serde allocation or process memory. Hosts must include
their retained view and pending work. Candidate sizing counts dense
arrays in batches with cbor-core. Final sealing still materializes a
generic value tree. A bounded definite-length writer belongs in the
codec, not a second implementation here.

- **2027-01-01, D31–D38.** [Projection 1.3](../../../crates/chirograph/src/lib.rs)
  and [envelope v1](../../../crates/chirograph/src/envelope.rs) have
  different versions. [MereHost](../../../host/crates/graphshell/graphshell-host/src/mere_host.rs)
  previously checked only the major on request, as did client diff handling.
  Joining relay minors by itself does not establish end-to-end support.
  The encoder materializes a CBOR value, and the default
  [wire size callbacks](../../../crates/chirograph/src/resume.rs) seal
  the values they size. Strict direct decoding did not remove these costs.
- **2027-01-01.** [Local P6a comparisons](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md#2027-01-01-projection-vocabulary-and-host-costs)
  found repeated action descriptions, vector slack and duplicate staging
  in the E3 fixture. Tightening vectors alone can increase Wasm growth
  calls. Unique actions and one-change diffs can be smaller inline. The
  [current tree](../../../crates/graphshell-client/src/lib.rs) looks up
  offers by scanning bindings for each item, then clones the semantics.
  This is additional to P7 verification. The full graph experiment used
  whole profiles; individual action references were tested on updates.
  Neither experiment implemented a negotiated protocol.

- **2026-12-31, D26.** The [slice reader](https://github.com/mark-ik/cbor-core/blob/main/src/ext/serde/slice.rs)
  already distinguished structural errors from visitor errors. Converting
  the result to `SerdeError` discarded that distinction. Keeping it at
  both entry points removes the need for a separate classified method.
  Callers that need a message can still convert the error.

- **2026-12-30, D26 and D27.** A type can reject a prefix before
  a later byte violates canonical encoding. The [fork's classified
  reader](https://github.com/mark-ik/cbor-core/blob/main/src/ext/serde/slice.rs)
  finishes validating without building a tree or invoking the visitor
  again. [Envelope tests](../../../crates/chirograph/src/envelope_tests.rs)
  distinguish noncanonical, malformed and wrong-type payloads under an
  honest digest. [Wire tests](../../../crates/chirograph/src/wire_tests.rs)
  keep a rejected sealed payload a value error in a well-formed carrier
  and recover the next item in a sequence. Dynamic values now reject
  arbitrary CBOR simple values rather than returning their numbers.
  The [large graph comparison](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md#2026-12-30-direct-chirograph-reads)
  showed much less host memory growth on first publication. The source,
  private staging and the typed snapshot still coexist. The guest used
  the same memory as before.

- **2026-12-30, D23 and D24.** The [E3 producer](../../../host/testing/service-carrier/examples/e3-keyframe.rs)
  and [two admitted relay legs](../../../host/testing/service-carrier/tests/bridge.rs)
  preserve sealed bytes through the live session mapping. A valid graph
  under a different public session failed. On native and P7 the
  [receiver](../../../host/testing/guest-runtime-p7/transfer-guest/src/lib.rs)
  stayed at the same guest memory peak across graph sizes. A second call
  completed on the stalled instance. [Host staging](../../../host/testing/guest-runtime-p7/shared/transfer.rs)
  and especially first verification scaled with graph size. The browser's
  linear memory grew mainly *after* staging. A repeated publication
  reused that capacity. Before D26 the reader built a generic CBOR
  tree alongside the typed graph. A wire ceiling is not a bound on
  that working set. Qualifying the transfer does not clear the
  production host-memory gate.
- **2026-12-30, D25.** The [prefix-only control](../../../crates/graphshell-endpoint/tests/streaming/allocation.rs)
  made the RC reserve space before any payload arrived. The lower
  byte-vector decoder can reject the same claim without growing its
  buffer. The generated stream uses the default. The local guard rejects
  the completing prefix fragment on both async paths without modifying
  wRPC. A general allocation policy remains an upstream requirement.
  [Results and negative controls](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md#2026-12-30-large-graph-transfer).

- **2026-12-30, D22 and D23.** A successful large response did not
  guarantee clean teardown. [The Yamux driver](../../../host/testing/service-carrier/tests/mux.rs)
  could drop its socket after sending the connection close while the
  peer still had a control write. Keep the read half through peer EOF.
  The crossing-write test forces that ordering. Keep the distinct reset
  and transport-error checks.
- **2026-12-29, D22.** Both admitted paths matched the projection and
  settings transcripts on Windows and Linux. The extra framing on Yamux
  allowed a settings read during both a quiet notice wait and a blocked
  large response. A negative control exposed an invocation reset ending
  the whole connection. Handle Yamux's `WriteZero` on that stream and
  continue driving the connection. Connection errors still end the binding.
  [Measurements and controls](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md).
- **2026-12-29, D8.** RC.3 coalesced an always-ready producer's entire
  keyframe into one value. Pacing controlled production under backpressure.
  The streamed result remained private on cancellation, late refusal,
  length failure, corruption and lapse. These are native test bindings;
  [P7](2026-11-21_guest_runtime_plan.md#p7-a-guest-on-wasmtime-in-a-page-d9)
  separately runs actual async components, not this RPC or stream.

- **2026-12-29, dependency check.** Counting distinct package names
  including the caller with `cargo tree -e normal`: endpoint values 8,
  value-size 12, direct `wit,value-cross` 35, RPC qualification 80.
  Settings alone 2, direct `provider,cross` 4, RPC qualification 59.
  Normal and build dependency trees for the app, block adapter, viewer,
  projection guest features and settings guest features excluded wRPC.
  This is not a binary size or hot-path timing comparison.
- **2026-12-29, replacement.** The upstream coverage run rendered all
  17 `mere:script` interfaces and both test interfaces, plus 1,722
  generated interfaces from 999 packages. All 519 selected interfaces
  compiled. Each upstream line passed three 20,000-case properties
  against the frozen oracle. The RC also round-tripped 240 native
  samples. Signed and unsigned width transitions and both view types at
  1 MiB minus one, exactly 1 MiB and 1 MiB plus one matched.
- **2026-12-29, actual invocation.** For the fixture's `discover(none)`
  the private RC binding spent 62 request and 63 response bytes before
  the pipe's two four-byte lengths. The answer matched the direct
  provider. Compare 19 and 253 for the Chirograph exchange and 10 and 59
  before framing for the retired local protocol below. Do not generalize
  these one-offer numbers to large envelopes.
- **2026-12-29, native and component controls.** Windows and Linux (Ubuntu
  on WSL) exercised the generated projection and settings paths, including
  transferred IPC, nested relay, loss during a quiet wait, malformed
  release, duplicate release and a missing reply. The Windows app-host
  and owner suites exercised Wasmtime. The P7 reference independently
  wrote all 22 outcomes. At retirement the browser and native P7 hosts
  failed on stale imports and signatures. The subsequent P7 restoration
  above addresses that separate failure.

- **2026-12-29, D16.** Before the cut, 19 of 19 real interfaces
  rendered but the compile check failed on `fetch`: polling moved its
  owned request. Adapters now borrow async arguments across polls.
  Dispatch checks the full request before invoking the handler, including
  a resource drop. The conformance test repolls a string request and
  checks that trailing bytes cause neither a poll nor a release.
  After the cut all 19 real interfaces and 1,722 interfaces from 999
  generated packages rendered. The 19 plus the first 500 generated
  interfaces compiled together. The checked-in suite passed ten
  conformance tests against 0.12 (including three 20,000-case property
  tests), five transport tests including endpoint transfer, and the
  unblessed golden comparison. The same ten conformance tests passed
  against the RC in a separate build.
- **2026-12-29, source accounting.** Relative to `397592d42`,
  `script-witgen/src` fell from 683 lines to 517. The last 153 lines of
  `lib.rs` cover call shapes, resource methods, handlers, dispatch and
  client calls. `cross.rs` (70 lines) bridges native and guest types.
  `script-wire/src` has 356 lines for values, 138 for pipe and IPC,
  22 for polling and 19 for the crate root and transport traits.
  These are responsibilities, not a net savings estimate. Replacing
  call generation leaves the provider interfaces and the off-RPC uses.
- **2026-12-29, RC values.** A local Windows comparison used
  [wit-bindgen-wrpc 0.13.0-rc.3](https://docs.rs/crate/wit-bindgen-wrpc/0.13.0-rc.3)
  and `wrpc_core::pack` and `unpack`. All 240 native samples from the six
  interfaces encoded to identical bytes and round-tripped. Both block
  and viewer `ViewResult` matched at 1 MiB minus one, exactly 1 MiB and
  1 MiB plus one. Upstream rejected incomplete and trailing values.
  Packing still materializes the payload; this is not a counting API.
  The RC bindings for these interfaces and the services also compiled
  for `wasm32-wasip2`. That was a compile check, not a browser run.
- **2026-12-29, Windows package counts.** In one Cargo resolution, adding
  RC bindings to the endpoint's conversion and crossing features changes
  the normal package name/version count from 31 to 70 (55 to 84 with
  build edges). Settings goes from 4 to 54 (35 to 64). For `values`
  alone it would be 8 to 51 (31 to 60). This excludes the measuring
  crate, includes proc macros and does not measure runtime size. Keep
  the RPC dependency off the direct paths per D15.
- **2026-12-29, RC transport.** On Windows, 13 projection operations
  and two settings operations bound with generated clients and handlers.
  Matched the local pipe on all 22 projection and 16 settings outcomes
  and 16 settings gate checks, using in-memory duplex streams and again
  using a fresh local named pipe per invocation within one process.
  The private D13 release worked and reporting success without closing
  failed the control. The direct adapters used `Cross` in place of the
  old encode-then-decode bridge, plus conversions between `Vec<u8>`
  and `Bytes` and explicit resource handling. They still used the real
  `WitServer`, `SettingsServer` and their local checks. The test did
  not replace the serializable `ipc-channel` endpoint or run Djinn.
- **2026-12-29, stable versus RC.** [0.12](https://docs.rs/crate/wit-bindgen-wrpc/0.12.0)
  and the RC both matched all 38 outcomes on paired Windows named
  pipes, one per direction per invocation, using the same structural
  conversions. With one duplex pipe using Tokio split halves, stable
  settings passed but the projection run timed out after 60 seconds.
  A repeat traced invocation 19: the private `release` handler had
  finished and its empty reply had not completed the call. Changing
  only that private operation to return a Boolean and checking the
  acknowledgement let all 22 outcomes pass. A deliberately false
  success still failed the provider-close assertion. This is an
  observation about these bindings and this transport, not all pipes.
- **2026-12-29, negative controls on both bindings.** A settings
  snapshot reference of 1,048,577 bytes reached the generated provider
  despite the local service's 1,048,576-byte frame limit. The upstream
  binding was not configured with our limit. Dropping a pending notice
  call left the provider wait live after 200 ms and a successful sibling
  call. Explicit release ended the wait; the cancelled call could not
  receive the reply. Require a bounded channel and an invocation
  cancellation path separate from releasing the whole session.

- **2026-12-29, native binding split.** `crates/graphshell-endpoint/build/native.rs`
  uses `wit-bindgen-rust` 0.64.1 for the six interface modules and for
  `host/crates/system/settings-wit`. The two callers import only their own
  interfaces into a private resolver. The upstream output includes a
  component description and unsafe enum lifting even without service
  functions. Select whole Rust data items and trait implementations
  with `syn`. Both included modules forbid unsafe code. The public WIT
  package and its worlds are unchanged.
- **2026-12-29, format and cost.** All 144 endpoint declarations and
  aliases and the 24 settings declarations come from upstream. The
  endpoint comparison matched all 240 JSON samples against the previous
  declarations, covering each record and each enum and variant case.
  `tests/native_values.rs` protects camel-case fields,
  kebab-case names and tagged variants, including the `too-large` refusal.
  In the Windows resolve `values` went from 32 normal packages to 8,
  and from 49 to 31 including build edges. Plain settings takes 2 and
  32 respectively. Domain conversions alone take 31 and 54 at the
  endpoint. The full `wit` path still takes 32 and now 56: moving
  generation upstream saves maintenance, not build work in every mode.
- **2026-12-29, binding compatibility.** Repeated the 0.13.0-rc.3
  comparison after changing native declarations. All 22 projection
  and 16 settings outcomes and 16 gate checks still matched. Two live
  sessions still required explicit release. Suppressing cleanup failed
  the control. This exercises the private binding from D13 and the
  existing codec, not a production switch to wRPC.
- **2026-12-29, contract drift.** The 13 worlds in
  `crates/graphshell-endpoint/wit/world.wit` share `mere:script@0.1.0`.
  Compare `turnstone/tests/fixtures/mod-projects/starter/wit/world.wit`
  and `isocosm/crates/campaign-records/authority-guest/wit/world.wit`.
  Both differ in projections; the starter also differs in session calls
  (including mounts and async wait) and lacks the change-check additions.
  Neither difference alone demonstrates a broken consumer.
- **2026-12-29, exact copy sites.** Seven build scripts copy the whole
  file from `DEP_GRAPHSHELL_ENDPOINT_WIT` for one world each: Cleromancy
  (base authority), Turnstone (causal), Isocosm campaign records, Retinue
  Signalman records, Woodshed and Graphshell community-list (checking),
  plus Woodshed notation (block guest). Separately, app-host,
  authority-host, block-host, document-host, guest-sandbox and mod-host
  call `guest_build::materialize_wit`. Retire the whole-file step at all
  these sites. `settings-wit/build.rs` reads that source to generate
  bindings rather than copying it, so change its input, not its purpose.
- **2026-12-29, authoring.** The separate
  [authoring package](2026-12-29_common_authoring_plan.md) adds five
  roles outside the 13: text, bytes, tree, statements and arrangement.
  Qualify them under P7 and P8 with their owners. Invocation-local
  handles and relative coordinates separate the host contract from the
  native rules in Eidetic. The bindings alone do not qualify each product.
- **2026-12-29, before D14.** `crates/graphshell-endpoint/Cargo.toml`
  made `wit` depend on `values`, not on Wasmtime. The
  `src/wit/server.rs` bounds even direct handler results through `capped`;
  `script-wire/src/value.rs::size` encodes into a fresh vector.
  `host/crates/system/settings-wit/src/convert.rs` maps between parallel
  shapes. On Windows, `projection`, `values`, `wit` and `wit-ipc` resolved
  respectively to 30, 32, 32 and 54 distinct normal package versions
  including the root (34, 49, 49 and 71 with build dependencies).
  `wit` over `values` was free in this sense only.
- **2026-12-29, same-call comparison.** With `src/wit/testkit.rs`'s
  `FixtureEndpoint` on Windows, discovery took 5 allocation or reallocation
  requests directly, 5 including conversion to the generated descriptor,
  10 via `WitServer`'s checked handler and 22 via the in-memory generated
  client and dispatcher. Two mounts took 3, 5 and 13 on direct, handler
  and dispatcher paths. The converted values were equal. This isolates
  extra work in the current adapters, not a cost inherent to WIT or a
  timing result.
- **2026-12-29, discovery bytes.** `stdio::serve_basic` with request ID 1
  used 19 request and 253 response bytes. The generated local
  `discover(none)` used 10 and 59 for the same descriptor, plus 4 bytes
  each way on `script-wire`'s pipe. These were the CBOR and former local
  bridge representations, not upstream wRPC frames or a general ratio.
- **2026-12-29, same sealed keyframe.** For the fixture's empty scene the
  Chirograph reply was 534 bytes and the generated reply 510 before pipe
  framing. Both contained the identical 507-byte sealed envelope. Changing
  the last byte failed verification. The difference in the replies was
  24 bytes, not a proportional reduction in the cost of a large scene.
- **2026-12-29, upstream codec.** `wit-bindgen-wrpc` 0.12.0 generated
  bindings for the actual `projection-relay` world. Its decoder and
  encoder reproduced the current dispatcher's 59-byte discovery result
  byte for byte, and the local client read that result. This is evidence
  for replacing a codec, not for invocation-level interoperability.
  The generated provider has three functions on `Handler` and ten
  methods on `HandlerSession`, with no provider callback for dropping a
  session. The current local `drop_session` reaches the provider. Keep
  that behavior behind an adapter or upstream fix until P5 passes;
  transport teardown alone cannot release just one of two live sessions.
- **2026-12-29, generated calls on Windows.** Against Graphshell
  `3c1ddfb89`, `wit-bindgen-wrpc` 0.12.0 and 0.13.0-rc.3 each matched
  all 22 outcomes of `graphshell-endpoint/src/wit/testkit.rs` over
  upstream in-memory framing versus the local pipe. These include local
  checks, not 22 network round trips. A private copy of `projection-relay`
  changed the package version and added `release: func(held: own<session>) -> result<_, failure>;`.
  With two sessions open, dropping a Rust copy left both usable. Explicit
  release woke a pending wait with a refusal, rejected stale use and left
  the sibling usable. Repeating release caused no extra provider close.
  Suppressing provider cleanup while returning success failed the RC
  assertion: zero closes instead of one. This exercises the existing
  provider, not an upstream destructor.
- **2026-12-29, settings.** The RC with the unchanged `settings-provider`
  and a client importing that interface matched all 16 outcomes, all 16
  gate checks and the final revision (6) in `settings-wit/src/testkit.rs`.
  Both comparisons used the existing `Wire` codec to convert between
  generated types and kept local validation. Neither qualifies the OS
  channel, component or browser path, stream limits or production cost.
- **2026-12-29, type reuse.** Pointing the RC's `with` option for
  `mere:script/projections@0.1.0` at the existing native module failed
  compilation: e.g. `&ProjectionAsk` lacks upstream `Encode` and `Failure`
  lacks `Decode`. Simply deriving Serde on upstream types changed
  `{"tag":"too-large","val":1048577}` to `{"TooLarge":1048577}`. This
  is a shape difference, not evidence a particular saved file broke.
- **2026-12-29, cost of adding the RC.** In the comparison's Windows
  resolve, the union of normal package name/version sets from `cargo tree`
  for `graphshell-endpoint` (`wit-testkit`) and `wit-bindgen-wrpc` grew
  from 32 to 71 including Tokio. Settings (`testkit`) went from 35 to 74.
  Including build edges, 49 to 78 and 52 to 81 respectively. These count
  both implementations together. They are neither a replacement build nor
  a binary size or timing result.
- **2026-12-29, local generator.** `crates/script-witgen/src/lib.rs`
  rejects streams, futures, maps and fixed-length lists; it drives async
  handlers with `block_on`. The Windows comparison in capability-door's
  2026-10-31 C0 findings reported a larger dependency set and missing
  resource-drop notification for the upstream candidate. That is a
  historical constraint to retest, not a result for today's upstream.
- **2026-12-29, admission.** `armillary/crates/ostiary/src/wire.rs` already
  parameterizes `AppMessage<Request, Call>`. Its declaration still names
  37 custody operations. See `declaration/operation.rs`, Dramatis's
  `crates/castellan-client/src/custody_client.rs`, the resident's
  `src/door/app_broker.rs` and
  `knot-editor/crates/knot-editor/src/bin/knot_sync_host.rs`. Making the
  message enum generic did not remove the special handling of `WatchLock`.
- **2026-12-29, limits.** `armillary/crates/ostiary/src/frame.rs` limits
  app messages to 256 MiB and browser native messages to 1 MiB.
  `crates/graphshell-endpoint/src/wit/mod.rs` permits 1 MiB per value
  and 4096 more bytes per frame. Engine-split D227 reports a roughly
  118 MB keyframe at 100k nodes. These are different constraints. The
  change-check and validator budgets are independent again.
- **2026-12-29, runner.** `host/crates/incipit/src/application.rs` checks
  a role's version, input and output names, and a returned payload's kind.
  Its ticket identifies application, revision, invocation, step, role and
  generation. The first check describes compatibility incompletely; the
  second concern, whether the reply is still wanted, survives typed calls.

## Progress

- **2026-12-29:** D9 to D13 settle joint releases, saved roles, the
  first-party door cutover, offline bundles and private resource release.
  Generated calls compared on projection and settings fixtures. At that point both
  crates were still in use.
- **2026-12-29:** Fourth commitment adopted. Service boundaries and
  retirement conditions specified. Implementation status remains with the
  named plans and consumers.
- **2026-12-29:** D14 and D15 separate native generation and opt-in
  adapters. Endpoint and settings use upstream data bindings. Block,
  viewer, projection, settings and Woodshed notation callers select their
  adapters explicitly. RPC, guest conversions and byte budgets remain
  separate retirement gates.
- **2026-12-29:** D16 retired the standalone generator. The
  conformance fixture and coverage tool consume upstream data and
  production adapters. The RPC comparison is evidence for replacing
  the call and codec paths, not a production transport switch.
- **2026-12-29:** D17 to D21 retired both crates. Upstream now supplies
  the qualification bindings for projection and settings. Direct and
  component builds stay independent. P5 production transport and P6
  large-value work remain open.
- **2026-12-29:** D22 compared plain and Yamux on the admitted local
  stream, including P6's test transfer and failure paths. P7 of the
  guest runtime plan runs the current async guests in Chromium again.
- **2026-12-30:** D23 to D25 qualified the E3 corpus on admitted native
  calls, a relay and the same component on native and P7 Chromium. P6
  remains open for bounded host materialization, production negotiation,
  deployment limits and the shipping world. The RC and Yamux remain
  opt-in tests.
- **2026-12-30:** D26 and D27 moved typed envelope and wire decoding
  to the strict slice reader. Neither the deterministic encoder nor
  item framing changed. P6 still needs production budgets for input,
  staging and the typed result, plus negotiation and a shipping world.
- **2026-12-31:** D26 moved both Chirograph readers to the default
  typed API in [cbor-core PR #18](https://github.com/mrothNET/cbor-core/pull/18).
  This adopts the fork's API, not a published upstream release.
- **2027-01-01:** D31–D38 and P6a record the vocabulary, compatibility
  and host budget decisions. Product migration and qualification remain
  open. Guest-runtime P7 is the browser test host, distinct from this
  plan's P7 application assembly.
- **2027-01-01:** P6a adds negotiated 1.4 frames and diffs, independent
  document tables, shared mounted actions, targeted lookup and phase
  measurements. The carrier remains a qualification target. See the
  [comparison](../../archive_docs/receipts/2026-12-29_stack_components_plan_receipts.md#2027-01-01-p6a-implementation).
