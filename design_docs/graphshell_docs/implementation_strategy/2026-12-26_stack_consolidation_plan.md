# Stack consolidation: eliminating repository dependency loops

**Status: plan, 2026-12-26.** Docs and measurement script only; zero code,
manifest or layout changes have been made. Companion to
[the host ownership split plan](2026-12-26_host_ownership_split_plan.md).

## Goal, scope and invariants

- **Goal:** reach zero dependency loops (strongly connected components of size
  2 or more) between repositories under `Code/repos` across `normal` (including
  `build-dependencies`), `optional` and `dev` edges on `main`, with `[patch]`
  tables excluded from graph edges. Repository retirements are a side effect
  rather than the target.
- **Out of scope:** upstream forks (`bole`, `vano`, `didgeridoo`, `p2mere`),
  `retinue`'s Reticulum license boundary (never merge `retinue` into an MPL-2.0
  repository), and merging end-user applications (`turnstone`, `knot-editor`,
  `cleromancy`, `woodshed`, `isocosm`).
- **Crate-cone safeguard `[Inferred]`:** merging two repositories hides any
  un-inverted crate edge that crossed their former boundary. Every merge step
  therefore pairs its repository-loop check with a `cargo metadata` crate-cone
  done-condition proving headless contracts (`chirograph`,
  `graphshell-endpoint`, `sceno`, `scenotime`, `uxtree` default, `esp`, `mere`
  root) pull zero `winit`, `genet` or `inker` crates.

Receipts, the unedited pre-measurement blind draft, and the rerunnable manifest
scanner live at
`design_docs/archive_docs/receipts/2026-12-26_stack_consolidation_plan_receipts.md`
and `design_docs/archive_docs/receipts/measure_repo_graph.ps1`.

## Step 1: Measured baseline (`origin/main`, 2026-12-26)

All 33 checkouts under `Code/repos` were fetched on 2026-12-26; 27 clean
repositories fast-forwarded to `origin/main` and 6 dirty working trees
(`dramatis`, `eidetic`, `graphshell`, `mere`, `scenograph`, `turnstone`) were
read directly from `origin/main` via `git cat-file --batch` without touching
uncommitted work `[Measured]`.

`measure_repo_graph.ps1` indexes every non-vendored `[package].name` across
`Code/repos` (skipping `vendor/`, `patches/`, `support/patches/` and
`support/name-claims/`), resolves `workspace = true` (inline, dotted and
sub-table forms) and `[target.'cfg(...)']` tables, and omits `[patch]`.

- **Baseline edges `[Measured]`:** `191` directed repo-to-repo edges (`158`
  normal, `25` optional-only, `8` dev-only).
- **Baseline loops `[Measured]`:** `2` SCCs under `all`, `non-dev` and
  `normal-only` alike (full crate-pair list in the receipts file):
  1. **2-repo loop (`genet, wgpu-cue`):** `genet -> wgpu-cue`
     (`genet-cue -> webcue, wgpu-cue`) and `wgpu-cue -> genet`
     (`webcue -> document-session-api`; `cue-execution-proof -> genet-cue`
     normal and `genet-presenter` optional/dev).
  2. **12-repo loop (`cambium, distillery, dramatis, eidetic, gemot, graphshell, inker, mere, murm, retinue, scenograph, seiche`):**
     held together by `dramatis-surface -> chirograph/graphshell-endpoint/sceno/scenotime`,
     `eidetic <-> dramatis`, `sceneshifter -> seiche -> eidetic`,
     `graphshell/host -> {cambium, distillery, dramatis, eidetic, gemot, inker, mere, murm, retinue, scenograph, seiche}`,
     `cambium -> {graphshell, inker, scenograph, eidetic, dramatis}`,
     `inker -> {graphshell, scenograph, murm, eidetic}`,
     `distillery -> {cambium, graphshell, scenograph, murm, mere, gemot, dramatis, eidetic}`,
     `gemot -> {mere, murm, retinue, dramatis, eidetic}`, `murm -> retinue`, and
     `retinue -> {cambium, graphshell, scenograph, seiche, mere, murm, dramatis, eidetic}`.

## Step 2: Claim and correction audit (`origin/main`, 2026-12-26)

- **Claim a (`12` repos form one loop):** **Confirmed for that SCC; incomplete
  stack-wide `[Measured]`.** Those exact 12 repos form one SCC across `all`,
  `non-dev` and `normal-only` (`scenograph/crates/sceneshifter/Cargo.toml` pulls
  `seiche`, and `seiche/crates/conatus/numen/Cargo.toml` pulls `fieldbook` from
  `eidetic`). A second, separate 2-repo SCC (`genet <-> wgpu-cue`) also exists
  on `origin/main` once registry-spelled family packages are resolved.
- **Claim b (moving `dramatis-surface` out splits the 12 into `dramatis+eidetic`
  and a loop of 7):** **Confirmed for `non-dev` and `normal-only` (`7` repos);
  refuted for `all` (`8` repos) `[Measured]`.** Under `non-dev`, `seiche`,
  `scenograph` and `mere` leave, leaving `{cambium, distillery, gemot,
  graphshell, inker, murm, retinue}` (`7`). Under `all`, `mere` remains (`8`)
  because `mere/crates/system/pandect/Cargo.toml` dev-depends on
  `mere-transport` and `murm-sync` (`mere -> murm -> retinue -> mere`).
- **Claim c (`eidetic` and `dramatis` need each other through required, non-dev
  dependencies):** **Confirmed `[Measured]`.** `dramatis -> eidetic` is required
  in `crates/castellan-client/Cargo.toml`, `crates/djinn-custodian/Cargo.toml`,
  `crates/dramatis-resident/Cargo.toml` and `crates/sporran/Cargo.toml`
  (`eidetic`, `muniment`). `eidetic -> dramatis` is required in
  `crates/servitor/Cargo.toml` and `crates/stickleback/Cargo.toml` (`insigne`,
  `personae`).
- **Claim d (`inker` reaches `graphshell` only via `tinct` in `document-lanes`
  and `hest` in `script-didge`; `script-didge` used by `command-packs` and
  Knot):** **First half confirmed; consumer list incomplete `[Measured]`.**
  `inker -> graphshell` is solely `crates/system/document-lanes/Cargo.toml`
  (`tinct`) and `crates/script/didge/Cargo.toml` (`hest`; `script-didge` also
  dev-depends on `scenograph`). Across `Code/repos`, `script-didge` is consumed
  by `graphshell` (`host/crates/script/command-packs/Cargo.toml`), `knot-editor`
  (`crates/knot-editor/Cargo.toml`, `crates/knot-readings/Cargo.toml`), **and**
  `turnstone` (`ports/graphshell/Cargo.toml`).
- **Claim e & Corrections 1 and 4 (`wgpu-cue`, `genet`, `netrender`, contract
  group, and `execution-proof`):** **Confirmed with Corrections 1 and 4
  `[Measured]`.** `wgpu-cue/crates/webcue/Cargo.toml:16` requires
  `document-session-api`, which in
  `genet/components/shared/document-session-api/Cargo.toml:23-24` requires
  `genet-host-api` (`components/genet-host-api/Cargo.toml`, deps: `serde`,
  `url`) and `source-splice` (`components/shared/source-splice/Cargo.toml`, zero
  deps). Testing homes in `-Mode claims`: moving the three-crate contract group
  to `inker` or `cambium` creates a **15-repo SCC** (because `genet` requires
  the group), whereas moving it to `netrender` adds zero loops. With the group
  in `netrender`, `wgpu-cue/support/execution-proof/Cargo.toml:27,40,56`
  (`genet-cue` normal, `genet-presenter` optional/dev) is the sole crate keeping
  `genet <-> wgpu-cue` in a loop; moving `execution-proof` to `genet` removes
  that SCC completely.
- **Claim f (`pictograph`'s only `genet-livery` use is `symbols/image.rs`, and
  Turnstone is the only outside user of `SymbolImage`):** **Code sites
  confirmed; feature and doctrine caveats found `[Measured]`.** In `emblem`,
  `crates/pictograph/Cargo.toml` gates `genet-livery` behind `livery`, and
  `crates/pictograph/src/symbols/image.rs:2` (`re-exported` at `src/symbols.rs:6`)
  is the only import. `turnstone/ports/graphshell/src/web_tree.rs:1832` is the
  only outside Rust call to `SymbolImage`, **but**
  `graphshell/host/crates/canvas/cartography/Cargo.toml` enables
  `pictograph/livery` in its `canvas` feature, and
  `mere/design_docs/mere_docs/implementation_strategy/2026-11-07_engine_split_plan.md:2206`
  records ruling `mere:engine-split D109` (*"SymbolImage stays in pictograph
  behind a livery feature"*). Moving `SymbolImage` contradicts D109 and requires
  Mark's call (`Q5`).
- **Claim g (`seiche`'s `gpu.rs` uses `conatus::resident`, which `isocosm` also
  uses):** **Confirmed `[Measured]`.** `seiche/crates/conatus/seiche/src/gpu.rs:5-6`
  imports `conatus::resident::{DEFAULT_CELL_THRESHOLD, ResidentClient,
  Exclusion, ExclusionParams, PendingExclusion}` (`seiche/Cargo.toml:56`).
  `isocosm` uses `conatus::resident` in
  `shared/isometer/crates/isometer-lens/Cargo.toml:13`,
  `src/tracer/lease.rs:9,30,94`, `src/tracer_tests/atlas.rs:6` and
  `examples/resident_ground.rs:7`, alongside `conatus`, `nisus`, `modulus` and
  `tenant` across `eponym`, `mesocosm` and `isometer`.
- **Claim h (`distillery`'s decision code uses only `esp` and `eidetic`, while
  `distillery` requires `cambium`, `chirograph`, `graphshell-endpoint` and
  `murm-sync` for every feature set):** **Second half confirmed; first half
  refuted on GPU device selection `[Measured]`.**
  `distillery/crates/distillery/Cargo.toml` unconditionally links `cambium`,
  `surface-api`, `chirograph`, `graphshell-endpoint`, `murm-sync`,
  `mere-transport`, `mere-mesh` and `sceno*`. `src/decision.rs` uses only `esp`,
  `eidetic` and `serde_json`, **but** `src/decision/inkling.rs:24` calls
  `crate::inference::best_gpu_inference_device()` and
  `src/decision_checkpoint.rs:64` uses `crate::inference::GpuClasses`, routed
  through `src/inference.rs` (which imports `chirograph`, `graphshell_endpoint`,
  `sceno`, `scenotime` and `armillary`). Those small `burn-wgpu` device helpers
  in `src/inference/gpu.rs` must move to `esp` or the new decision crate too.
- **Claim i (`graphshell`'s `host/` ties it to `gemot`, `murm`, `retinue` and
  `distillery`) & Correction 3 (`retinue` `station-route`):** **Confirmed with
  two loop-critical nuances `[Measured]`.** `graphshell/Cargo.toml` links only
  `scenograph.git`. Inside `host/`, `gemot`, `retinue` and `distillery` leave
  with the host split, whereas `murm` (`mere-transport`, `murm-webrtc`) is also
  used by generic `graphshell-host` and `graphshell-door`. In `retinue`, moving
  `apps/signalman*` and `apps/linkboy` alone leaves `crates/station-route/Cargo.toml:445-452`
  linking `chirograph`, `graphshell-endpoint`, `graphshell-door` and `sceno`
  (creating `cambium -> murm -> retinue -> cambium` when `graphshell` joins
  `cambium`). Moving `station-route`, `station-custody` and `signalman-messages`
  (all `MPL-2.0`, consumed exclusively by Signalman) with Signalman leaves
  `retinue` with `0` outgoing family edges.

## Pre-plan drift checks

### 1. Blind draft diff and disagreements with the proposed step order

The pre-measurement blind draft is preserved unedited in
`archive_docs/receipts/2026-12-26_stack_consolidation_plan_receipts.md` (lines
1 to 75). Diffing it against `origin/main` and the proposed 8 steps:

| Blind draft boundary | Today on `origin/main` | Disposition and disagreements with proposed Steps 1 to 8 |
| --- | --- | --- |
| `eidetic` unites identity, custody and memory; `dramatis-surface` moves up | Split across `eidetic` and `dramatis` (`dramatis-surface` in `dramatis`) | Matches Steps 1 and 2 (`merge` option). |
| `retinue` holds radio transport only; `signalman` + `station-*` leave | `apps/signalman*` and `crates/station-*` live in `retinue` | **Disagrees with proposed 1 to 8** (omitted there; required as `S3` to break `murm <-> retinue` and `cambium -> murm -> retinue -> cambium`). |
| `netrender` holds `netrender`, `tinct`, `emblem`/`pictograph`, `webcue`/`wgpu-cue` and the 3-crate session contract group; only C++/Servo bridges (`weld`, `graft`) isolate toolchains | `netrender`, `emblem`, `wgpu-cue`, `wgpu-graft`, `wgpu-scry`, `wgpu-weld` (6 repos); contract group in `genet`; `tinct` in `graphshell` | **Disagrees with Step 3:** `wgpu-cue -> wgpu-graft` (`grafting` normal dep on Windows/Linux/macOS in `wgpu-cue/Cargo.toml:26-41`) blocks `wgpu-cue` from entering `netrender` unless `grafting` also enters `netrender` or `wgpu-cue` drops `grafting` `[Measured]`. Step 3's `wgpu-bridges` repo keeps `cue` with `{graft, scry, weld}` while the 3-crate contract group, `emblem` and `tinct` enter `netrender` (`Q6`). |
| `gemot` unites `murm` and `gemot` | Separate `murm` and `gemot` (`gemot -> murm` one-way) | **Disagrees with Steps 1 to 8:** `murm` and `gemot` have zero loop between them `[Measured]`. Kept separate here under Drift Check 5; listed for Mark (`Q7`). |
| `inker` holds `errand`, `nematic`, `fetch`, `smolweb-gateway`, `inker` | `errand` separate; `fetch` and `smolweb-gateway` in `graphshell` | Matches Step 6 (`Errand -> Inker` variant), subject to `Q8` because `murm` and `gemot` pull protocols from `errand`. |
| `cambium` unites widgets, `scenograph`, `seiche` and generic `graphshell` (with `uxtree` inverted and `script-didge` moved up) | 4 separate repos (`cambium`, `scenograph`, `seiche`, `graphshell`) | **Disagrees with proposed order in two places:** (a) requires an explicit `Cambium <-> Inker` inversion (`S8`) omitted from Steps 1 to 8; (b) moving `Seiche -> Scenograph` early (`Step 5`) and later `Scenograph -> Cambium` (`Step 8`) migrates `seiche` consumers twice, whereas `Seiche` already has zero loops after `S1` (`Q9`). |
| `distillery` separates headless `esp`/`mesh`/compute from Cambium UI and `athanor` | `distillery` links `cambium`, `murm-sync` and `sceno*` unconditionally; `athanor -> mere` and `flora_social_receipt -> gemot` | **Disagrees with Step 7:** carving out `distillery-decision` alone leaves `mere <-> distillery` (`athanor`) and `mere -> distillery -> gemot -> mere` (`flora_social_receipt`), plus `cambium` linked in `trainer`/`inference`. `S6` decouples `athanor` and `flora_social_receipt` too. |

### 2. Burden-of-proof audit on repository boundaries

| Repository (after plan) | Valid boundary reason (`upstream`, `license`, `audience/release`, `toolchain`) | Assessment |
| --- | --- | --- |
| `bole`, `vano`, `didgeridoo`, `p2mere` | Upstream Git history | Pass `[Measured]`. |
| `retinue` (transport only) | Reticulum license quarantine | Pass `[Measured]`. |
| `wgpu-bridges` (`graft`, `scry`, `weld`, `cue`) | Toolchain isolation (`weld` C++/CMake/CEF; `graft` Servo patch set) + standalone crate publishing for external wgpu toolkits (`demo-servo-egui/iced/gpui/xilem`) | Pass for `weld` and `graft` `[Measured]`. Including `scry` and `cue` is justified by their direct `grafting` dependency (`scrying -> grafting`, `wgpu-cue -> grafting`); question `Q6` notes the pure-Rust vs C++ split option. |
| `armillary`, `netrender`, `genet` | Standalone external audience and engine compile weight (`genet` 80 pkgs) | Pass `[Inferred]`. |
| `eidetic` (merged with `dramatis`) | Shared trust/identity/storage foundation below all domains | Pass; separate `dramatis` had zero license or toolchain boundary `[Measured]`. |
| `murm`, `gemot`, `errand` | Peer transport vs governance vs pure wire protocols | `errand` has standalone zero-family-dep protocol audience; `murm` vs `gemot` has no loop (`Q7`, `Q8`). |
| `inker`, `cambium`, `mere` | Distinct domain layers (documents vs UI/app-hosting vs linked-data/graphs) | Pass `[Inferred]`. |
| `turnstone`, `knot-editor`, `cleromancy`, `woodshed`, `isocosm`, `distillery`, `signalman`, sites | Independent end-user products | Pass; `signalman` already has its own binaries and workspace roots (`retinue b312b23b0`) `[Measured]`. |

### 3. Git change-history evidence (`[Measured]`)

Across `3,914` non-merge, non-sweep commits since `2026-11-15`:
- **Cross-repo co-change:** `cambium <-> graphshell` leads the stack (`11` shared
  work tags: `mere-resident` 35 commits, `cambium` 27, `rootstock` 8, `host` 6,
  `table` 6, `document-host` 4), followed by `murm <-> retinue` (`transport`:
  `17` commits), `graphshell <-> mere` (`4` tags), `cambium <-> scenograph` (`3`
  tags), and `graphshell <-> scenograph` (`3` tags).
- **Intra-repo isolation (since `2026-11-01`):** `emblem::pictograph` changed
  `16` times with `0` co-changes in `emblem`; `inker::script-didge` changed `11`
  times with only `2` sibling co-changes; `dramatis::dramatis-surface` changed
  `10` times with `4` sibling co-changes (mostly contract bumps).

### 4. Single-consumer library crates (`[Measured]` via `-Mode single-consumers`)

Excluding upstream forks, binaries, demos, probes and Wasm test fixtures, every
1-consumer library crate falls into one of four categories:
- **Toolchain / heavy-dependency firewall (keep as crate):** `graft-engine` and
  `weld-engine` (only consumer `turnstone`; isolate Servo and CEF builds from
  `inker`), `genet-didge` (`turnstone`), `mere-ipfs-reader` (`mere-fetch`;
  isolates `rust-ipns`), `audio-stems` (`hocket-genet`; isolates `esp` ML).
- **Sub-workspace / target / testkit boundary (keep as crate):** `djinn-testkit`
  (`mere-resident` dev; moves to `armillary` for all Djinn providers),
  `responsa` and `line-ceiling` (`house`), `cleromancy-core` (shared with Wasm
  `cdylib` authority guest), `eponym-motion` (`eponym-client`; deterministic
  no-IO solver isolation), `station-custody` (`signalman-desktop`).
- **Protocol / format unit in a catalog (keep as crate):** `finger-protocol`,
  `guppy-protocol`, `nex-protocol` (`errand`), `mere-jsonld`, `mere-rdfc`
  (`mere`), `buckram` (`genet-livery`), `genet-proxies` (`mere-fetch`).
- **Drifted 1-to-1 split (candidate to fold into its sole consumer `[Inferred]`):**
  `wasi-artifact` (sole consumer `wasi-host`), `seiche-model` (`seiche`),
  `sceneshifter` (`mere-cartography`, until general scene motion lands),
  `gazette` (`castellan`), `mere-framing` (`state-witness`), `release-gateway`
  and `smolweb-gateway` (sole library consumer `mere-resident`, plus standalone
  binaries), `mod-host`, `graphshell-dramatis-pane`, `graphshell-rdf-trail` and
  `mere-athanor` (sole consumer `turnstone`). Zero-consumer `mere-surface-api`
  in `cambium` is a retired rename shim ready to delete once downstream caches
  clear; `ux-events` (D39) and `mod-targets` (MP8) are held for active plans.

### 5. The opposite trap: real past changes simplified, or marked optional

- **Earned by real past multi-repo friction `[Measured]`:**
  - `S1` (`dramatis-surface` out): eliminates `dramatis` overlap/repin commits
    `30e9cc9`, `c28b4cc`, `689c77f`, `b38ef35`, `cb2f714`, `fe3ffae`.
  - `S2` (`eidetic + dramatis` merge): eliminates 22-manifest transitive
    `[patch.crates-io]` duplication and cross-repo persona/log coordination
    (`eidetic 2ee7795`, `dramatis 756b748`).
  - `S3` (`signalman + station-*` out of `retinue`): finishes `retinue b312b23b0`
    (`Make Signalman and station-route their own workspace roots`) and breaks
    `murm <-> retinue`.
  - `S4` (`wgpu-bridges` + contract group `-> netrender` + `execution-proof -> genet`):
    eliminates the three-way publish/patch dance in `wgpu-cue 4aa54e5`,
    `dd59b65`, `1ce8bb8`, `ef4e727`, `9290b80`, `4b72973`.
  - `S5` (`emblem + pictograph + tinct -> netrender`): eliminates `emblem d722dd0`
    (`Pin Netrender's crates at =0.2.0`) and `c7900bc` (`Repin genet`), plus
    `inker -> graphshell` (`tinct`).
  - `S6` (`distillery` decision split + `athanor`/`flora` decoupling): unblocks
    lightweight `ModelDecider` consumers without linking `cambium`/`murm-sync`
    and prevents `mere <-> distillery` when `mere-cartography`/`mere-host` move.
  - `S7`, `S8`, `S10` (Host split, `Cambium <-> Inker` inversion, `Graphshell + Scenograph -> Cambium`):
    eliminates the highest-frequency cross-repo co-change tax (`11` shared tags
    and Scenograph overlap `cambium 6f814a7d`, `ac9cf4cc`).
- **Marked optional under Drift Check 5:**
  - `S9` (`Errand -> Inker` or `Murm`): **Optional** `[Measured]`. `errand` has
    `0` outgoing family edges and `0` loops today; only one paired change
    (`errand 571d8ca` with `graphshell 368a8f553`) crossed it recently.
  - `S11` (`Seiche -> Cambium`): **Optional** `[Measured]`. After `S1`, `seiche`
    participates in `0` loops, and its December feature commits (`5646a62`,
    `5cc493a`, `ad56220`, `be5f339`) served `isocosm` hunks/atlas work rather
    than `scenograph`.

## Step 3: Consolidation sequence (reordered from graph reruns)

### Why the graph shows a better order than proposed Steps 1 to 8 `[Measured]`

1. **Missing loop cuts inserted (`S3`, `S4` contract/proof move, `S6` `athanor`/`flora`, `S8` `Cambium <-> Inker`):**
   running proposed Steps 1 to 8 literally (`-Mode literal-steps`) leaves **3
   SCCs** (`{genet, wgpu-bridges}`, `{cambium, inker}`, and `{distillery, gemot,
   mere, murm, retinue}`).
2. **`Cambium <-> Inker` (`S8`) before `Errand -> Inker` (`S9`):** moving
   `Errand` into `Inker` before cutting `inker -> graphshell` (`tinct`,
   `script-didge`) creates a transient `graphshell -> murm -> inker -> graphshell`
   loop (`-Mode steps -Order proposed`, Step 8b).
3. **`Signalman + station-*` (`S3`) early:** immediately drops `retinue`,
   `murm`, `gemot` and `mere` out of the 12-repo SCC (shrinking it `8 -> 4`).
4. **Single hop for `Seiche` (`S11`, optional) and batched `Netrender` additions (`S4`, `S5`):**
   moving `Seiche -> Scenograph` in Step 5 and `Scenograph -> Cambium` in Step 8
   forces `isocosm` (6 roots), `turnstone`, `cleromancy`, `knot-editor` and
   `merelyllc.com` to migrate `seiche` URLs twice. Folding `Seiche` last (if at
   all) does it once, and batching `Netrender` moves updates downstream
   `[patch]` tables in one pass.

### S1. Move `dramatis-surface` out of `dramatis`

- **Edges cut or moved `[Measured]`:** cuts `dramatis -> graphshell`
  (`dramatis-surface -> chirograph, graphshell-endpoint`) and
  `dramatis -> scenograph` (`dramatis-surface -> sceno, scenotime`); moves
  `dramatis-surface` beside `graphshell-dramatis-pane` in `graphshell/host/`
  (later `cambium` in `S10`), adding `dramatis-surface -> dramatis` onto the
  existing `graphshell -> dramatis` edge.
- **Loops left (`-Order optimal`) `[Measured]`:** `3` SCCs: `{genet, wgpu-cue}`,
  `{dramatis, eidetic}`, and `{cambium, distillery, gemot, graphshell, inker,
  murm, retinue}` (`7` non-dev/normal; `8` with `mere` under `all`).
- **Consumer manifests and `[patch]` changes:** `dramatis/Cargo.toml`,
  `graphshell/host/Cargo.toml` and `graphshell/host/crates/views/dramatis-pane/Cargo.toml`
  (sole consumer of `dramatis-surface`). Zero `[patch]` entries name `dramatis-surface`.
- **Needs first / blocks:** needs nothing; unblocks `S2` and drops `seiche` and
  `scenograph` out of all loops.
- **Done-condition:** `cargo metadata --manifest-path repos/dramatis/Cargo.toml`
  resolves zero packages from `graphshell`, `scenograph` or `cambium`.

### S2. Merge `eidetic` and `dramatis` (compared against cutting one direction)

- **Merge vs one-way cut comparison `[Measured]`:**
  - **Merge (`dramatis` into `eidetic`, preserving history):** cuts all `14`
    cross-repo crate pairs (`dramatis -> eidetic`: `castellan-client`,
    `djinn-custodian`, `dramatis-resident`, `sporran`, `castellan`, `gaz` ->
    `eidetic`, `muniment`; `eidetic -> dramatis`: `servitor`, `stickleback`,
    `eidetic` -> `insigne`, `personae`). Drops total repo edges `189 -> 174`
    (`-15` edges) and retires repeated `[patch.crates-io]` blocks between the two.
  - **Cut `eidetic -> dramatis` instead (`-EideticDramatis cut-e2d`):** `188`
    edges (`144` at `S10` vs `130` merged). Requires abstracting `Personae` root
    keys and `Insigne` signature verification out of `stickleback` and
    `servitor` behind generic verifier traits, splitting tests like `eidetic 2ee7795`.
  - **Cut `dramatis -> eidetic` instead (`-EideticDramatis cut-d2e`):** `188`
    edges (`144` at `S10`). Requires abstracting `Muniment` journals and
    `Eidetic` pack digests out of `sporran`, `gaz`, `castellan*`,
    `djinn-custodian` and `dramatis-resident`.
- **Loops left `[Measured]`:** `2` SCCs: `{genet, wgpu-cue}` and the `8`-repo
  (`all`) / `7`-repo (`non-dev`, `normal-only`) upper SCC.
- **Consumer manifests and `[patch]` changes:** `cambium`, `cleromancy` (2 roots),
  `distillery` (2 roots), `gemot` (4 roots), `graphshell`, `isocosm` (3 roots),
  `knot-editor`, `mere`, `merelyllc.com`, `murm`, `retinue` (4 roots),
  `turnstone`, `woodshed` (3 roots) repoint `dramatis.git` declarations and
  `insigne`/`personae` patches in `isocosm/shared/wing-integration/Cargo.toml`
  to `eidetic.git`.
- **Needs first / blocks:** needs `S1` (so `eidetic` gains zero UI/Graphshell
  edges); simplifies every downstream manifest touch in `S3` to `S10`.
- **Done-condition:** `measure_repo_graph.ps1 -Mode baseline` shows zero SCCs
  containing `eidetic` (and `dramatis.git` is retired if merged), and `cargo test --workspace`
  in `eidetic` passes with `genet-text` (in `eidetic-search`) as its sole non-`armillary` family dependency.

### S3. Extract Signalman and `station-*` out of `retinue`

- **Edges cut or moved `[Measured]`:** moves MPL-2.0 packages `apps/signalman`,
  `apps/signalman-desktop`, `apps/signalman-records`,
  `apps/signalman-records/authority-guest`, `apps/linkboy`,
  `crates/station-route`, `crates/station-custody` and
  `crates/signalman-messages` to a top-level `signalman` application repo. Cuts
  `100%` of `retinue`'s outgoing family edges (`retinue -> cambium, dramatis,
  eidetic, graphshell, mere, murm, scenograph, seiche, armillary, p2mere` all
  drop to `0`), converting them to downward edges from `signalman`.
- **Loops left `[Measured]`:** `2` SCCs: `{genet, wgpu-cue}` and **`4` repos
  `{cambium, distillery, graphshell, inker}`** across `all`, `non-dev` and
  `normal-only` (`retinue`, `murm`, `gemot` and `mere` all leave the loop!).
- **Consumer manifests and `[patch]` changes:** zero outside repositories consume
  any of the 8 moved packages `[Measured]`; only internal path declarations in
  `signalman`'s workspace manifests change to `retinue.git`.
- **Needs first / blocks:** independent of `S1`/`S2`; required before `S10`
  (otherwise `cambium -> murm -> retinue -> cambium` persists via `station-route`).
- **Done-condition:** `measure_repo_graph.ps1` reports `0` outgoing family edges
  from `retinue`, and `cargo check` passes across `retinue` and `signalman`.

### S4. Move session contracts to `netrender`, `execution-proof` to `genet`, and unite `wgpu-*` in `wgpu-bridges`

- **Edges cut or moved `[Measured]`:**
  1. Moves `{document-session-api, genet-host-api, source-splice}` from `genet`
     to `netrender` (cutting `wgpu-cue::webcue -> genet`).
  2. Moves `wgpu-cue/support/execution-proof` (`cue-execution-proof`) to `genet`
     (cutting `wgpu-cue -> genet-cue, genet-presenter`).
  3. Combines `wgpu-graft`, `wgpu-scry`, `wgpu-weld` and `wgpu-cue` into
     `wgpu-bridges` as four isolated Cargo workspaces (`graft/`, `scry/`,
     `weld/`, `cue/`) so `graft`'s freetype/fontconfig patches and `weld`'s
     C++/CMake/CEF build stay isolated while crates remain independently publishable.
- **Loops left `[Measured]`:** **`1` SCC (`4` repos: `cambium, distillery,
  graphshell, inker`)** across `all`, `non-dev` and `normal-only`. `{genet, wgpu-cue}`
  is gone (`164` total repo edges).
- **Consumer manifests and `[patch]` changes:**
  - `document-session-api` / `genet-host-api` / `source-splice` (`genet.git -> netrender.git`,
    including `[patch.crates-io]` entries): `cambium`, `cleromancy`,
    `distillery/crates/athanor`, `genet`, `graphshell/host`, `inker`, `isocosm`
    (7 manifests), `knot-editor` (2), `merelyllc.com`, `signalman-desktop`,
    `turnstone` (3), `wgpu-cue`, `woodshed` (5).
  - `wgpu-{cue,graft,scry,weld}` (`-> wgpu-bridges.git`): `cambium`, `genet`,
    `graphshell/host`, `inker`, `knot-editor`, `turnstone` (2).
- **Needs first / blocks:** contract group and `execution-proof` moves must
  accompany or precede `wgpu-bridges`; unblocks `S5`.
- **Done-condition:** `measure_repo_graph.ps1` reports `0` SCCs containing
  `genet`, `netrender` or `wgpu-bridges`, and `cargo check` passes in each of
  `wgpu-bridges`'s four workspaces without invoking CEF outside `weld/`.

### S5. Move `emblem`, `pictograph` and `tinct` into `netrender`

- **Edges cut or moved `[Measured]`:** moves `pictograph`'s 48-line
  `symbols/image.rs` (`SymbolImage` implementing `genet_livery::VectorImage`) to
  `turnstone/ports/graphshell` (pending Mark's ruling on `mere:engine-split D109`,
  `Q5`) and drops `"pictograph/livery"` from `mere-cartography/Cargo.toml`;
  folds `emblem` and `pictograph` into `netrender` (retiring `emblem.git`); and
  moves zero-dep `tinct` (`1,093` lines) from `graphshell/crates/tinct` into
  `netrender` (cutting `inker::mere-lanes -> graphshell::tinct`).
- **Loops left `[Measured]`:** `1` SCC (`4` repos: `cambium, distillery,
  graphshell, inker`), `161` edges.
- **Consumer manifests and `[patch]` changes:**
  - `emblem` / `pictograph`: `graphshell/host`, `merelyllc.com`, `turnstone`.
  - `tinct`: `cambium`, `cleromancy`, `graphshell`, `inker`, `isocosm`,
    `knot-editor`, `turnstone`, `woodshed`.
- **Needs first / blocks:** `SymbolImage` relocation (`Q5`) before `pictograph`
  enters `netrender` (otherwise `netrender -> genet` loops with `genet -> netrender`);
  partially unblocks `S8` (`Cambium <-> Inker`).
- **Done-condition:** `cargo metadata --manifest-path repos/netrender/Cargo.toml`
  resolves zero `genet`, `cambium` or `graphshell` packages.

### S6. Extract `distillery`'s decision crate and decouple `athanor` and `flora_social_receipt`

- **Edges cut or moved `[Measured]`:**
  1. Moves `GpuClasses` and `best_gpu_inference_device` (`src/inference/gpu.rs`)
     into `esp` (or a new `distillery-decision` crate in `distillery.git`), and
     extracts `src/decision.rs`, `src/decision/inkling.rs` and
     `src/decision_checkpoint.rs` into `crates/decision` (`distillery-decision`)
     depending only on `esp`, `eidetic`, `serde`, `serde_json` and `sha2`.
  2. Moves excluded single-consumer `crates/athanor` (`mere-athanor`) to
     `turnstone` (its sole consumer) so `distillery.git` drops `distillery -> mere`
     and `incipit-graph`/`incipit-session`.
  3. Moves `crates/distillery/tests/flora_social_receipt.rs` to `gemot` (cutting
     `distillery -> gemot` dev-deps).
- **Loops left `[Measured]`:** `1` SCC (`4` repos: `cambium, distillery,
  graphshell, inker`), `159` edges; prevents `mere <-> distillery` and
  `mere -> distillery -> gemot -> mere` from forming in `S7`.
- **Consumer manifests and `[patch]` changes:** `distillery/Cargo.toml`,
  `turnstone/Cargo.toml`, `gemot/Cargo.toml`. No external repo stays changed for
  `distillery-decision` until callers opt in.
- **Needs first / blocks:** must precede `S7` (`mere/presentation/` creation).
- **Done-condition:** `cargo metadata --manifest-path repos/distillery/Cargo.toml`
  shows `distillery-decision` pulls zero `cambium`, `chirograph`,
  `graphshell-endpoint`, `sceno*` or `murm-sync` crates, and `distillery.git`
  has zero edges to `mere.git` or `gemot.git`.

### S7. Execute the host ownership split (`graphshell`, `mere`, `armillary`, `gemot`, `inker`)

- **Edges cut or moved `[Measured]`:** carries out P1 to P6 of
  [2026-12-26_host_ownership_split_plan.md](2026-12-26_host_ownership_split_plan.md):
  inverts `scenograph -> mere-curation` and moves `mere-curation`,
  `incipit-graph`, `incipit-session` and `graphshell-rdf-trail` to `mere/`;
  moves `incipit`, `mere-cartography`, `platen`, `mere-view`, `mere-overmap`,
  `mere-host`, `domain-store`, `mere-cli`, `mere-panel` and Mere's Djinn provider
  to `mere/presentation/`; lifts generic `djinn` and `djinn-testkit` to
  `armillary`; moves `mere-moot`, `community-list` and `release-gateway` to
  `gemot`; moves `mere-fetch`, `mere-ipfs-reader`, `smolweb-gateway` and
  `friend-reads` to `inker` (inverting `pandect`, `mere-transport` and `retinue`
  hooks); severs `authority-host`, `sheet-leaf`, `graphshell-client-tests` and
  `ux-events` from Mere.
- **Loops left `[Measured]`:** **`1` SCC (`3` repos: `cambium, graphshell,
  inker`)** across `all`, `non-dev` and `normal-only` (`distillery` drops out of
  all loops!).
- **Consumer manifests and `[patch]` changes:** `cleromancy`, `distillery`,
  `graphshell`, `inker`, `isocosm` (6 roots), `knot-editor` (2), `mere`,
  `merelyllc.com` (2), `signalman` (2), `turnstone` (2), `woodshed` (5) update
  moved package URLs and `[patch]` entries (`incipit` patch in `cleromancy`,
  `merelyllc.com`, `turnstone`).
- **Needs first / blocks:** needs `S6`; unblocks `S8` and `S10`.
- **Done-condition:** `graphshell` has zero dependencies on `mere.git`,
  `distillery.git`, `gemot.git` or `retinue.git`, and `measure_repo_graph.ps1`
  reports `{cambium, graphshell, inker}` as the sole remaining SCC.

### S8. Invert `Cambium <-> Inker`

- **Edges cut or moved `[Measured]`:**
  1. Moves `inker/crates/script/didge` (`script-didge`) into `cambium` (beside
     or ahead of `command-packs`, cutting `inker -> hest` and `inker -> scenograph`).
  2. Inverts `cambium/crates/forme/uxtree/Cargo.toml`: `uxtree` defines generic
     AccessKit/structural traits with zero `inker` or `nematic` dependency, and
     `inker` (or `pelt`) supplies the document projection implementation.
- **Loops left `[Measured]`:** **`1` SCC (`2` repos: `cambium, graphshell`)**
  across `all`, `non-dev` and `normal-only` (`inker` leaves all loops; `Cambium`
  sits strictly above `Inker` via `pelt`, `tabard-workshop`, `cambium/highlight`,
  `document-host` and `mod-host`).
- **Consumer manifests and `[patch]` changes:** `inker/Cargo.toml`,
  `cambium/Cargo.toml`, `graphshell/host/Cargo.toml` (`command-packs`),
  `knot-editor/Cargo.toml` (`knot-editor`, `knot-readings`), and
  `turnstone/Cargo.toml` (`ports/graphshell`).
- **Needs first / blocks:** needs `S5` (`tinct -> netrender`); unblocks `S9`
  (`Errand -> Inker`) and `S10` (`Graphshell + Scenograph -> Cambium`).
- **Done-condition:** `inker` has zero edges to `cambium`, `graphshell` or
  `scenograph`, and `cargo metadata` on `uxtree` (default features) resolves
  zero `inker` or `nematic` packages.

### S9 (Optional). Decide `Errand`: `Inker`, `Murm`, or leave standalone

- **Rerun comparison across all three choices (`-Mode steps -Order optimal`) `[Measured]`:**

  | Option | Edges at `S9` / `S10` (`S11`) | Loops at `S9` / `S10` | Architectural consequence |
  | --- | --- | --- | --- |
  | **`Errand -> Inker`** (drop `mere-gather -> mere-transport` dev-dep) | `160` / `130` (`120`) | `1` (`{cambium, graphshell}`) / **`0`** | Unites smolweb wire protocols with `nematic` readers and `fetch`, **but** headless `murm` (`mere-comms -> misfin`) and `gemot` (`site-host`/`site-model -> gemini/scroll/spartan`) point at `inker.git` (which houses `genet` and `wgpu-bridges` adapters). |
  | **`Errand -> Murm`** | `161` / `131` (`121`) | `1` (`{cambium, graphshell}`) / **`0`** | Keeps `murm.git` 100% headless; folds `gemot -> errand` into existing `gemot -> murm`; `inker` and `woodshed::redshank-feed` pull smolweb protocols from `murm.git`. |
  | **Leave `Errand` standalone** | `166` / `136` (`126`) | `1` (`{cambium, graphshell}`) / **`0`** | Keeps `errand.git` a zero-family-dependency wire-protocol leaf (`14` crates) shared cleanly by `murm`, `gemot`, `inker` and `woodshed`. |

- **Consumer manifests and `[patch]` changes (if moved):** `cambium`, `cleromancy`,
  `gemot`, `graphshell/host`, `inker`, `isocosm`, `knot-editor`, `murm`,
  `signalman-desktop`, `turnstone` (2), `woodshed` (4) carry `errand` /
  `*-protocol` `[patch.crates-io]` or dependency entries.
- **Needs first / blocks:** if `Errand -> Inker` is chosen, `S8` **must** run
  first (otherwise `murm -> inker -> graphshell` loops with `graphshell -> murm`).
- **Done-condition:** `measure_repo_graph.ps1` reports `0` loops involving
  `inker`, `murm` or `errand`, and protocol crates resolve zero `genet` or `wgpu` deps.

### S10. Fold `graphshell` and `scenograph` into `cambium`

- **Edges cut or moved `[Measured]`:** merges `graphshell` (contract crates +
  slimmed generic host/script crates) and `scenograph` (`sceno`, `scenotime`,
  `sceno-backdrops`, `scenograph`, `scenomise`, `scenery`, `sceneshifter`) into
  `cambium.git`, retiring `graphshell.git` and `scenograph.git` and eliminating
  `cambium <-> graphshell` (`26` edge reductions).
- **Loops left `[Measured]`:** **`0` SCCs across `all`, `non-dev` and
  `normal-only`** (`130` edges with `Errand -> Inker`, `131` with `Errand -> Murm`,
  `136` with `Errand` standalone). **Stack goal is met here.**
- **Consumer manifests and `[patch]` changes:** `cambium`, `cleromancy`,
  `distillery` (`distillery` and `probe`), `inker` (`hest` patch retired by `S8`),
  `isocosm` (6 roots), `knot-editor` (2), `mere/presentation`, `merelyllc.com`
  (2), `signalman` (2), `turnstone` (2), `woodshed` (5) repoint `graphshell.git`
  and `scenograph.git` entries and `[patch.crates-io]` rows (`chirograph`,
  `graphshell-endpoint`, `hest`, `sceno*`) to `cambium.git`.
- **Needs first / blocks:** needs `S1`, `S3`, `S5`, `S7` and `S8`.
- **Done-condition:** `measure_repo_graph.ps1 -Mode baseline` reports `0` SCCs
  across `all`, `non-dev` and `normal-only`, and
  `cargo metadata --no-deps` / `cargo tree -p chirograph -p graphshell-endpoint -p sceno -p scenotime`
  resolves zero `winit`, `genet` or `inker` crates (`cargo check --target wasm32-unknown-unknown`
  passes for all four headless crates).

### S11 (Optional). Fold `seiche` whole into `cambium` (compared against splitting with `isocosm`)

- **Whole move vs split with `isocosm` `[Measured]`:**
  - **Move whole into `cambium` (beside `sceneshifter`):** drops total repo
    edges `130 -> 120` (`0` SCCs before and after). Cost: `cambium.git` absorbs
    `rapier3d`, `burn` and `cubecl` workspaces (`conatus`, `numen`), and
    `isocosm`'s simulation/voxel crates (`eponym-motion`, `isometer-space`,
    `isometer-tactile`, `isometer-lens`, `mesocosm-genet`) pull `conatus`,
    `nisus`, `modulus` and `tenant` from `cambium.git`.
  - **Split `seiche` with `isocosm` instead:** cannot cleanly separate `2D` graph
    physics from `3D` game physics because `seiche/src/gpu.rs:5-6` directly
    re-exports and calls `conatus::resident` (`ResidentClient`, `Exclusion`),
    while `isocosm`'s `isometer-lens` (`src/tracer/lease.rs:9,30,94`) also uses
    `conatus::resident` (`PagedView`, `PlaneElementType`) alongside `modulus`,
    `nisus` and `tenant`. Splitting `nisus`/`modulus`/`tenant` into `isocosm`
    still leaves `conatus` shared below both `cambium` (`seiche`) and `isocosm`,
    saving zero repositories while severing `modulus` brick-atlas tests from
    `conatus::resident`.
  - **Leave `seiche.git` standalone:** `0` loops after `S1`, keeps Burn/CubeCL/Rapier3D
    isolated in a 7-crate spatial-runtime repo shared by `cambium`, `mere` and `isocosm`.
- **Consumer manifests and `[patch]` changes (if moved):** `cambium`,
  `cleromancy`, `isocosm` (`Cargo.toml`, `eponym`, `mesocosm`, `shared/isometer`),
  `knot-editor`, `mere/presentation`, `merelyllc.com`, `signalman-desktop`,
  `turnstone`. Zero `[patch]` tables currently patch `seiche`.
- **Needs first / blocks:** optional after `S10`.
- **Done-condition:** `measure_repo_graph.ps1 -Mode baseline` reports `0` SCCs
  and `cargo test -p conatus -p seiche -p numen` passes without `winit` or `genet`.

## Open questions for Mark

- **Q5 (`SymbolImage` vs `mere:engine-split D109`):** overturn D109 and move
  48-line `SymbolImage` (`genet-livery` adapter) from `pictograph` to
  `turnstone` so `emblem` and `pictograph` can fold into `netrender` (`S5`), or
  keep D109 and place `emblem`/`pictograph` above `genet` (e.g. in `cambium`)?
- **Q6 (`wgpu-bridges` scope vs `netrender`):** put all four (`graft`, `scry`,
  `weld`, `cue`) in `wgpu-bridges` as four workspaces (`S4`), or keep only
  non-Rust toolchain bridges (`graft`, `weld`) there and decouple `wgpu-cue`
  from `grafting` so pure-Rust `cue` enters `netrender`?
- **Q7 (`murm` and `gemot`):** blind draft united `murm` and `gemot` as one peer
  and commons repo; `origin/main` has a clean one-way `gemot -> murm` edge with
  zero loop. Merge them or leave them separate?
- **Q8 (`Errand` home in `S9`):** leave `errand.git` standalone (`0` family deps,
  `0` loops), fold into `inker.git` (`murm` and `gemot` then depend on `inker.git`),
  or fold into `murm.git` (`inker` and `woodshed` then pull smolweb protocols from `murm.git`)?
- **Q9 (`Seiche` in `S11`):** leave `seiche.git` standalone (`0` loops after
  `S1`, isolating Burn/CubeCL/Rapier3D), or fold whole into `cambium.git`?

## Findings

- 2026-12-26: `[Measured]` Resolving registry-spelled family packages (skipping
  `vendor/`, `patches/`, `support/patches/` and `support/name-claims/`) finds
  `191` repo edges and `2` baseline SCCs on `origin/main`: `{genet, wgpu-cue}`
  (`2` repos) and `{cambium, distillery, dramatis, eidetic, gemot, graphshell,
  inker, mere, murm, retinue, scenograph, seiche}` (`12` repos).
- 2026-12-26: `[Measured]` Literal execution of proposed Steps 1 to 8 leaves `3`
  SCCs (`{genet, wgpu-bridges}`, `{cambium, inker}`, and `{distillery, gemot,
  mere, murm, retinue}`). Adding `S3` (`signalman + station-*`), `S4`'s
  contract-group and `execution-proof` moves, `S6`'s `athanor`/`flora` cuts,
  `S7`'s `release-gateway -> gemot` placement, and `S8`'s `Cambium <-> Inker`
  inversion reaches `0` SCCs across `all`, `non-dev` and `normal-only`.

## Progress

- 2026-12-26: Saved pre-measurement blind draft, fetched all 33 checkouts,
  built and ran `measure_repo_graph.ps1`, audited Claims `a` to `i` and
  Corrections 1 to 4, completed Drift Checks 1 to 5, and drafted `S1` to `S11`.
