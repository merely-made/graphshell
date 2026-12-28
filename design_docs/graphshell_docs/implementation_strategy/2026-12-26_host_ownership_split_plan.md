# Host ownership split: Mere presentation, generic Djinn and a slim Graphshell

**Status: plan, 2026-12-28.** [Stack consolidation D1](2026-12-26_stack_consolidation_plan.md#decisions)
settles the application, gateway and reader destinations. Q3 and Q4 remain
open for this split. Nothing has moved. S7 still depends on the cuts below.

After the [Cambium](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
and Scenograph repository splits, the initial 2026-12-26 snapshot (`98a90886e`)
held 65 Cargo packages across two workspace roots, pulling 16 sibling Git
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

This plan separates responsibilities before the Graphshell/Cambium
merge in [2026-12-26_stack_consolidation_plan.md](2026-12-26_stack_consolidation_plan.md):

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

## Working premises for the simulation

Q2 settles the four reader destinations. The broader workspace boundary
and the broker design below remain proposals.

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

Illustrative layout after P6, before S10a. The ledger covers domain providers:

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
    # Q2: mere-fetch, mere-ipfs-reader, smolweb-gateway and friend-reads also belong in this workspace
    ports/
      domain-store/
      mere-cli/
      mere-panel/

graphshell/
  Cargo.toml                       # Contract root: chirograph, graphshell-client, graphshell-endpoint,
                                   # hest, script-wire, script-witgen, vector-sheet (tinct leaves in stack S5a)
  host/
    Cargo.toml                     # Generic session/door hosting and Wasm/Lua guest hosts

armillary/
  Cargo.toml                       # armillary, apparatus-core, ostiary, peer-facts, djinn, djinn-testkit
```

### Package disposition across `graphshell/host`

| Current package(s) | Destination | Notes |
| --- | --- | --- |
| `incipit-graph`, `incipit-session`, `graphshell-rdf-trail` | `mere/` (root workspace) | `[Inferred]` Headless target; adds zero new family repository dependencies to `mere/Cargo.toml`. |
| `incipit`, `mere-cartography`, `platen`, `mere-view`, `mere-overmap`, `domain-store` | `mere/presentation/` | Graphical views, arrangements and shared Mere domain store over `../crates/*`. |
| `graphshell-host` (Mere features) | `mere/presentation/crates/mere-host` | `mere-host`, `live-view`, `board`, `board-gpu`, `coop`, `goal-surface*`, `link-inspection`, `pinned-shacl`, `mere-query`, `clip`, `page-markup`, `product`, `projection-dynamics`. |
| `graphshell-host` (generic) | `graphshell/host/` | `admission`, `webrtc-join`, `webrtc-session`, `native`, `custody-client`, `carrier`, `endpoint_catalog`, `projection_host`, `session_loop`, `view`, `resume`, `sessions`, `canary`, `accessibility`. Zero `mere.git` dependencies. |
| `graphshell-door`, `graphshell-dramatis-pane`, `graphshell-client-tests` | `graphshell/host/` | `graphshell-client-tests` switches its one `incipit::Shelfmark*` import to `chirograph::shelfmark`. |
| `mere-cli`, `mere-panel` | `mere/presentation/ports/` | Pure Mere ports over `mere-host`, `mere-view`, `mere-overmap` and `pandect`. |
| `mere-resident`, `djinn-testkit` | Split across `armillary`, domain owners and `mere/presentation/` | Generic broker/daemon and `djinn-testkit` to `armillary`; S1 to S5 and `release-gateway` hosting to Distillery, Dramatis, Gemot/Murm and Eidetic; Mere reservoir/sync provider to `mere/presentation/`. |
| `mere-moot`, `community-list` and guests; `release-gateway` | Turnstone for the applications; Gemot for the gateway (Q1) | Conditional on removing **all** Gemot bindings from the Mere provider, including clip and site types. |
| `mere-fetch`, `mere-ipfs-reader`, `smolweb-gateway`, `friend-reads` | `mere/presentation/` (Q2) | Retain current hooks. Inker with hooks unchanged fails the all-edge test. |
| `script/*`, `wasm-tests`, `mod-targets`, `settings-wit`, `graphshell-wasi-pane` | Modeled in `graphshell/host/` then `cambium` (Q3 open) | Keep `mod-targets` (mod-projects MP8) and merge `block-host` + `authority-host` into `app-host` features per engine-split D52 after severing `authority-host`'s `incipit-graph` helper. |
| `mere-registry`, `ux-events`, `sheet-leaf` | `graphshell/host/` then `cambium` (modeled for `ux-events`, Q4 open) | Keep `ux-events` (engine-split D39) after decoupling its `incipit-graph` import; extract the theme conversions from `sheet-leaf` to Mere presentation. |
| `host/testing/guest-runtime-p7/*` | Archive or retire | P0 to P4 and `wasmtime-async-p1` are already retired on `origin/main` (`98a90886e`). |

See the [Q1–Q9 table](2026-12-26_stack_consolidation_plan.md#review-choices).
Q1 and Q2 set the P6 destinations. The simulation keeps the script hosts
and uses generic addresses for `ux-events`. Those assumptions do not settle
Q3 or Q4.

## S7 dependency ledger (2026-12-28)

This is the placement model for P5, **not** a new split plan. The
[November resident plan](2026-11-05_resident_split_plan.md) owns D1–D7,
its per-owner tests and the open S6 sync choices. Here `S1–S6a` prefixed
“resident” refer to that plan, not the stack steps. The model preserves
those decisions; new adapters and package boundaries are **inferred**.
The generic daemon is a proposal, not a transfer of graph authority.

### Resident entries and receiving pieces

**Measured:** `host/ports/mere-resident/Cargo.toml` has 54 normal, 9
optional and 19 dev family declarations. The review's 81 counts dependencies
on **other** packages: 61 external entries across 13 repositories plus 20
Graphshell-local ones. The 82nd is the dev self-reference for fixture
features. Counting Graphshell as a home gives 14. Keep both normal and
dev declarations even where the package is the same. The registry
declarations for `p2mere-core` (normal and dev) and `p2mere-store` count.
`cambium-dialog` is an explicit Git dependency despite its location under
`support/patches`.

**Conditional mapping.** Letters identify separate crate nodes in
`measure_repo_graph.ps1`, not approved package names. Plus signs mean both
pieces need the binding; count the original declaration only once. New
internal edges and runtime-only connections are specified below.

| Key | Simulated crate → repository | What it takes |
| --- | --- | --- |
| P | `mere-provider` → `mere/presentation` | Reservoir, replica, typed door and host adapters, inference composition, graph-specific acceptance, diagnostics and embedded composition |
| G | `site-provider` → `gemot` | Site publication, clip formats, release serving and gateway bindings; separate from the Q1 applications |
| A | `djinn` → `armillary` | Extend the existing crate under `armillary/crates/djinn` with generic brokerage, supervision and event output; move `djinn-testkit` beside it |
| C | `compute-endpoint` → `distillery` | Graph-free sensing and signed endpoint protocol, modeled separately from the provider even if implemented as Distillery modules |
| I | `identity-policy` → `dramatis` (Eidetic after stack S2) | Vault lock signals, dialog policy and native presence |
| R | `micron-carriage` → `murm` | Off-by-default NomadNet transport |
| B | `blob-custody` → `eidetic` | Generic lease/claim and migration logic. Takes **zero** concrete family backends; P supplies them. |
| T | `resident-tests` → `mere/presentation` | Fixture and integration harness; the old dev self-edge becomes T → P |

| Kind | Receivers | Entries | Resolved package names |
| --- | --- | ---: | --- |
| normal | P | 30 | `apparatus-core`, `djinn`, `cambium-dialog`, `distillery`, `custody-wire`, `gaz`, `insigne`, `sporran`, `eidetic`, `periplus`, `authority-host`, `friend-reads`, `graphshell-door`, `incipit`, `incipit-graph`, `incipit-session`, `mere-overmap`, `mere-registry`, `smolweb-gateway`, `mere-pageload`, `catchment`, `mere`, `mere-checkout`, `mere-facts`, `mere-projects`, `mere-records`, `pandect`, `p2mere-core`, `p2mere-store`, `scenograph` |
| normal | P+A | 2 | `armillary`, `peer-facts` |
| normal | P+G+A | 1 | `ostiary` |
| normal | P+C | 2 | `mere-mesh`, `notochord` |
| normal | P+G | 12 | `castellan-client`, `muniment`, `stickleback`, `gemini-protocol`, `chirograph`, `graphshell-endpoint`, `graphshell-host`, `murm-holder`, `murm-resolve`, `murm-sync`, `sceno`, `scenotime` |
| normal | P+I | 1 | `dramatis` |
| normal | P+G+I | 1 | `dramatis-resident` |
| normal | P+G+C+I | 1 | `personae` |
| normal | P+G+C | 1 | `mere-transport` |
| optional | P+I | 1 | `castellan` |
| optional | P | 3 | `djinn-custodian`, `mere-ontology`, `murm-webrtc` |
| normal | G | 3 | `gemot-site`, `gemot-site-host`, `release-gateway` |
| optional | G | 4 | `gemot`, `errand`, `scroll-protocol`, `murm-tor` |
| optional | R | 1 | `retinue` |
| dev | T | 19 | `mere-resident`, `mere-mesh`, `esp`, `castellan`, `authority-host`, `djinn-testkit`, `insigne`, `djinn-custodian`, `graphshell-client`, `mere-overmap`, `graphshell-endpoint`, `graphshell-door`, `djinn`, `ostiary`, `castellan-client`, `mere-view`, `p2mere-core`, `stickleback`, `scenotime` |

Resolve aliases before comparing. In particular `kernel` = `incipit-graph`,
`registry` = `mere-registry`, `personal-facts` = `mere-facts`, `page-load` =
`mere-pageload`, `mesh` = `mere-mesh`, `site-model` = `gemot-site`, `site-host` =
`gemot-site-host`, `light-file-dialog` = `cambium-dialog`, `transport` =
`mere-transport`, `webrtc-carrier` = `murm-webrtc` and `p2panda-{core,store}` =
`p2mere-{core,store}`. `-Mode resident` prints the alias, current repo and
receivers per entry. A missing, added or reclassified declaration fails
the split simulation until reconciled. The ledger tracks package/kind,
not the complete Cargo feature closure.

**Controls:** `-Resident mere` and `-Resident armillary` move the assembly
with all original edges and callers intact, **instead of** constructing the
pieces. Both fail. `-Resident sites` keeps the assembly in Mere, moves only
the four Gemot-facing bindings to G and duplicates G's other inputs,
including optional Retinue. That also breaks the cycle. It is a diagnostic
for necessity, not a disposition for D1–D7. Each control holds the rest
of the host split fixed.

**New links:** P → `mere-host`, B, I and C; G → R (optional);
`mere-host` → generic `graphshell-host` and optional Cambium. P → A uses
the existing Djinn dependency. G and P register separately with A. The
broker accepts and forwards admitted frames over Ostiary, not linked
provider types. Use the same message boundary over a duplex stream when
embedded. P never imports G just to start it. Unsupported offers and
unavailable providers must be refused rather than silently using local
authority. Pandect retains open, durability and close authority.

**Incoming edges:** redirect the normal `domain-store` caller
(`host/ports/domain-store/src/{attached,lib,sessions,versions}.rs`) and
Cleromancy's normal use to P. Rebind their fixtures and the dev users
in `cleromancy/Cargo.toml`, `host/ports/community-list`, Isocosm's
`crates/campaign-sharing`, Knot Editor's `crates/{knot-editor,knot-versions}`,
Signalman's `apps/signalman-desktop`, Turnstone's root and `ports/graphshell`,
and Woodshed's `crates/woodshed-genet`. The model redirects these to P,
not A. Preserve the `passphrase-fd` and `test-fixtures` test configuration.

### Resident cuts to implement

**Measured uses, inferred cuts.** Paths here are relative to
`host/ports/mere-resident/src/`; `tests/all/` is relative to the package root. The four G-facing imports
are independently fatal: restoring **any one** on P restores Mere ↔ Gemot
through `gemot/crates/community-records`. A manifest edit alone cannot
remove these types from signatures, modules or tests.

| Edge to remove or prevent | Current code | Required change for this placement |
| --- | --- | --- |
| P → `gemot` | `moot_site.rs` (`gemot::moot`) | Resident S3/D3: move policy, bindings, Scroll/Errand serving and tests to G. This is not the `mere-moot` application. |
| P → `gemot-site-host` | `resident_site.rs` (`Publication` and `handoff`); `moot_site.rs` tests | G opens and serves publications. Return status and opaque handles to P. Move `tests/all/published_site.rs` with the typed fixture. |
| P → `gemot-site` (publication) | `bin/djinn_moot_site.rs`, `moot_site.rs`, `resident_site.rs`, `resident_releases.rs` | G owns snapshots, site bindings, editions and format validation. Separate P's store leases from G's snapshot processing. |
| P → `gemot-site` (clip and named types) | `door/{browser_carrier,clip_keeping,clip_signing,dramatis_identity,link_unlocks,resident_identity}.rs`, `resident_holder/own_devices/paired.rs` | Move clip encoding, address/lock types, signing requests and format-specific limits to G. Replace typed `ResidentIdentity` arguments with admitted requests; keep authority checks and graph-device selection in P. Move `door/{clip_keeping,clip_signing,link_unlocks}/tests.rs` too. |
| P → `release-gateway` | `resident_holder.rs` (`Gateway`, `Shelf`, `Route`, listener policy), `resident_holder/onion.rs` | G owns HTTP/Tor serving, not just `resident_releases.rs`. Separate `PersonalSyncHost` and paired-device access from serving. Move direct gateway/site tests `tests/all/{release_onion,release_publish,release_web}.rs` to G or exercise via the wire from T. |
| A → `chirograph`, `graphshell-door`, `graphshell-host`, `castellan-client` | `door/app_broker.rs` (concrete wire aliases, session loop, catalog, grants), `door/projection_offers.rs` (provider messages, custody route) | Keep typed decoding, consent and admitted sessions with the provider. Use Ostiary framing, route identifiers, deadlines and opaque payloads in A. Do not move the current broker module wholesale. |
| A → P, Dramatis or Distillery | `bin/djinn.rs` constructs `MereRoutes`, `Keeper` and `ResidentDistillery`; `supervisor.rs` imports `SupervisedAppSettings`; `embedded_reservoir.rs` creates the broker | A accepts plain launch parameters and registrations. P owns actual product startup, route grants, names and settings conversion. Keep installed and embedded paths equivalent. |
| A → `mere-registry` | `resident_events.rs` imports `LifecycleDiagnostics`; `resident_events/diagnostics.rs` reads registry observations | Resident S6a/D6: extract only the writer and lifecycle record; inject the diagnostics sink. Preserve event bytes and P's status reader. |
| I → `cambium-dialog` | `identity_ui.rs`, `tests/all/{native_confirmation_windows,passphrase_change}.rs`; `identity_ui/windows_presence.rs` uses Castellan and Personae | Resident S2/D2: I owns dialogs, presence and `lock_triggers/host.rs`. Inject the toolkit backend from P; moving the backend dependency to merged Eidetic creates a Cambium loop. |
| B → `mere-transport` and B → P | `resident_blobs.rs` uses `BlobStore`, `BlobScope`, `BlobReadAuthorizer`, `crate::settings` and `DomainMediaCache` | Resident S4/D4: B controls leases, owner checks and verified migration through a backend interface. P supplies Murm's store, settings and media cache. Keep graph verification in `sync/transfer_staging.rs`. A direct transport dependency loops with Murm. |
| C → P | `conditions.rs`; `resident_inference/mesh_discovery.rs` uses `ListedKeys`, `PersonalSyncHost` and `compute_space` | Resident S1/D1 and S5/D5: move sensing and the packet/signature/framing code down. Inject listed-reader facts. `Bridge`, `StageNetwork`, `resident_inference.rs` and `resident_inference/personal.rs` stay in P. Keep P's real Distillery and Mesh edges. |
| R → G and direct P/G → `retinue` for this binding | `micron_site.rs` imports site persistence and Retinue; `moot_site.rs` includes the module by path and uses `retinue::request::Request` and path hashing | Resident S3/D3: R accepts caller-supplied state and dispatches neutral requests; G supplies publication responses. Move Retinue-specific parsing/hashing to R. Preserve the license gates; do not import G from Murm. |

Resident S6's generic sync candidates remain **open**. Personal replica,
graph keys, reader decisions, staging and roster reconciliation stay with P.
D7's [key-lane plan](2026-11-06_key_lane_plan.md) owns key carriage; this
simulation neither changes its protocol nor treats S6 as completed. The old
simulation also discarded `mere-pageload` (`friend_reading.rs` and
`door/page_reads.rs`), `esp` (`tests/all/inference_route.rs`), the dialog
dependency and both Mesh entries. They are counted above, not assumed gone.

### Other assumed cuts, independent of the resident

`-Mode resident` lists these declarations by kind. `-Mode cuts` restores
each package pair separately after the combined S10 run. For the following
table, **O** = optional, **D** = dev, **N** = normal. The first ten rows
are all 14 entries transferred from `graphshell-host` to `mere-host`;
paths there are relative to `host/crates/graphshell/graphshell-host/src/`.
This includes current graph dependencies and local ones that **become**
Mere edges in P3/P4. Keep the generic crate below its adapter.

| From → target | Kind | Current use and cut |
| --- | --- | --- |
| `graphshell-host → mere` | O+D | `document_checkpoint.rs`, `coop/mod.rs`, `page_markup.rs` and `connection_answer/tests.rs`: take graph checks, markup and fixtures with their types. |
| → `mere-shacl` | O | `pinned_shacl.rs`: take validation and the non-Wasm feature. |
| → `pandect` | O | `lib.rs` type aliases, `coop/mod.rs`, `document_checkpoint.rs`: bind explicitly on the adapter, not through generic `native`. |
| → `incipit` | O | `live_view.rs`, `clip.rs`, `connection_answer/mod.rs`, `product.rs`: move the view and product bindings. |
| → `incipit-graph` | O+D | `coupling_edit.rs`, `goal_surface/facts.rs`, `coop/attached_tests.rs`: move kernel operations and fixtures. |
| → `incipit-session` | O+D | `local_locations.rs`, `coop/mod.rs`, `coop/tests.rs`: move session registration and tests. |
| → `mere-cartography` | O | `board.rs`, `projection_dynamics_compare.rs`, `projection_compare/slots.rs`, `presentation_binding.rs`: split board and dynamics from generic projection. |
| → `mere-overmap` | O | `mere_host.rs` and `session_item.rs`: move saved-view bindings. |
| → `esp` (Distillery) | O | `goal_surface/model_path.rs`: move goal model loading. Restoring it closes Cambium ↔ Distillery. |
| → `mere-gather` (Inker) | O+D | `clip.rs`, `goal_surface/provider.rs`, `goal_surface/surface_tests.rs`: move with callers. **Not loop-critical**; restoring it alone leaves zero. |
| `authority-host → incipit-graph` | N | `host/crates/script/authority-host/src/lib.rs` and `tests/feed.rs`: move graph encoding and test; pass an encoded feed to the generic host. |
| `graphshell-client-tests → incipit` | D | `host/crates/graphshell/graphshell-client-tests/tests/shelfmark.rs`: import `chirograph::shelfmark` directly. |
| `sheet-leaf → mere-cartography` | O | `host/crates/views/sheet-leaf/src/surface_theme.rs`: move `from_surface`, `ground_of` and `surface_of` to the upper adapter. |
| `ux-events → incipit-graph` | N | `host/crates/system/ux-events/src/ux_observability.rs` (`SurfaceId` and `NodeKey`), `ux_diagnostics.rs` and `ux_probes/tests.rs`: abstract addresses or move the crate (Q4). |
| `scenograph → mere-curation` | N | `scenograph/crates/scenograph/src/swatch.rs` imports `SubgraphSpec` and test `SubgraphKind`. Invert query payloads before moving curation. |

Restoring any one of the Mere-facing pairs above in the joint run yields
`cambium, distillery, mere`. Also move the target-specific and dev entries
and gated examples; a single test dependency can fail the all-edge gate.
Q2 keeps the four readers in Mere presentation with `pandect`,
`mere-transport` (optional and dev) and `retinue` intact. Those are **not**
assumed cuts in this revision.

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
   move `settings-wit` under `host/crates/script/`, and keep the
   `tincture` alias on Netrender Git main after stack S5a.
4. Sever single-site Mere couplings in non-Mere crates:
   - `graphshell-client-tests`: import `Shelfmark*` from `chirograph::shelfmark` instead of `incipit`.
   - `authority-host`: move `encode_graph_feed(&kernel::graph::Graph)` to
     `incipit-graph` (or `mere-host`), then fold `block-host` and
     `authority-host` into `app-host` features per engine-split D52.
   - `sheet-leaf`: move the three `surface_theme.rs` conversions to the
     Mere adapter above both types.
   - `ux-events`: parameterize or move its `incipit-graph` envelope type per Q4.

**Done when** `cargo test --workspace` and `cargo clippy --all-targets` pass in
both `graphshell` roots, `cargo metadata --manifest-path host/Cargo.toml` shows
zero `mere*`, `incipit*` or `cartography` dependencies on `authority-host`,
`sheet-leaf` and `graphshell-client-tests`, and `prek run --all-files` passes.

### P2. Split `mere-host` out of `graphshell-host` in place

1. Remove `dep:pandect` from `graphshell-host`'s `native` feature only
   after making `coop` activate Pandect for its `GraphSession` alias. Transfer
   the four dev bindings and tests in the ledger, including `gather`.
2. Extract `mere_host*`, `coupling_edit`, `document_checkpoint*`, `handlers`,
   `resident_host`, `session_item`, `live_view`, `board*`, `coop/*`,
   `goal_surface/*`, `link_inspection/*`, `access_inspection`,
   `field_inspection`, `pinned_shacl/*`, `query_host*`, `clip`, `page_markup`,
   `connection_answer`, `product` and the dynamics adapters into a new
   workspace member `mere-host`.
3. Keep `accessibility`, `admission`, `canary`, `carrier`, `endpoint_catalog`,
   `invitation`, `lifecycle`, `live_endpoint`, `network_carrier`,
   `policy_projection`, `projection_host`, `resume`, `session_loop`,
   `session_notices`, `sessions`, `signaling`, `view`, `webrtc_door`,
   `webrtc_join`, `webrtc_session` and `wire` in `graphshell-host`.
4. Repoint Mere-feature callers (`mere-resident`, `mere-cli`, `turnstone`,
   `cleromancy`, `knot-editor`, `isocosm`, `merelyllc.com`) to `mere-host`.

**Done when** `cargo metadata --manifest-path host/Cargo.toml` shows zero
direct bindings on `graphshell-host` to the ten ledger targets (the
`mere-transport` package belongs to Murm and remains allowed), and loopback plus sibling consumer checks pass.

### P3. Return headless interactive graph crates to `mere/`

1. Generalize `scenograph`'s swatch scope payload so `scenograph` drops
   `mere-curation`, and move `mere-curation`, `incipit-graph`, `incipit-session`
   and `graphshell-rdf-trail` into `mere/Cargo.toml` with preserved file history.
2. Use the overlap handoff sequence from
   [cambium_split_plan](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
   across `cleromancy`, Turnstone's relocated Athanor, `knot-editor`, `turnstone`,
   `woodshed`, `signalman/apps/signalman-records/authority-guest` and `graphshell/host`.

**Done when** `mere/Cargo.toml` passes `cargo test --workspace` headlessly with
zero Cambium, Genet, Scenograph, Graphshell or Wgpu packages in
`cargo metadata`, and donor copies are retired.

### P4. Establish `mere/presentation/` and move Mere views, canvas and ports

1. Decouple `distillery/crates/athanor` (to `turnstone`) and `distillery`'s
   `flora_social_receipt` `gemot` dev-dependency first (see
   [stack consolidation S6](2026-12-26_stack_consolidation_plan.md)) so
   `mere/presentation/ -> esp` introduces zero `mere <-> distillery` loop.
2. Create `mere/presentation/Cargo.toml` (`exclude = ["presentation"]` in
   `mere/Cargo.toml`) using workspace-relative `path = "../crates/..."` declarations
   into `mere`'s root crates, and move `incipit`, `mere-cartography`, `platen`,
   `mere-view`, `mere-overmap`, `mere-host`, `domain-store`, `mere-cli` and
   `mere-panel` with preserved history.

**Done when** `mere/presentation/Cargo.toml` passes `cargo check --workspace --all-targets`
without any `[patch."https://github.com/merely-made/mere.git"]` table and
the root still passes its headless checks. Check the repository loop gate
**after** P5/P6; the resident and host may still point back during overlap.

### P5. Invert Djinn into Armillary and split `mere-resident`

1. Apply the [resident plan](2026-11-05_resident_split_plan.md) decisions
   using the ledger above, including the current backend and cache adapters.
   Keep its S6 sync forks open. Move the G-facing tests with their types.
2. Separate typed provider and custody handling from generic admission,
   lifecycle output, supervision and duplex transport. Extend Armillary's
   existing Djinn and move the testkit; migrate the caller bindings to P.
3. Exercise the same admitted routes in embedded and separate-process
   runs, including refused routes, missing providers, lock and restart.

**Done when** the November owner tests pass, Armillary builds and tests
`djinn` and `djinn-testkit` without provider, toolkit or custody dependencies,
the Mere provider has zero Gemot imports even in tests, and the current
assembly is retired. Re-run the graph on real manifests after P6. The
simulation's three-repository S7 loop is conditional on P1–P6 together.

### P6. Settle remaining host packages and documentation ownership

1. Move `mere-moot` and `community-list` with their guests to Turnstone and
   `release-gateway` to Gemot (Q1). Move `mere-fetch`, `mere-ipfs-reader`,
   `smolweb-gateway` and `friend-reads` to `mere/presentation` with hooks intact (Q2).
2. Move Mere-owned design docs from `design_docs/graphshell_docs/` to
   `mere/design_docs/` with updated path citations (`DOC_POLICY.md` §4, §5).

**Done when** `measure_repo_graph.ps1 -Mode baseline` shows zero outgoing
Graphshell edges to Mere, Gemot, Distillery or Retinue, all active roots
resolve moved packages from the intended homes, and `prek run --all-files`
passes in Graphshell and Mere.

## Findings

- 2026-12-26: `[Measured]` On `origin/main` (`98a90886e`), `graphshell` holds
  65 Cargo packages (8 in `crates/`, 57 under `host/` after P0 to P4 runtime
  probes were deleted on `main` and `domain-store`, `community-list`,
  `friend-reads` and `wasm-tests` were added).
- 2026-12-26: `[Simulated]` `incipit-graph`, `incipit-session` and
  `graphshell-rdf-trail` add zero new family repository dependencies to
  `mere/Cargo.toml`.
- 2026-12-26: `[Measured]` In `host/crates/graphshell/graphshell-host/Cargo.toml`,
  `mere-overmap` is enabled only by `mere-host`, and `dep:pandect` in `native`
  has zero `pandect::` imports in any `native`-gated module. [Inferred] Extracting
  `mere-host` eliminates `graphshell-host -> mere-overmap -> graphshell-door`.
- 2026-12-26: `[Conditional]` Moving `mere/presentation/` (`-> esp`) before
  moving `distillery/crates/athanor` (`-> mere, pandect, incipit-graph`) and
  `mere-resident -> release-gateway` (`-> gemot-site`, while `gemot -> mere`)
  would otherwise create `mere <-> distillery` and `mere <-> gemot` repo loops.
- 2026-12-26: `[Measured]` Per
  [Graphshell audited code: keepers and cruft](<../../Graphshell audited code keepers and cruft.md>),
  `mod-targets` (MP8) and `ux-events` (D39) are intentional keepers, and
  `block-host` + `authority-host` are ruled to merge into `app-host` (D52).

- 2026-12-28: [Measured] The ledger reconciles all 82 declarations including
  self. `resident_blobs.rs` now binds the graph media cache, and
  `identity_ui.rs` uses the Cambium fork. Both require adapters under D2/D4.
  [Conditional] The 2026-12-26 native Pandect cleanup is insufficient on
  its own: Co-op uses it through `src/lib.rs` and `src/coop/mod.rs`.

## Progress

- 2026-12-26: Audited all `origin/main` manifests and cross-repository edges;
  drafted P1 to P6 alongside `2026-12-26_stack_consolidation_plan.md`.
- 2026-12-28: Reconciled the split with resident D1–D7, mapped callers,
  dependencies and source cuts, and ran the intact and split simulations
  recorded in the [stack receipts](../../archive_docs/receipts/2026-12-26_stack_consolidation_plan_receipts.md).
- 2026-12-28: Applied stack consolidation D1 to P6. The resident plan's
  outstanding sync choices are unchanged.
