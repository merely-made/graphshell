# Stack consolidation plan receipts

> **2026-12-28 editorial note: informed, not independent.** The draft
> below already includes the Uxtree inversion and Script Didge move from
> the critique. Its original heading and text are preserved verbatim.
> Agreement is not corroboration. The December 26 S7 and later outcomes
> below were conditional on dropped edges, even where not labeled. The
> [review rerun](#2026-12-28-review-rerun) supersedes them.

## 2026-12-26: Blind draft (saved unedited before measurement)

Written from `mere/design_docs/TERMINOLOGY.md`, application responsibilities in
`.agents/AGENTS.md`, and the four valid reasons for a repository boundary
(upstream fork history, distinct license, distinct external audience or
release, or an isolated heavy toolchain), before building or reading the
measured manifest graph.

### Clean-sheet repository layout

1. **Upstream forks (separate for upstream Git history):**
   - `bole`, `vano`, `didgeridoo`, `p2mere`.
2. **License-isolated radio transport (separate for Reticulum licensing):**
   - `retinue`: radio, LXMF and mesh transport libraries only. Application UI
     (`signalman`) leaves so the transport repository stays free of UI and
     upstream peer domains.
3. **Heavy native browser-producer bridges (separate for non-Rust toolchains):**
   - `browser-bridges` (or `wgpu-weld` / `wgpu-graft`): Chromium/CEF C++/CMake
     (`weld`) and external Servo texture bridging (`graft`), kept apart so pure
     Rust builds avoid C++/CEF/Servo toolchains.
4. **Pure-Rust rendering and visual primitives (`netrender`):**
   - `netrender` (wgpu device, Vello, paint lists), `tinct` (OKLCH seed-to-palette
     derivation), `emblem` and `pictograph` (IconVG codec and deterministic faces),
     and renderer-free surface-frame handoff contracts (`webcue`, `wgpu-cue`,
     `document-session-api`, `genet-host-api`, `source-splice`).
5. **Execution, observation and local resident broker (`armillary`):**
   - `armillary` actors and tasks, `apparatus-core` observations, `ostiary`
     local admission protocol, and the generic `djinn` supervisor and route
     broker (separate standalone audience, zero crypto or UI dependencies).
6. **Identity, custody, durable memory and replicated spaces (`eidetic`):**
   - One trust and persistence repository uniting `muniment`, `codicil` /
     `eidetic`, `chartulary`, `stickleback`, `servitor`, `proofs`, `personae`,
     `insigne`, `castellan`, `sporran`, `notochord`, `gaz`, `gazette` and
     developer governance tools (`house`, `responsa`). Signed memory and
     identity custody define each other in `TERMINOLOGY.md`; neither has a
     separate license or toolchain. UI projection (`dramatis-surface`) moves up.
7. **Peer exchange and governed communities (`gemot`):**
   - One peer and commons repository uniting `murm` (carriers, `murmurs`,
     `coop`, holder, sync) and `gemot` (`moots`, `mootholds`, `Standing`,
     `Tulpa`, `FLORA`, community sites) over Stickleback, with optional
     `retinue` behind an off-by-default feature and `mere-moot` in an optional
     `presentation/` workspace (or in Turnstone).
8. **Native web and document render engine (`genet`):**
   - Servo-derived wgpu DOM/CSS/layout/JS engine, `ortet` raw host, `fleece`
     DOM extractor, and Genet's Cue/Servo surface adapter (separate for engine
     scale, compile weight and standalone embedder audience).
9. **Document acquisition, smolweb protocols and reader routing (`inker`):**
   - `errand` wire protocols (at the bottom, zero UI or engine deps), `nematic`
     protocol-faithful readers, `illume` lexer, `page-load`, `fetch` (cookie
     and profile stores injected via trait), `smolweb-gateway`, `gather`,
     `inker` reader/producer registries, `document-canvas`, `document-lanes`,
     and `scrying` OS-webview adapter.
10. **UI, scenes, motion and application composition (`cambium`):**
    - Headless contracts workspace: `chirograph`, `graphshell-endpoint`,
      `graphshell-client`, `hest`, `vector-sheet`, `script-wire`,
      `script-witgen`, `sceno`, `scenotime`, `seiche` / `conatus`.
    - Framework workspace: `meristem`, `cambium`, `cambium-rootstock`,
      `cambium-desktop`, `cambium-web`, `sprigging`, `sheet-leaf`, `backstep`,
      `workbench`, `tabard`, `uxtree` (inverted so `inker` implements its trait
      rather than `uxtree` importing `inker`), `scenograph` (generic swatch
      queries without `mere-curation`), `scenomise`, `sceno-backdrops`, `pelt`,
      `graphshell-door`, generic `graphshell-host`, Wasm/Lua guest hosts
      (`script/*`, `script-didge`), and `dramatis-surface` / `dramatis-pane`.
11. **Linked-data engine, graph kernel and graph presentation (`mere`):**
    - Headless root workspace: `mere`, `mere-ontology`, `mere-rdfc`,
      `mere-shacl`, `catchment`, `pandect`, `checkout`, domain facts/projects,
      `incipit-graph` (`kernel`), `incipit-session`, `rdf-trail`, `mere-curation`.
    - `presentation/` workspace: `incipit` (`forme`), `mere-cartography`,
      `platen`, `mere-view`, `mere-overmap`, `mere-host`, Mere's Djinn provider,
      `mere-cli`, `mere-panel`.
12. **Applications and domain products (top of DAG, never linked by libraries or each other):**
    - `turnstone`, `knot-editor`, `cleromancy`, `woodshed`, `isocosm`,
      `distillery` (headless `esp` + `mesh` + compute/decision/inference root;
      Cambium workshop and Athanor in `presentation/`), `signalman`, and sites
      (`merelyllc.com`, `mer3ly.net`).

## 2026-12-26: Fetched `origin/main` baseline and script invocations

Reproduce every measurement from the repository root with:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode baseline
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode claims
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode literal-steps -ErrandTarget inker
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode steps -Order optimal -ErrandTarget inker
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode patches
powershell -NoProfile -ExecutionPolicy Bypass -File design_docs/archive_docs/receipts/measure_repo_graph.ps1 -Mode single-consumers
```

### Fetched `origin/main` tips across `Code/repos` (2026-12-26)

`armillary bfc1742`, `bole 94f713c8`, `cambium 9a958ff7`, `cleromancy 64e6b3c`,
`didgeridoo 1ec9a9c`, `distillery b7659fb`, `dramatis 28b132b` (dirty local
`ad0e4f4` untouched), `eidetic e9ecb37` (dirty local `2ee7795` untouched),
`emblem 533868c`, `errand be0ace1`, `gemot 58e5d91`, `genet e249984df47`,
`graphshell 98a90886e` (dirty local `335510929` untouched), `inker b16be18`,
`isocosm ab1cb8df`, `knot-editor 3f52cf7`, `mer3ly.net f5cc156`,
`mere 4a0c661b2` (dirty local `bea6f7bcf` untouched), `merelyllc.com d250bff`,
`murm dc6cd56`, `netrender 5296b4472`, `p2mere 7f01bcf4`, `retinue 85c5f86e0`,
`scenograph eb7f617` (dirty local `219d79e` untouched), `seiche e63d3ed`,
`turnstone d62fd2fc` (dirty local `46684e09` untouched), `vano 98a627d0`,
`wgpu-cue 801b16e`, `wgpu-graft 7be0880`, `wgpu-scry e5b8bd5`,
`wgpu-weld cf88fbb`, `woodshed 8d59b191`.

### Baseline repository graph summary (`[patch]` excluded)

- Total directed repo-to-repo edges: `191` (`158` normal, `25` optional-only, `8` dev-only).
- Strongly connected components (`all`, `non-dev`, and `normal-only` all give `2` SCCs):

1. **SCC A (2 repos): `genet, wgpu-cue`**
   - `genet -> wgpu-cue`: `normal:[genet-cue->webcue, genet-cue->wgpu-cue]`
   - `wgpu-cue -> genet`: `normal:[cue-execution-proof->genet-cue, webcue->document-session-api]`; `optional:[cue-execution-proof->genet-presenter]`; `dev:[cue-execution-proof->genet-presenter]`

2. **SCC B (12 repos): `cambium, distillery, dramatis, eidetic, gemot, graphshell, inker, mere, murm, retinue, scenograph, seiche`**
   - `cambium -> dramatis`: `optional:[cambium->dramatis, cambium->personae]`
   - `cambium -> eidetic`: `normal:[cambium->hodograph]`
   - `cambium -> graphshell`: `normal:[cambium->hest, tabard->tinct, tabard-workshop->tinct]`; `optional:[cambium->graphshell-client, cambium->tinct, pelt-desktop->tinct, uxtree->graphshell-client]`; `dev:[cambium-desktop->tinct]`
   - `cambium -> inker`: `normal:[pelt-core->inker, pelt-core->mere-pageload, tabard-workshop->document-canvas, tabard-workshop->inker, tabard-workshop->mere-lanes, uxtree->inker]`; `optional:[cambium->illume, pelt-core->mere-lanes, pelt-desktop->inker, pelt-desktop->mere-gather, pelt-desktop->mere-lanes, pelt-desktop->scrying-engine]`; `dev:[uxtree->nematic]`
   - `cambium -> scenograph`: `normal:[cambium->sceno, cambium->sceno-backdrops, cambium->scenograph, cambium->scenomise, cambium-rootstock->sceno, projection-editor->scenograph, projection-editor->scenomise]` (+ dev)
   - `distillery -> cambium`: `normal:[distillery->cambium, distillery->surface-api]`; `optional:[mere-athanor->cambium, mere-athanor->cambium-desktop]`
   - `distillery -> dramatis`: `normal:[distillery->insigne, distillery->personae, distillery-remote-minilm-fixture->personae, mere-mesh->insigne, mere-mesh->personae]`; `optional:[distillery->castellan-client, distillery->notochord, mere-mesh->notochord]`
   - `distillery -> eidetic`: `normal:[distillery->muniment, distillery-model-probe->eidetic, distillery-model-probe->muniment, distillery-model-session-fixture->eidetic, distillery-model-session-fixture->muniment, distillery-remote-minilm-fixture->muniment, mere-mesh->mere-proofs, mere-mesh->muniment, mere-mesh->stickleback]` (+ optional `esp->eidetic, eidetic-search`, `mere-athanor->*`)
   - `distillery -> gemot`: `dev:[distillery->gemot, distillery->mien, distillery->mooting]`
   - `distillery -> graphshell`: `normal:[distillery->chirograph, distillery->graphshell-endpoint]`; `optional:[mere-athanor->chirograph, mere-athanor->incipit-graph, mere-athanor->incipit-session]`
   - `distillery -> mere`: `optional:[mere-athanor->mere, mere-athanor->pandect]`
   - `distillery -> murm`: `normal:[distillery->mere-transport, distillery->murm-sync, distillery-remote-minilm-fixture->mere-transport, distillery-remote-minilm-fixture->murm-sync, mere-mesh->murm-sync]`
   - `distillery -> scenograph`: `normal:[distillery->sceno, distillery->scenograph, distillery->scenomise, distillery->scenotime]`; `optional:[mere-athanor->sceno]`
   - `dramatis -> eidetic`: `normal:[castellan-client->eidetic, djinn-custodian->eidetic, dramatis-resident->eidetic, sporran->eidetic, sporran->muniment]`; `optional:[castellan->eidetic, gaz->muniment]`
   - `dramatis -> graphshell`: `normal:[dramatis-surface->chirograph, dramatis-surface->graphshell-endpoint]`
   - `dramatis -> scenograph`: `normal:[dramatis-surface->sceno, dramatis-surface->scenotime]`
   - `eidetic -> dramatis`: `normal:[servitor->insigne, servitor->personae, stickleback->insigne, stickleback->personae]`; `optional:[eidetic->insigne, eidetic->personae]`
   - `gemot -> dramatis`: `normal:[commons-spine/gemot/gemot-site/gemot-site-host/mien/spaces-eval -> insigne, personae]`
   - `gemot -> eidetic`: `normal:[commons-spine/gemot/gemot-site/gemot-site-host/mien/moothold/spaces-eval -> muniment, stickleback, servitor, mere-proofs, periplus, eidetic]`
   - `gemot -> mere`: `normal:[community-records->mere, community-records->mere-records]`; `dev:[community-records->mere-test-surface]`
   - `gemot -> murm`: `normal:[commons-spine->murm-sync, gemot->murm-sync, gemot-site-host->murm-resolve, mien->murm-sync]`; `optional:[gemot->mere-transport, gemot->murm-relay]`
   - `gemot -> retinue`: `normal:[gemot-site-host->retinue]`
   - `graphshell -> {cambium, distillery, dramatis, eidetic, gemot, inker, mere, murm, retinue, scenograph}` (normal) + `seiche` (optional `mere-cartography -> numen, seiche`)
   - `inker -> eidetic` (optional/dev), `inker -> graphshell` (`normal:[mere-lanes->tinct, script-didge->hest]`), `inker -> murm` (`dev:[mere-gather->mere-transport]`), `inker -> scenograph` (`dev:[script-didge->scenograph]`)
   - `mere -> dramatis` (normal), `mere -> eidetic` (normal), `mere -> murm` (`dev:[pandect->mere-transport, pandect->murm-sync]`)
   - `murm -> dramatis` (normal), `murm -> eidetic` (normal), `murm -> retinue` (`normal:[murm-i2p->truchman]`; `optional:[mere-comms->outrider, mere-comms->retinue, mere-transport->retinue, mere-transport->truchman]`)
   - `retinue -> cambium, dramatis, eidetic, graphshell, mere, scenograph, seiche` (normal) + `murm` (`optional:[signalman->mere-comms]`)
   - `scenograph -> seiche`: `normal:[sceneshifter->seiche]`
   - `seiche -> eidetic`: `normal:[numen->fieldbook]`; `dev:[seiche->state-witness]`

### Claims and corrections simulation output (`-Mode claims`)

- **Claim b (`dramatis-surface` moved out):**
  - `all`: `3` SCCs: `{genet, wgpu-cue}`, `{dramatis, eidetic}`, and **8 repos** `{cambium, distillery, gemot, graphshell, inker, mere, murm, retinue}` (`mere` stays via `pandect` dev-deps `-> murm -> retinue -> mere`).
  - `non-dev` and `normal-only`: `3` SCCs: `{genet, wgpu-cue}`, `{dramatis, eidetic}`, and **7 repos** `{cambium, distillery, gemot, graphshell, inker, murm, retinue}`.
- **Correction 1 & 4 (contract group `{document-session-api, genet-host-api, source-splice}`):**
  - To `netrender` alone: `{genet, wgpu-cue}` remains via `cue-execution-proof -> genet-cue, genet-presenter`.
  - To `inker` or `cambium`: merges `{genet, wgpu-cue, emblem}` into a **15-repo SCC** (`14` normal-only) because `genet` depends on the contract group.
  - To `netrender` + `cue-execution-proof -> genet`: `{genet, wgpu-cue}` loop disappears (`1` SCC left: the 12-repo SCC).
- **Correction 3 (`retinue`):**
  - Moving `apps/signalman*` + `apps/linkboy` alone leaves `retinue -> armillary, dramatis, graphshell (station-route -> chirograph, graphshell-endpoint, graphshell-door), p2mere, scenograph (station-route -> sceno)`.
  - Also moving `station-route`, `station-custody` and `signalman-messages` leaves `retinue` with **`0` outgoing family repo edges**.

### Literal proposed order vs reordered sequence (`-Mode literal-steps` vs `-Mode steps -Order optimal`)

- **Literal Steps 1..8 without added cuts (`-Mode literal-steps -ErrandTarget inker`):** ends with **3 SCCs** even under `normal-only`:
  1. `{genet, wgpu-bridges}` (`webcue -> document-session-api`, `cue-execution-proof -> genet-cue`)
  2. `{cambium, inker}` (`cambium -> inker` vs `mere-lanes -> tinct`, `script-didge -> hest`)
  3. `{distillery, gemot, mere, murm, retinue}` (or 6 repos under `all`/`non-dev` via `murm -> inker`)
- **Reordered sequence (`-Mode steps -Order optimal -ErrandTarget inker`):**
  - `S1` (`dramatis-surface` out): `189` edges; `3` SCCs (`{genet, wgpu-cue}`, `{dramatis, eidetic}`, `8` all / `7` non-dev).
  - `S2` (`eidetic+dramatis` merge): `174` edges (`188` if 1-way cut); `2` SCCs (`{genet, wgpu-cue}`, `8` all / `7` non-dev).
  - `S3` (`signalman + station-*` out of `retinue`): `175` edges; `2` SCCs (`{genet, wgpu-cue}`, **`4` repos `{cambium, distillery, graphshell, inker}`** across `all`, `non-dev`, `normal-only`).
  - `S4` (contract group `-> netrender`, `execution-proof -> genet`, `wgpu-* -> wgpu-bridges`): `164` edges; **`1` SCC (`4` repos `{cambium, distillery, graphshell, inker}`)**.
  - `S5` (`emblem + pictograph + tinct -> netrender`): `161` edges; `1` SCC (`4` repos).
  - `S6` (`distillery` decision crate + `athanor -> turnstone` + `flora_social_receipt -> gemot`): `159` edges; `1` SCC (`4` repos).
  - `S7` (Host ownership split: Mere presentation, Djinn `-> armillary`, `release-gateway/moot/community-list -> gemot`, `fetch/smolweb-gateway -> inker`): `168` edges; **`1` SCC (`3` repos `{cambium, graphshell, inker}`)**.
  - `S8` (`Cambium <-> Inker` inversion: `script-didge -> cambium`, `uxtree` inverted): `166` edges; **`1` SCC (`2` repos `{cambium, graphshell}`)**.
  - `S9` (`Errand` decision):
    - `Errand -> inker`: `160` edges (`1` SCC `{cambium, graphshell}`); after `S10`: `130` edges (`120` with `S11`), **`0` SCCs**.
    - `Errand -> murm`: `161` edges (`1` SCC `{cambium, graphshell}`); after `S10`: `131` edges (`121` with `S11`), **`0` SCCs**.
    - `Errand -> leave`: `166` edges (`1` SCC `{cambium, graphshell}`); after `S10`: `136` edges (`126` with `S11`), **`0` SCCs**.
  - `S10` (`Graphshell + Scenograph -> Cambium`, `Seiche` separate): **`130` edges (`110` normal, `16` optional-only, `4` dev-only); `0` SCCs across `all`, `non-dev`, and `normal-only`**.
  - `S11` (optional `Seiche -> Cambium`): **`120` edges (`102` normal, `14` optional-only, `4` dev-only); `0` SCCs**.

### Git co-change summary (`3,914` non-merge, non-sweep commits since 2026-11-15)

Top cross-repo pairs sharing feature/plan prefixes: `cambium <-> graphshell` (`11` tags, including `cambium` 27 commits, `mere-resident` 35, `rootstock` 8, `host` 6, `document-host` 4, `table` 6), `graphshell <-> mere` (`4` tags), `cambium <-> scenograph` (`3` tags), `graphshell <-> scenograph` (`3` tags), `graphshell <-> turnstone` (`3` tags), `murm <-> retinue` (`transport`: `17` commits). Intra-repo isolation since 2026-11-01: `emblem::pictograph` (`16` commits, `0` co-changes with `emblem`), `inker::script-didge` (`11` commits, `2` co-changes), `dramatis::dramatis-surface` (`10` commits, `4` co-changes).

## 2026-12-28 review rerun

Fetched `origin/main` without checking out sibling changes. The planning
worktree merges Graphshell main into the reviewed branch; the scanner reads
the fetched refs, not the worktree. Snapshot IDs below are evidence only.

- `armillary 27ec1f7`, `cambium cf5e0028`, `cleromancy 6d591a1`,
  `distillery b7659fb`, `dramatis 17add36`, `eidetic a52b0a1`, `emblem f67e58e`,
  `errand 0a966efb`, `gemot 47bfc69`, `genet e0d1bc583f3`,
  `graphshell eccd7e641`, `inker 0cc25e6`, `isocosm 3deed0f7`,
  `knot-editor a2a1ab2`, `mer3ly.net f5cc156`, `mere 9f85453f8`,
  `merely-made.github f8267bd`, `merelyllc.com 2f05166`, `murm 27698c4`,
  `netrender 5296b4472`, `paredros cda5fac76`, `retinue f8ea3677fbe`,
  `rtc 6732ec9`, `scenograph 019a5ce`, `seiche 750ecc6`, `soothsayer 8636979`,
  `turnstone 98562597`, `wgpu-cue 58dfee0`, `wgpu-graft aca9574`,
  `wgpu-scry f82ef40`, `wgpu-weld e2f70d8`, `woodshed 18927fd9`.
- Sibling fork indexes under `Code/crates`: `bole 94f713c8`,
  `didgeridoo 1ec9a9c`, `p2mere 7f01bcf4`, `vano 98a627d0`.
  Without P2mere's registry names a repos-only scan here saw 79 resident
  declarations. Including the three P2mere rows gives 82 including self.
  Quoted inline fields in Gemot site-host make Retinue optional, not normal.

### Reproduction (PowerShell, from the planning checkout)

The PowerShell entry point invokes Python 3.11 or newer for its standard
library TOML reader. It reads Git blobs and does not run Cargo. The
first revision exceeded the hook's 600-line ceiling; the single-file
revision replaces the custom parser and uses mutual reachability for
SCCs. The earlier PowerShell/Tarjan run and the compact implementation
agree on the review results.

```powershell
$scan = './design_docs/archive_docs/receipts/measure_repo_graph.ps1'
& $scan -Mode baseline
& $scan -Mode consumers
& $scan -Mode resident
& $scan -Mode first-stretch
& $scan -Mode review
& $scan -Mode omissions
& $scan -Mode cuts
& $scan -Mode steps -MergeWgpu -ContractHome wgpu-cue -ErrandTarget leave
& $scan -Mode steps -MergeWgpu -Resident mere
& $scan -Mode steps -MergeWgpu -Resident armillary
& $scan -Mode steps -MergeWgpu -Resident sites
& $scan -Mode steps -MergeWgpu -FetchHome inker
& $scan -Mode steps -ContractHome netrender
```

`review` compares both homes, all resident placements and intact Inker
hooks in one scan. `steps` defaults to split, Cue, the identity merge,
readers in Mere, D109 intact, separate bridges and standalone Errand.
`-MergeWgpu` adds S4b, `-MoveEmblem` assumes S5b's Livery cut. Read the
joint result at **S10b**, before the optional S11 comparison. `literal-steps`
and `-Order proposed` retain the old host assumptions for historical
comparison only. Use the script at the original review commit to reproduce
the December 26 invocation semantics.

### Results

Measured baseline: 194 directed edges (160 normal, 26 optional-only, 8
dev-only). Both SCCs (2 and 12 repositories) survive all three filters.
The following are simulations. The first five steps change ownership only;
S6 onward also assumes code changes. The S6 dev edge accounts for the
transferred FLORA test's actual Distillery imports.

| Step with joint choices | Edges | SCC sizes: all / non-dev / normal-only |
| --- | ---: | --- |
| S1 | 192 | 2+2+8 / 2+2+7 / 2+2+7 |
| S2 | 177 | 2+8 / 2+7 / 2+7 |
| S3 | 178 | 2+4 / 2+4 / 2+4 |
| S4a | 179 | 4 / 4 / 4 |
| S5a (end of first stretch) | 180 | 4 / 4 / 4 |
| S4b | 169 | 4 / 4 / 4 |
| S6 | 168 | 5 / 4 / 4 |
| S7 | 177 | 3 / 3 / 3 |
| S8a, S8b, S9 leave | 175 | 2 / 2 / 2 |
| S10a | 158 | 0 / 0 / 0 |
| S10b | 145 | 0 / 0 / 0 |

- Joint S10b: 122 normal, 18 optional-only, 5 dev-only. Netrender home
  instead: 144 total, still zero loops. Required actions alone: Cue 169,
  Netrender 168, both zero. Each of ten single omissions from the required
  set (counting the proof and FLORA separately) leaves one all-edge loop.
  S11 without S10b adds Cambium ↔ Scenograph; after S10b it adds none.
- Intact in Mere: 144 edges, one SCC (2/2/2). Intact in Armillary: 153,
  one SCC (9/9/8). Sites-only control: 145, zero. Inker with hooks:
  146, one SCC of four under all and non-dev, zero normal-only.
- The 30 individual all-edge restorations in `cuts` each produce one SCC
  except `graphshell-host -> mere-gather` (zero). All five `gate` checks
  reject the current, unmigrated manifests as expected. These are negative
  controls, not successful cutovers.
- Cross-check: a separate Python `tomllib` read of Git blobs and
  mutual-reachability calculation agreed on baseline and scenario SCCs.
  The 82 package/kind entries and every receiver in the host table matched
  the script. The exercise did not compile or resolve a proposed workspace.
- Gate self-check: all five passed on **in-memory** relocated owner and
  target records, and a deliberately reclassified resident entry failed
  the inventory check. The actual checkouts remained unchanged.
- Separate merge check: `cargo check --workspace` passed with warnings
  in the existing Graphshell contract root. That excludes `host/` and
  says nothing about whether a proposed move builds.

### 2026-12-28: Accepted choices without the extra comparison moves

Re-ran `-Mode review` and `-Mode omissions` with their defaults. The
first stretch still gives 180 edges and the same four-repo SCC. In
`omissions`, **required cuts plus S4b** applies the accepted choices
without S8b or S10b: 158 edges (133 normal, 20 optional-only, 5 dev-only),
zero SCCs under all three filters, conditional on S7 and the Q3/Q4
assumptions. Without S4b: 169 edges, still conditional zero.
