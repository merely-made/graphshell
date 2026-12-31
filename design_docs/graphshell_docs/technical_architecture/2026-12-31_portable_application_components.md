# Portable application components

**Status (2026-12-31):** architectural note carrying out
[stack-components D28 to D30](../implementation_strategy/2026-12-29_stack_components_plan.md#decisions)
and `mere/design_docs/doctrine.md` (`mere:stack.3`). On endpoints, sessions,
carriers and relays, [the hosting contract](2026-12-06_hosting_contract.md)
governs.

## 1. Every application is a native host core and a portable component suite

Each family product (`Turnstone`, `Knot`, `Woodshed`, `Cleromancy`, `Isocosm`)
divides along one physical line:

- **Native host core (local to the binary):** the shared `wgpu`, Cambium and
  Scenograph shell, Dramatis custody, Murm and Retinue carriers, `Mere` and
  `Muniment` indexed storage, plus medium-specific engines that hold raw
  hardware threads, OS handles or zero-copy arenas (`Hocket` and `Wavicle`
  real-time audio and MIDI in Woodshed, `Cosmograph`'s simulation tick in
  Isocosm, `Genet` page and GPU processes in Turnstone, `Sprigging`
  virtualized text layout in Knot).
- **Portable WIT component suite (travels across products and peers):** domain
  change-checks, parsers, inline blocks, viewers, self-contained projections,
  ruleset packs, protocol handlers and typed commands
  ([world.wit](../../../crates/graphshell-endpoint/wit/world.wit) and
  owner-published WIT bundles under `stack-components` P1).

Every flagship product is therefore both a standalone native host for its
medium and an extension pack that any sibling product or peer can fetch,
verify, pin, hot-reload and mount without installing or linking the
originating product in `Cargo.toml`. What distinguishes one flagship binary
from another is its default workspace definition (`Incipit` and `Platen`), the
native hardware or simulation engines it ships, and which `.wasm` components
come pre-bundled.

## 2. Physical boundary: `.wasm` component versus native built-in

A compiled `.wasm` component in `guest-sandbox` and a native Rust module linked
into the host binary have distinct runtime capabilities.

### What a portable `.wasm` component can do that a native built-in cannot

1. **Travel with a document or mere across machines and products:** a `.wasm`
   component is a content-addressed, signed blob in Mere. Turnstone or Knot can
   fetch a Woodshed notation block, Cleromancy chart viewer or Isocosm sheet
   beside a shared document, check its digest and WIT imports before running
   code, and mount it on Windows, macOS, Linux or the web without Woodshed,
   Cleromancy or Isocosm installed.
2. **Run multiple revisions side by side and hot-swap live:** each component
   instance owns a separate `GuestStore`
   (`host/crates/script/guest-sandbox/src/guest.rs`). An archived document or
   campaign can stay pinned to the historical parser or ruleset digest that
   authored it while an adjacent tile runs a newer revision, and edits reload
   in place ([mod projects plan](../implementation_strategy/2026-11-25_mod_projects_plan.md)
   MP3).
3. **Contain infinite loops, panics and leaks with immediate reclamation:**
   each `GuestStore` runs in isolated linear memory under a `ResourceLimiter`
   (64 MiB default in `Budget::pure()`, fuel, 256-handle table cap and 5 ms
   epoch watchdog in `guest-sandbox/src/budget.rs`). A runaway turn traps and
   drops its `Store`, reclaiming 100% of its heap while the window and
   document survive.
4. **Enforce cross-machine determinism and provenance:** on `Floor::Pure`
   (`guest-sandbox/src/floor.rs`), the host links a deterministic `SEED` and
   host-stepped `TickClock` while leaving `wasi:random/random`, sockets and
   host paths unlinked. Paired with SHA-256 artifact identity
   ([script identity plan](../implementation_strategy/2026-12-22_script_identity_plan.md)),
   a run proves which component digest produced an output from a given input.
5. **Accept non-Rust producers:** any toolchain targeting `wasm32-wasip2` and
   WASI 0.3 can supply a component matching a published WIT world.

### What a native built-in can do that a portable `.wasm` component cannot

1. **Borrow large in-process structures with zero copying:** native code shares
   the 64-bit address space and reads `&Graph`, `&ArenaDom`, `&Rope` or a
   `Cosmograph` world by pointer. A `.wasm` component lives in a separate
   `0..4 GiB` linear memory and copies inputs and outputs through Canonical ABI
   `cabi_realloc`, capped at `MAX_VALUE = 1 MiB` inline
   (`crates/graphshell-endpoint/src/wit/mod.rs`); larger transfers must stream
   through bounded WASI 0.3 `stream<u8>` (`stack-components` P6).
2. **Use shared-memory multi-core threads (`rayon`), `mmap` and >4 GiB RAM:**
   WIT components today execute single-threaded compute per `wasm32` instance
   (using WASI 0.3 `stream` and `future` for async I/O concurrency), whereas
   native engines fan across CPU cores over shared memory and `mmap`
   multi-gigabyte `redb` and `fjall` stores.
3. **Run on real-time hardware callbacks and hold OS or GPU handles:** a
   1.3 ms (64-sample) OS audio thread (`hocket-engine`, `wavicle`),
   `wgpu::Device` and `wgpu-graft` cross-process texture handles, USB/MIDI or
   radio links (`ringdown`, `retinue`) and OS key custody (`castellan`) stay in
   native owners.
4. **Tree-mount into an in-process Cambium UI session:** native built-ins can
   join a window's retained Cambium tree with shared 120 Hz pointer state,
   per-keystroke IME composition and AccessKit subtrees
   ([hosting contract §5](2026-12-06_hosting_contract.md#5-two-levels-of-composition)).
   Components mount across projection or block/viewer contracts, emitting
   `sceno::Scene` items, `vector_sheet::Sheet` paths and accessible hit regions
   and receiving discrete intents.

## 3. Execution rule and the two native WIT exceptions (D28)

Self-contained portable first-party features are authored strictly against WIT
worlds, compiled and tested for `wasm32-wasip2` / WASI 0.3, and **execute as
`.wasm` components in `guest-sandbox` by default**, even inside their home
desktop binary.

- **Cold-start caching:** Cranelift compilation from raw `.wasm` costs roughly
  205 to 240 ms per component ([guest runtime plan](../implementation_strategy/2026-11-21_guest_runtime_plan.md),
  Finding 18). Desktop hosts precompile and verify host-matched `.cwasm` AOT
  artifacts (`mod_projects_plan` MP1 D4) so launching bundled first-party
  components `mmap`s machine code.
- **Instance granularity:** each live `GuestStore` commits roughly 1 to 2 MiB
  of baseline RSS. Hosts instantiate per active role or class adapter (such as
  one `BlockGuestHost` serving a document's `progression` blocks) rather than
  per graph node or table row.

Two explicit cases link a WIT-authored provider directly in native Rust behind
`Handler` (`crates/graphshell-endpoint/src/wit/bindings.rs`) without running
inside `guest-sandbox`:

1. **Services sitting beside live in-process truth:** adapters such as
   `MereHost`, `knot_endpoint` or a live campaign endpoint read an open native
   store directly so source truth stays home
   ([hosting contract Rule 1](2026-12-06_hosting_contract.md#2-the-rules)).
2. **JIT-less native builds when Pulley misses a turn budget:** on iOS and
   iPadOS, XNU and AMFI reject `mprotect(PROT_EXEC)` on Wasmtime's ELF `.cwasm`
   files and deny runtime JIT entitlements to ordinary App Store apps, forcing
   native Wasmtime hosts onto Pulley at 8x to 32x Cranelift's run time
   (`mere/design_docs/mere_docs/implementation_strategy/2026-12-25_phone_hosts_plan.md`;
   `guest-runtime` Finding 18). JIT-less native builds may link a WIT-shaped
   first-party provider directly into the signed Mach-O binary while retaining
   Pulley for peer-supplied or user-overridden `.wasm` components.

## 4. Minimal worlds across heterogeneous hosts (D29)

WIT has zero optional-import syntax, and `document-host/src/check.rs` together
with `mod_projects_plan` MP0 refuses instantiation whenever any imported
interface is unoffered by the host (`unknown_imports`) or ungranted
(`ungranted_imports`).

To preserve one `.wasm` artifact per portable role
([wasm components D4](../implementation_strategy/2026-12-17_wasm_components_plan.md#decisions))
without silently stubbing denied imports:

- Portable blocks, viewers, parsers, validators and rulesets import only their
  minimal floor world (such as `Floor::Pure`), allowing the exact same `.wasm`
  to instantiate in Knot, Turnstone, Woodshed, Isocosm and web builds.
- Medium-specific capabilities (such as Woodshed MIDI/audio playback or live
  simulation actions) bind separately as typed operations or saved roles
  (`stack-components` D10;
  [command surfaces D1](../implementation_strategy/2026-12-14_command_surfaces_plan.md#decisions)).
  A host shipping and granting that native engine fulfills the role; other
  hosts omit the action or surface it as unavailable.

## 5. Component runtimes (D30)

Application and mod WIT/WASI components execute on Wasmtime (`Cranelift` and
host-verified `.cwasm` AOT on desktop, `Pulley` on JIT-less native targets and
in `host/testing/guest-runtime-p7/`) and on the browser's WebAssembly engine
through `jco` (`guest-runtime` D12, D15). Page-facing core WebAssembly inside
untrusted web documents and workers is governed separately in
`genet/design_docs/2026-11-25_webassembly_pages_plan.md`.
