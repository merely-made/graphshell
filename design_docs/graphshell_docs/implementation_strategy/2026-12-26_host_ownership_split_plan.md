# Host ownership split: Mere presentation, generic Djinn and a slim Graphshell

**Status: plan, 2026-12-26.** Nothing has moved. Drafted against `origin/main`
(`98a90886e`); companion to
[the stack consolidation plan](2026-12-26_stack_consolidation_plan.md).

After the [Cambium](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
and Scenograph repository splits, `graphshell` on `origin/main` (`98a90886e`)
holds 65 Cargo packages across two workspace roots, pulling 16 sibling Git
repositories and 35 `[patch]` overrides `[Measured]`. Only 8 packages in
`crates/` (~24.8k lines) belong to the Graphshell contract layer; the remaining
57 packages sit in `host/`, mixing five distinct responsibilities `[Measured]`:

1. Mere's interactive surface graph, sessions, canvas and views (`incipit*`,
   `mere-cartography`, `platen`, `mere-view`, `mere-overmap`, `domain-store`,
   `graphshell-rdf-trail`).
2. Mere's concrete host adapters inside `graphshell-host`.
3. The monolithic `mere-resident` assembly, ports and gateways (`mere-resident`,
   `mere-cli`, `mere-panel`, `mere-moot`, `community-list`, `release-gateway`,
   `smolweb-gateway`, `friend-reads`).
4. The Wasm and Lua guest-scripting hosts (`host/crates/script/*`,
   `settings-wit`, `graphshell-wasi-pane`).
5. Generic Graphshell session, door and projection hosting (`graphshell-door`,
   generic `graphshell-host`, `graphshell-dramatis-pane`, `sheet-leaf`,
   `mere-registry`, `ux-events`).

This plan restores one responsibility per repository before any cross-stack
repository merge in [2026-12-26_stack_consolidation_plan.md](2026-12-26_stack_consolidation_plan.md):

- **Mere:** linked-data engine, interactive graph model and native graph presentation.
- **Graphshell:** hosting and composing applications (contracts, generic doors and sessions).
- **Cambium:** graphical user interfaces.
- **Scenograph:** scene representation, compilation and layout.
- **Armillary:** execution, supervision, `ostiary` and the generic `djinn` broker.

Hosting semantics remain governed by
[the hosting contract](../technical_architecture/2026-12-06_hosting_contract.md),
and P5 extends [the resident split plan](2026-11-05_resident_split_plan.md) from
domain helper extraction to a runtime-negotiated Djinn broker. Receipts go to
`archive_docs/receipts/2026-12-26_host_ownership_split_plan_receipts.md`.

## Working premises (pending formal rulings)

- **Premise 1: Generic contract-driven Djinn in Armillary.** Djinn in
  `armillary` supervises services and brokers admitted routes and projection
  offers over `ostiary` without linking Mere, Distillery, Gemot or application
  crates. Domain providers and applications negotiate capabilities with Djinn
  at runtime (or over an in-process duplex stream when embedded).
- **Premise 2: Headless engine workspace and presentation workspace in `mere.git`.**
  Keeping the Mere *engine* headless requires an isolated Cargo workspace,
  whereas keeping the entire `mere` *repository* headless is unnecessary.
  `incipit-graph`, `incipit-session`, `graphshell-rdf-trail` and
  `mere-curation` belong in `mere/Cargo.toml`; `incipit`, `mere-cartography`,
  `platen`, `mere-view`, `mere-overmap`, `mere-host`, `domain-store`,
  `mere-cli`, `mere-panel` and Mere's Djinn provider belong in
  `mere/presentation/Cargo.toml`.

## Target architecture and package map

Illustrative repository and workspace layout after all phases land:

```text
mere/
  Cargo.toml                       # Headless engine + interactive graph model (exclude = ["presentation"])
  crates/
    graph/                         # mere, mere-ontology, mere-rdfc, mere-shacl, mere-jsonld, mere-shex, test-surface
    domain/                        # personal-facts, projects, records
    system/                        # catchment, pandect, checkout
    curation/                      # mere-curation (moved from scenograph after swatch query inversion)
    incipit-graph/                 # kernel
    incipit-session/               # surface sessions over incipit-graph
    rdf-trail/                     # moved from graphshell-rdf-trail

  presentation/
    Cargo.toml                     # Graphical views, Mere host adapters and Mere Djinn provider
    crates/
      incipit/
      cartography/                 # mere-cartography
      platen/
      mere-view/
      mere-overmap/
      mere-host/                   # Mere half of graphshell-host
      mere-provider/               # Mere reservoir, routes and personal-sync provider for Djinn
    ports/
      domain-store/
      mere-cli/
      mere-panel/

graphshell/
  Cargo.toml                       # Contract root: chirograph, graphshell-client, graphshell-endpoint,
                                   # hest, script-wire, script-witgen, tinct, vector-sheet
  host/
    Cargo.toml                     # Generic session/door hosting and Wasm/Lua guest hosts

armillary/
  Cargo.toml                       # armillary, apparatus-core, ostiary, peer-facts, djinn, djinn-testkit
```

### Package disposition across `graphshell/host`

| Current package(s) | Destination | Notes |
| --- | --- | --- |
| `incipit-graph`, `incipit-session`, `graphshell-rdf-trail` | `mere/` (root workspace) | `[Measured]` Headless; adds zero new family repository dependencies to `mere/Cargo.toml`. |
| `incipit`, `mere-cartography`, `platen`, `mere-view`, `mere-overmap`, `domain-store` | `mere/presentation/` | Graphical views, arrangements and shared Mere domain store over `../crates/*`. |
| `graphshell-host` (Mere features) | `mere/presentation/crates/mere-host` | `mere-host`, `live-view`, `board`, `board-gpu`, `coop`, `goal-surface*`, `link-inspection`, `pinned-shacl`, `mere-query`, `clip`. |
| `graphshell-host` (generic) | `graphshell/host/` | `admission`, `webrtc-join`, `webrtc-session`, `native`, `custody-client`, `carrier`, `endpoint_catalog`, `projection_host`, `session_loop`, `view`, `resume`, `sessions`, `canary`, `accessibility`. Zero `mere.git` dependencies. |
| `graphshell-door`, `graphshell-dramatis-pane`, `graphshell-client-tests` | `graphshell/host/` | `graphshell-client-tests` switches its one `incipit::Shelfmark*` import to `chirograph::`. |
| `mere-cli`, `mere-panel` | `mere/presentation/ports/` | Pure Mere ports over `mere-host`, `mere-view`, `mere-overmap` and `pandect`. |
| `mere-resident`, `djinn-testkit` | Split across `armillary`, domain owners and `mere/presentation/` | Generic broker/daemon and `djinn-testkit` to `armillary`; S1 to S5 and `release-gateway` hosting to Distillery, Dramatis, Gemot/Murm and Eidetic; Mere reservoir/sync provider to `mere/presentation/`. |
| `mere-moot`, `community-list` (+ guest), `release-gateway` | `gemot` (or `turnstone`, Q1) | `[Measured]` `mere-resident -> release-gateway -> gemot-site` otherwise forms a `mere <-> gemot` loop once `community-list -> domain-store` lives in `gemot`. |
| `mere-fetch` (+ `mere-ipfs-reader`), `smolweb-gateway`, `friend-reads` | `inker` (or `mere/presentation/`, Q2) | Invert `mere-fetch`'s `pandect` and `mere-transport` hooks behind traits if placed in `inker`. |
| `script/*`, `wasm-tests`, `mod-targets`, `settings-wit`, `graphshell-wasi-pane` | `graphshell/host/` (then `cambium`, Q3) | Keep `mod-targets` (mod-projects MP8) and merge `block-host` + `authority-host` into `app-host` features per engine-split D52 after severing `authority-host`'s `incipit-graph` helper. |
| `mere-registry`, `ux-events`, `sheet-leaf` | `graphshell/host/` (then `cambium`, Q4) | Keep `ux-events` (engine-split D39) after decoupling its `incipit-graph` import; move `sheet-leaf`'s 23-line `cartography::SurfaceTheme` impl to `mere-cartography`. |
| `host/testing/guest-runtime-p7/*` | Archive or retire | P0 to P4 and `wasmtime-async-p1` are already retired on `origin/main` (`98a90886e`). |

## Open questions for Mark

- **Q1. Gemot-facing packages (`mere-moot`, `community-list`, `release-gateway`):**
  place in `gemot` (in a `presentation/` or `ports/` workspace above `mere`), or
  move `mere-moot` and `community-list` into `turnstone` while `release-gateway`
  joins `gemot`? `[Open question for Mark]`
- **Q2. `mere-fetch`, `mere-ipfs-reader`, `smolweb-gateway` and `friend-reads`:**
  move to `inker` behind narrow cookie, profile and peer-block traits (dropping
  `smolweb-gateway`'s direct `retinue` transport link in favor of caller-supplied
  streams), or keep `mere-fetch` in `mere/presentation/`? `[Open question for Mark]`
- **Q3. Scripting host (`script/*`, `settings-wit`, `graphshell-wasi-pane`):**
  keep in `graphshell/host/` until `graphshell` folds into `cambium`, or extract
  separately? `[Open question for Mark]`
- **Q4. `ux-events` (`host/crates/system/ux-events`):** `ux-events` is marked
  Keep in [Graphshell audited code: keepers and cruft](<../../Graphshell audited code keepers and cruft.md>)
  (engine-split D39) and currently imports `incipit-graph`. Should its graph
  address payload become generic so `ux-events` stays in generic
  `graphshell`/`cambium`, or does `ux-events` belong to `mere/presentation/`?
  `[Open question for Mark]`

## Phases and done-conditions

### P1. In-repo hygiene and single-site Mere decouplings

1. Retire remaining completed P7 probe packages under `host/testing/guest-runtime-p7/`
   once verified covered by `host/crates/script/wasm-tests`, keeping
   `host/testing/assets`.
2. Move `mere-resident`'s six receipt binaries (`c1_receipt_host`,
   `dr_c_receipt_host`, `tucket_custody_receipt_host`,
   `distillery_chronicle_receipt_host`, `persona_switch_receipt`,
   `receipt_ingest`) out of default `[[bin]]` targets into `examples/` or a
   receipt harness crate.
3. Flatten `host/crates/platen/platen` and `host/crates/canvas/cartography`,
   move `settings-wit` under `host/crates/script/`, and replace the git
   `tincture` alias in `host/Cargo.toml` with `path = "../crates/tinct"`.
4. Sever single-site Mere couplings in non-Mere crates:
   - `graphshell-client-tests`: import `Shelfmark*` from `chirograph` instead of `incipit`.
   - `authority-host`: move `encode_graph_feed(&kernel::graph::Graph)` to
     `incipit-graph` (or `mere-host`), then fold `block-host` and
     `authority-host` into `app-host` features per engine-split D52.
   - `sheet-leaf`: move `surface_theme.rs` (`From<&SurfaceTheme> for SheetTheme`)
     to `mere-cartography`.
   - `ux-events`: parameterize or move its `incipit-graph` envelope type per Q4.

**Done when** `cargo test --workspace` and `cargo clippy --all-targets` pass in
both `graphshell` roots, `cargo metadata --manifest-path host/Cargo.toml` shows
zero `mere*`, `incipit*` or `cartography` dependencies on `authority-host`,
`sheet-leaf` and `graphshell-client-tests`, and `prek run --all-files` passes.

### P2. Split `mere-host` out of `graphshell-host` in place

1. Remove unused `dep:pandect` from `graphshell-host`'s `native` feature and
   drop `mere`, `kernel` and `incipit-session` from its `[dev-dependencies]`.
2. Extract `mere_host*`, `coupling_edit`, `document_checkpoint*`, `handlers`,
   `resident_host`, `session_item`, `live_view`, `board*`, `coop/*`,
   `goal_surface/*`, `link_inspection/*`, `access_inspection`,
   `field_inspection`, `pinned_shacl/*`, `query_host*` and `clip` into a new
   workspace member `mere-host`.
3. Keep `accessibility`, `admission`, `canary`, `carrier`, `endpoint_catalog`,
   `invitation`, `lifecycle`, `live_endpoint`, `network_carrier`,
   `policy_projection`, `projection_host`, `resume`, `session_loop`,
   `session_notices`, `sessions`, `signaling`, `view`, `webrtc_door`,
   `webrtc_join`, `webrtc_session` and `wire` in `graphshell-host`.
4. Repoint Mere-feature callers (`mere-resident`, `mere-cli`, `turnstone`,
   `cleromancy`, `knot-editor`, `isocosm`, `merelyllc.com`) to `mere-host`.

**Done when** `cargo metadata --manifest-path host/Cargo.toml` shows zero
`mere*`, `pandect`, `incipit*`, `cartography`, `esp` or `mere-gather`
dependencies on `graphshell-host`, and loopback plus sibling consumer checks pass.

### P3. Return headless interactive graph crates to `mere/`

1. Generalize `scenograph`'s swatch scope payload so `scenograph` drops
   `mere-curation`, and move `mere-curation`, `incipit-graph`, `incipit-session`
   and `graphshell-rdf-trail` into `mere/Cargo.toml` with preserved file history.
2. Use the overlap handoff sequence from
   [cambium_split_plan](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
   across `cleromancy`, `distillery/crates/athanor`, `knot-editor`, `turnstone`,
   `woodshed`, `retinue/apps/signalman-records/authority-guest` and `graphshell/host`.

**Done when** `mere/Cargo.toml` passes `cargo test --workspace` headlessly with
zero Cambium, Genet, Scenograph, Graphshell or Wgpu packages in
`cargo metadata`, and donor copies are retired.

### P4. Establish `mere/presentation/` and move Mere views, canvas and ports

1. Decouple `distillery/crates/athanor` (to `turnstone`) and `distillery`'s
   `flora_social_receipt` `gemot` dev-dependency first (see
   [stack consolidation S6](2026-12-26_stack_consolidation_plan.md)) so
   `mere/presentation/ -> esp` introduces zero `mere <-> distillery` loop.
2. Create `mere/presentation/Cargo.toml` (`exclude = ["presentation"]` in
   `mere/Cargo.toml`) using relative `path = "../../crates/..."` dependencies
   into `mere`'s root crates, and move `incipit`, `mere-cartography`, `platen`,
   `mere-view`, `mere-overmap`, `mere-host`, `domain-store`, `mere-cli` and
   `mere-panel` with preserved history.

**Done when** `mere/presentation/Cargo.toml` passes `cargo check --workspace --all-targets`
without any `[patch."https://github.com/merely-made/mere.git"]` table and
`measure_repo_graph.ps1` reports zero loops involving `mere`.

### P5. Invert Djinn into Armillary and split `mere-resident`

1. Move S1 to S6a of [resident_split_plan](2026-11-05_resident_split_plan.md)
   plus `release-gateway` hosting (`resident_releases.rs`) to their domain
   owners (Distillery, Dramatis, Gemot/Murm, Eidetic, Armillary).
2. Make `app_broker` payload-agnostic over `ostiary` CBOR frames and lift the
   generic `djinn` daemon, offer/route registry, supervisor, in-process duplex
   connector and `djinn-testkit` into `armillary`.
3. Package Mere's reservoir, personal-sync host and Mere routes as Mere's
   runtime-negotiated Djinn provider in `mere/presentation/`.

**Done when** `armillary` builds and tests `djinn` and `djinn-testkit` with zero
dependencies on `mere`, `graphshell`, `cambium`, `distillery` or `gemot`, and
`mere-resident` is retired from `graphshell`.

### P6. Settle remaining host packages and documentation ownership

1. Move `mere-moot`, `community-list` and `release-gateway` per Q1, and move
   `mere-fetch`, `mere-ipfs-reader`, `smolweb-gateway` and `friend-reads` per Q2.
2. Move Mere-owned design docs from `design_docs/graphshell_docs/` to
   `mere/design_docs/` with updated path citations (`DOC_POLICY.md` §4, §5).

**Done when** `grep -c 'merely-made/mere' Cargo.toml host/Cargo.toml` prints `0`
and `prek run --all-files` passes in `graphshell` and `mere`.

## Findings

- 2026-12-26: `[Measured]` On `origin/main` (`98a90886e`), `graphshell` holds
  65 Cargo packages (8 in `crates/`, 57 under `host/` after P0 to P4 runtime
  probes were deleted on `main` and `domain-store`, `community-list`,
  `friend-reads` and `wasm-tests` were added).
- 2026-12-26: `[Measured]` `incipit-graph`, `incipit-session` and
  `graphshell-rdf-trail` add zero new family repository dependencies to
  `mere/Cargo.toml`.
- 2026-12-26: `[Measured]` In `host/crates/graphshell/graphshell-host/Cargo.toml`,
  `mere-overmap` is enabled only by `mere-host`, and `dep:pandect` in `native`
  has zero `pandect::` imports in any `native`-gated module. Extracting
  `mere-host` eliminates `graphshell-host -> mere-overmap -> graphshell-door`.
- 2026-12-26: `[Measured]` Moving `mere/presentation/` (`-> esp`) before
  moving `distillery/crates/athanor` (`-> mere, pandect, incipit-graph`) and
  `mere-resident -> release-gateway` (`-> gemot-site`, while `gemot -> mere`)
  would otherwise create `mere <-> distillery` and `mere <-> gemot` repo loops.
- 2026-12-26: `[Measured]` Per
  [Graphshell audited code: keepers and cruft](<../../Graphshell audited code keepers and cruft.md>),
  `mod-targets` (MP8) and `ux-events` (D39) are intentional keepers, and
  `block-host` + `authority-host` are ruled to merge into `app-host` (D52).

## Progress

- 2026-12-26: Audited all `origin/main` manifests and cross-repository edges;
  drafted P1 to P6 alongside `2026-12-26_stack_consolidation_plan.md`.
