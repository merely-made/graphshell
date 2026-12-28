# Stack consolidation: eliminating repository dependency loops

**Status: plan, 2026-12-28.** First-stretch destinations settled. Nothing
has moved. The five handoffs leave one simulated four-repository loop.
Zero after S10 depends on the [host ownership split](2026-12-26_host_ownership_split_plan.md).

## Decisions

- **D1. First stretch and review choices (Mark, 2026-12-28).**
  “I'm alright with the recommendations.” Outcome: new. Adopt the five
  [first-stretch handoffs](#first-stretch-independent-handoffs): move
  `dramatis-surface` beside the pane in Graphshell, merge Dramatis into
  Eidetic, extract Signalman and its station packages into their own repo,
  move the three contracts to `wgpu-cue` and the execution proof to Genet,
  and move Tinct to Netrender. Accept the [reviewer recommendations](#review-choices)
  for Q1, Q2 and Q5–Q9. Q5 applies Mere's D109 unchanged. Decide Q3 and Q4
  at the host split. Neither blocks the first stretch.

  Links: area The stack · draws on mere:engine-split D109 · plans host-ownership-split P6 · summary Merge Dramatis into Eidetic after lifting the surface, extract Signalman, put contracts in Cue, proof in Genet and Tinct in Netrender. Adopt Q1, Q2 and Q5–Q9.

## What counts

The target is zero strongly connected components (SCCs) of two or more
repositories on Git `main`. Count normal (including build), optional and dev
dependencies, including target-specific declarations. Report `all`, `non-dev`
and `normal-only` in that order. Exclude `[patch]` from graph edges but migrate
the patches. A loop here is between repositories, not a Cargo package cycle.

- **Measured:** existing declarations, source uses and callers on fetched
  `origin/main`. **Simulated:** project those same crate edges onto new owners.
  **Conditional:** also assumes a code cut, a new binding or an unresolved
  placement. **Inferred:** proposed engineering procedure. **Open:** Mark has
  not ruled. None of the simulations establishes that a build or cutover works.
- Keep upstream forks separate, Reticulum-licensed transport isolated in
  `retinue` and products independently releasable. Keep family Git dependencies
  on `branch = "main"`. Intra-repository paths can connect separate workspaces.
  Retiring repositories is not a success criterion.
- A repository merge can hide a bad crate dependency. Check each headless
  package with `cargo tree -p <package> -e normal,build` in its own root and
  verify resolved package sources with `cargo metadata --format-version 1`.
  Keep `chirograph`, `graphshell-endpoint`, `sceno`, `scenotime`, `esp` and Mere's
  headless engine free of window/engine/reader dependencies. A reader-free
  default `uxtree` is a separate S8b goal, not true today.

[Script](../../archive_docs/receipts/measure_repo_graph.ps1) ·
[commands, input tips and historical draft](../../archive_docs/receipts/2026-12-26_stack_consolidation_plan_receipts.md).
The scanner reads committed manifests, resolves workspace inheritance,
aliases, paths and registry names, and skips vendored packages, patches and
name claims for name inference. Include the four fork indexes from sibling
`Code/crates` when absent from `Code/repos`. A family name match is a graph
convention, not proof of which source Cargo will resolve.

## Baseline and result

**Measured, 2026-12-28:** 194 directed repository edges (160 normal, 26
optional-only, 8 dev-only). The same two SCCs occur under all three filters:

1. `genet, wgpu-cue`: Genet consumes Cue. `webcue` re-exports the document
   contract and `cue-execution-proof` consumes Genet.
2. `cambium, distillery, dramatis, eidetic, gemot, graphshell, inker, mere,
   murm, retinue, scenograph, seiche`. The surface, identity, radio, host and
   document edges below close different paths through this component.

| Counterfactual | SCCs (all / non-dev / normal) | Remaining members or qualification |
| --- | --- | --- |
| First stretch only, S1 through S5a excluding S4b | 1 / 1 / 1 | `cambium, distillery, graphshell, inker`. Manifest moves only. |
| Required actions only through S10a | 0 / 0 / 0 | Conditional on the cuts below, including the resident split. |
| Accepted choices together through S10a (`-Mode omissions`, required cuts plus S4b) | 0 / 0 / 0 | Conditional. Cue home, Q1/Q2 applied, D109 retained, all four bridges merged, Q7–Q9 separate. For open Q3/Q4 assume scripts stay and UX events use generic addresses. |
| Review comparison through S10b (`-Mode review`) | 0 / 0 / 0 | Same assumptions plus S8b and S10b. These two optional changes are not part of D1. |
| Same, whole resident in Mere | 1 / 1 / 1 | `gemot, mere`. |
| Same, extract only site bindings from the resident in Mere | 0 / 0 / 0 | Conditional diagnostic, not an alternative ruling. All non-site resident edges remain. |
| Same, whole resident in Armillary | 1 / 1 / 1 | `armillary, cambium, distillery, eidetic, gemot, inker, mere, murm, seiche`. Normal-only drops Inker (8). |
| Same split, Q2 quartet in Inker with hooks intact | 1 / 1 / 0 | `cambium, distillery, inker, mere`. The return via `mere-fetch -> pandect` is optional. |

## Critical path

**Required** means skipping this action, keeping the other required actions,
leaves an `all` loop in this model. It does not prove that this is the only
architecture that can cut it. `-Mode omissions` reruns the end state from
scratch for each omission. The following results are **conditional**, not
a count of loops immediately after each step.

| In dependency order | Required action | SCC if omitted (all) |
| --- | --- | --- |
| S1 | Lift `dramatis-surface` to Graphshell | Cambium, Eidetic, Inker, Murm, Scenograph, Seiche |
| S2 | Break Dramatis ↔ Eidetic by merging into Eidetic | Dramatis, Eidetic |
| S3 | Extract Signalman and station packages | Cambium, Distillery, Inker, Mere, Murm, Retinue |
| S4a | Move the three contracts to Cue **and** the execution proof to Genet | Genet, wgpu-cue if either move is omitted |
| S5a | Move `tinct` to Netrender | Cambium, Inker |
| S6 | Remove both Athanor and FLORA reverse dependencies | Distillery, Mere without S6a; Distillery, Gemot, Mere without S6f (dev) |
| S7 | Separate the owners and remove the host back-edges | Cambium, Distillery, Gemot |
| S8a | Move `script-didge` out of Inker | Cambium, Inker |
| S10a | Unite generic Graphshell and Cambium | Cambium, Graphshell |

S1 precedes the S2 merge. S3, S4a and S5a do not depend on host
decisions. S6 protects S7; S5a and S8a remove the two Inker return paths before
S10a. The labels below retain the original step numbers for handoffs.

## First stretch: independent handoffs

**Inferred publication procedure, common to each handoff.** Paths below are
relative to the named repository; append `/Cargo.toml` to each directory,
`.` means its root. Braces enumerate **all** alternatives, not a wildcard.
These are declarations to edit, including workspace sources, target tables
and patches. Inherited member references keep their names. Use `-Mode
consumers` before each handoff to find new callers. Where S3 has landed,
substitute `signalman` for `retinue` on the eight moved paths.

Use the [rehearsed overlap procedure](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md#rehearsed-handoff-and-publication-checks):
publish the receiver with the donor still available. Before changing a
shared supplier, protect every affected downstream **root** with temporary
source redirects for the moved packages only, including transitive users.
A dependency's patch table does not propagate. Use donor Git → receiver Git
(or receiver-local paths in its root); during staging keep the unswitched
root on a single old source. Switch downstream roots before their suppliers
as listed below. Treat mutual consumers as an overlap group: protect **all**
roots before switching any shared type. Retire donor copies last, then remove
temporary redirects. Preserve public names, aliases, feature gates, history
and notices. Run the following checks at each public boundary, including
after redirect removal; if a root fails, keep both sources available and
repair forward before the next push.

- From each affected root on fresh resolution, run `cargo metadata
  --format-version 1`, `cargo tree -d` and `cargo check --workspace --all-targets`
  (use the actual target for guest/web roots). Check all resolved identities,
  including registry copies; require one source per shared type, not merely
  one version string. Check dependents as well as the changed workspace.
- The commands below are future acceptance checks, not build results. Set
  `$scan` to the absolute path of `design_docs/archive_docs/receipts/measure_repo_graph.ps1`
  in this planning checkout. Refresh `origin/main` in each affected checkout
  before running `& $scan -Mode gate -Gate <step>`. It must exit successfully
  on **actual** package owners and edges, not projected ones. The receiver
  must be present in `Code/repos`. Keep the scanner available through retirement.

### S1. Lift the Dramatis surface

**Change.** Move `dramatis/crates/dramatis-surface` beside the pane in
`graphshell/host/crates/views`. Adapt its manifest to the host workspace.
Remove the member, path declaration and now-unused UI contracts from
`dramatis/.`; change `graphshell/host` to the local path. The inherited
`graphshell/host/crates/views/dramatis-pane` dependency stays. Change
`turnstone/.` too: `src/personae_surface.rs` uses `dramatis_surface::Worker`
and `endpoint()` directly. These are the two callers; the old sole-caller
claim was stale.

**Push.** Graphshell (add and bind) → Turnstone (workspace Git URL) →
Dramatis (remove). **Done:** `& $scan -Mode gate -Gate S1` finds one surface
in Graphshell and zero Dramatis edges to Graphshell, Scenograph or Cambium;
`cargo test --manifest-path host/Cargo.toml -p dramatis-surface -p graphshell-dramatis-pane`
in Graphshell and `cargo check -p turnstone` in Turnstone pass.

### S2. Break the identity and storage loop

**D1: merge Dramatis into Eidetic** after S1. Include `identity/` and
the custody fixtures with their tests. The merge internalizes 14 crate
pairs. One-way cuts remain comparisons only: `cut-e2d`
abstracts `insigne/personae` in `servitor`, `stickleback` and `eidetic`;
`cut-d2e` abstracts journals/digests in `castellan*`, `djinn-custodian`,
`dramatis-resident`, `sporran` and `gaz`. The switches simulate removing
those dependencies, not the verifier or journal APIs.

**Change.** Convert both directions to paths within Eidetic. Migrate every
Dramatis Git declaration, including renamed `identity`, patch keys and
values (notably Gemot site-model and Isocosm wing integration). These 38
source-bearing manifests include the receiver:

| Repository | Directories |
| --- | --- |
| eidetic | `.`; also import the donor root and nested `identity` workspace |
| cambium | `.` |
| cleromancy | `.`, `core` |
| distillery | `.`, `crates/distillery/probe/remote-fixture` |
| gemot | `.`, `crates/{gemot,site-host,site-model}`, `probes/spaces-eval` |
| graphshell | `host`, `host/ports/domain-store` |
| isocosm | `.`, `crates/{campaign-sharing,isocosm-genet,isonetry}`, `shared/wing-integration` |
| knot-editor | `.`, `crates/{knot-editor,knot-versions}` |
| mere | `.`, `support/fixtures/custody-projection/{custody,custody-types}` |
| merelyllc.com | `crates/repo-graph` |
| murm | `.`, `testing/transport-conformance` |
| retinue | `apps/{signalman-desktop,signalman-records}`, `crates/{signalman-messages,station-custody}` |
| turnstone | `.` |
| woodshed | `.`, `crates/{woodshed-core,woodshed-genet,woodshed-notation}`, `ports/hocket`, `validation/relationship-recipe` |

**Push.** Eidetic adds the trees while keeping its old consumer bindings
available. Protect downstream roots first, including the old Dramatis root
against duplicate identity types. Switch Turnstone, Isocosm, Knot Editor,
Cleromancy, Woodshed and merelyllc.com → Graphshell, Distillery and Cambium →
Gemot, Mere, Murm and Retinue → Eidetic internal paths. Verify the donor's
consumers have switched before retiring Dramatis. Scan the active checkouts after donor retirement. **Done:** `& $scan -Mode gate -Gate S2`
finds the twelve production packages in Eidetic and zero Dramatis repo
edges. `cargo test --workspace` passes in the combined root and nested
identity workspace; the custody fixtures resolve there too.

### S3. Extract Signalman from Retinue

**Change.** New `signalman/.` and donor `retinue/.`: adjust members, defaults,
excludes and workspace lints. Preserve the nested roots. All eight moving
manifests are MPL-2.0; outside callers of these eight: zero. Keep Reticulum
transport in Retinue. Keep paths among moved packages; replace paths to
remaining transport crates with Retinue Git `main`, removing obsolete
Retinue self-patches from the two app roots.

| Under today's `retinue` | Binding to change or verify |
| --- | --- |
| `apps/signalman` | `outrider, pipit, postilion, radio-hand, retinue, tulle, selvage`; remove local `retinue/truchman` patch; carry the `testing/mixed-propagation/radio_bridge.rs` target |
| `apps/signalman-desktop` | `postilion, radio-hand, retinue, tulle, outrider, selvage` including dev and `retinue` patch |
| `apps/signalman-records` | `conversation-records` takes `retinue` from Git; keep `signalman-messages` local |
| `apps/signalman-records/authority-guest` | Keep `conversation-records` at `..` |
| `apps/linkboy` | Rebind root lints; keep catalog test inputs available |
| `crates/signalman-messages` | `outrider, pipit, retinue` |
| `crates/station-custody` | Workspace `outrider, postilion, radio-hand, retinue, selvage`; keep messages and route local |
| `crates/station-route` | Keep Graphshell, Scenograph and Armillary declarations with the station, not with the radio |

**Push.** Signalman against still-complete Retinue → Retinue removal.
Include test fixtures for `apps/linkboy/src/catalog/tests.rs`, its
`newest`/`stage` tests, `src/package/template/tests.rs` and
`apps/signalman/src/firmware/tests.rs`: they read `firmware/packages` outside
the moved trees. **Done:** `& $scan -Mode gate -Gate S3` finds all eight
in Signalman and zero outgoing family edges from Retinue. Check both
top-level workspaces, the three app and two station workspaces and the
authority guest (`cargo check --target wasm32-unknown-unknown` there);
`cargo test -p linkboy` and the Signalman firmware tests must find their data.

### S4a. Move session contracts and the execution proof

**Misplaced-crate test.** Look at what the three crates import, who uses
them and what a consumer must fetch versus compile. In `genet/components/`,
`shared/document-session-api` needs `genet-host-api`, `shared/source-splice`,
Serde and optionally AccessKit and Unicode segmentation. The host API needs
Serde and URL; splice has no dependencies. **Measured:** the group uses
nothing from Netrender or Cue. Unlike Netrender's renderer packages,
`wgpu-cue/crates/webcue/src/lib.rs` directly re-exports these document
contracts. Other direct consumer repos are Genet, Cambium, Graphshell,
Inker and Turnstone. A patch alone is not a consumer.

| Home | What a contract-only Git consumer fetches | What it builds |
| --- | --- | --- |
| `wgpu-cue` (selected, D1) | Cue source, including adjacent adapters. Webcue can use local paths. Genet already takes Cue; Graphshell gains a Cue source edge. Under optional S4b the URL moves again and fetches the combined bridges tree. | Only the requested contract's dependency closure above. Cue, Graft, Weld, Servo, CEF and wgpu do not become compile dependencies just by sharing a repository. |
| `netrender` (comparison) | Netrender source, including device and paint crates. Webcue needs an external Git reference. Both Genet and Cue already have repo edges there; Graphshell has optional/dev uses. | Same closure. Neither Vello nor the renderer is built just to use the contracts. |

**Conditional:** both homes give zero SCCs through S10. Netrender saves
one repository edge, but gives the group no local consumer. Cue puts it
beside the renderer-free interface that uses it. That is the case for Cue,
not a claim that the group implements rendering. Workspace-wide builds
can still select unrelated members. Move `wgpu-cue/support/execution-proof`
to Genet in either case: its `genet-cue` normal and `genet-presenter`
optional/dev edges independently keep the loop alive.

**Change.** Migrate the following source declarations and registry redirects
for `document-session-api`, `genet-host-api` and `source-splice`. Check
`-Mode consumers` for inherited members. Preserve intra-group paths and
public crate names; give the receiver workspace the inherited fields.

| Repository | Directories |
| --- | --- |
| genet | `.` (members, workspace dependencies, both Git and registry patches), `components/{genet-livery,genet-scripted-dom,genet-worker-process,netfetcher,taproot,shared/document-session-api}`, `ports/ortet`; move `components/{genet-host-api,shared/source-splice}` with the API |
| wgpu-cue | `.` (Webcue inherits), `support/execution-proof` (independent workspace; rebind Webcue, Cue and `cue-netrender` paths and patches to Git, Genet packages to local paths) |
| cambium, cleromancy, inker | `.` in each |
| distillery, graphshell | `distillery/crates/athanor`, `graphshell/host` |
| isocosm | `.`, `cosmograph-host`, `eponym`, `mesocosm`, `shared/{isomere,isometer,wing-integration}` |
| knot-editor | `.`, `crates/knot-document` |
| merelyllc.com | `crates/repo-graph` |
| signalman (Retinue before S3) | `apps/signalman-desktop` |
| turnstone | `.` (including target tables), `ports/graphshell/web` |
| woodshed | `.`, `ports/{hocket,redshank,ringdown}`, `validation/relationship-recipe` |

**Push.** Add the three packages in Cue with old Webcue
bindings still usable. Add the proof in Genet against published Cue.
Protect consumer roots → switch Turnstone, Woodshed, Isocosm, Cleromancy,
Knot Editor, Signalman and merelyllc.com → Graphshell, Distillery, Cambium
and Inker → switch Genet and Webcue under overlap → remove old proof from
Cue and old contracts from Genet → clean redirects. Cue's root must unify
incoming Genet copies with its new local contracts
before switching Webcue. Never make proof support a dependency of Webcue.

**Done:** `& $scan -Mode gate -Gate S4a -ContractHome wgpu-cue`
finds one home per package and zero Cue/Netrender
edges to Genet. Run `cargo test -p document-session-api -p genet-host-api
-p source-splice` at the receiver, `cargo check -p webcue` in Cue,
`cargo check -p genet-cue` in Genet and `cargo check --all-targets` in the
relocated proof workspace. Inspect `cargo tree -p document-session-api`
with and without `--features document-session-api/accesskit` against the
closure above.

### S5a. Move Tinct only

**Change.** Add `graphshell/crates/tinct` to `netrender/.` with the Serde
workspace dependency and inherited repository/lints. It has zero **family**
dependencies, not zero dependencies. Change `graphshell/.` (member and
workspace path) and `graphshell/host` (alias `tincture`, self-patch);
Cartography inherits the alias. Change `cambium/.`, `cleromancy/.`,
`inker/crates/system/document-lanes`, `isocosm/shared/isomere`,
`knot-editor/apps/desktop`, `turnstone/.` and
`woodshed/{.,ports/hocket,ports/redshank}`. The return edge is
`mere-lanes -> tinct` in `src/smolweb/palette.rs`.

**Push.** Netrender addition → protect consumers → Turnstone, Isocosm,
Cleromancy, Knot Editor and Woodshed → Graphshell host binding, Cambium
and Inker → Graphshell donor removal and redirect cleanup. **Done:**
`& $scan -Mode gate -Gate S5a` finds Tinct only in Netrender, with zero
return edges from Netrender to Graphshell, Cambium or Genet.
`cargo test -p tinct` in Netrender and `cargo test -p mere-lanes` in Inker
pass. `script-didge -> hest` still connects Inker to Graphshell until S8a.

## Remaining required work

### S6. Remove Distillery's reverse edges before Mere takes the host

- **S6a:** move `distillery/crates/athanor` to its consumer Turnstone.
  `src/lib.rs` and `src/workshop_destination.rs` bind Pandect, Mere and
  the graph kernel; include session references. Update the parent exclusion
  and Turnstone's source declaration.
- **S6f:** transfer `crates/distillery/tests/flora_social_receipt.rs` and its
  `gemot, mien, mooting` dev dependencies to a Gemot integration test.
  Keep its `distillery::flora` and `esp` imports. The simulation adds that
  reverse dev edge, so **Gemot temporarily joins the four-repo SCC** under
  `all` until S7. Merely deleting the test dependencies hides this effect.
- **Done:** both projects' `cargo test` runs exercise the moved targets with
  their features enabled; a fresh baseline contains neither `distillery ->
  mere` nor `distillery -> gemot`. Splitting `distillery-decision` from the
  UI is optional for loops: it changes no repo edge. If done, move the GPU
  helpers used by `src/decision/inkling.rs` and `src/decision_checkpoint.rs`
  out of the UI-bound `inference` module with it; verify its headless tree.

### S7. Host ownership split (conditional)

Carry out [P1–P6 and the dependency ledger](2026-12-26_host_ownership_split_plan.md).
The model redistributes resident declarations to named crates, redirects
callers, moves the Mere half of `graphshell-host`, and assumes specific
source cuts in generic host and scene crates. It keeps Q2's hooks. It
does **not** establish that runtime negotiation, tests or new APIs work.

**Conditional result after S7:** only `cambium, graphshell, inker` remain. Both
whole-resident controls fail at S10. Moving the gateway alone misses
`site_model` uses in the doors and holder. Conversely a complete split is
an architectural proposal, not a mathematical necessity: `-Resident sites`
leaves the assembly in Mere, rehomes just the four Gemot-facing bindings
and shares the site dependencies. This also gives conditional zero. Keep
the full plan for the ownership reasons in resident D1–D7; the graph
alone cannot justify each of those extractions.

**Done:** P1–P6 pass, `-Mode baseline` on the actual new manifests gives
the three-member SCC on this route, Graphshell has zero edges to Mere,
Gemot, Retinue or Distillery, and Armillary stays domain-free. Recheck
`cleromancy`, `distillery`, `graphshell`, `inker`, `isocosm`, `knot-editor`,
`mere`, `merelyllc.com`, `signalman`, `turnstone` and `woodshed` with
fresh resolution, including Incipit patches and nested workspaces.

### S8a. Remove Inker's remaining return path

Move `inker/crates/script/didge` to Cambium. Its `src/command.rs` imports
`hest`, and the manifest has a Scenograph dev edge. Update both roots,
`graphshell/host` (command packs), `knot-editor` (editor and readings)
and `turnstone` (Graphshell port). **Done:** `cargo test -p script-didge`
and consumer checks pass, Inker has zero edges to Graphshell, Cambium or
Scenograph, and only Cambium ↔ Graphshell remains. Cambium still uses
Inker via Pelt and Tabard; reversing `uxtree` alone cannot do this job.

### S10a. Fold the generic Graphshell host and contracts into Cambium

Keep a headless contract workspace. Transfer both Graphshell roots with
their script and hosting packages. Change direct and patch references in
Cambium, Cleromancy, Distillery and its probe, Isocosm, Knot Editor,
Mere presentation, merelyllc.com, Signalman, Turnstone and Woodshed.
Recheck `chirograph`, `graphshell-endpoint`, `hest` and script imports.
Keep Scenograph references external unless S10b is separately chosen.

**Done:** `-Mode baseline` against fresh active checkouts gives zero loops
in all three filters. Run the headless tree checks above and `cargo check
--target wasm32-unknown-unknown` for the four contracts `chirograph`,
`graphshell-endpoint`, `sceno` and `scenotime` in their owning workspaces,
plus host and product checks. A simulated zero cannot close this gate.

## Off the critical path

- **S4b, four wgpu repositories (optional, Q6).** Unite `wgpu-{cue,graft,scry,weld}`
  in `wgpu-bridges`, with separate roots for independent releases, Graft
  patches and Weld's C++/CMake/CEF build. Repoint Cambium, Genet, Graphshell
  host, Inker, Knot Editor and Turnstone plus the S4a consumers.
  Check each workspace separately; contract-only builds must not
  invoke Weld. S4a works without this migration.
- **S5b, Emblem/Pictograph (declined, Q5).** Leave both in Emblem.
  The comparison switch assumes moving `SymbolImage` to Turnstone and
  removing `pictograph/livery` from Cartography before a Netrender fold.
  That would contradict D109. Keeping the Livery edge in Netrender would
  close Genet ↔ Netrender. Neither change belongs to S5a.
- **S8b, reader-free UX tree.** `cambium/crates/forme/uxtree/src/lib.rs`
  imports `inker`; `src/tests.rs` uses document fixtures. Keep structural
  traits in Cambium; put the adapter in a downstream consumer such as Pelt,
  **not** an Inker crate that would import Cambium. Require `cargo tree -p
  uxtree` to exclude Inker and Nematic if selected.
- **S9, Errand (keep separate, Q8).** Keeping the protocol repo avoids pushing Murm and Gemot
  toward Inker. The Inker variant requires S8a and dropping `mere-gather`'s
  transport dev edge; the Murm variant makes Inker and Woodshed fetch
  Murm. Both are comparisons only.
- **S10b, Scenograph.** One-way use from Cambium suffices after curation
  inversion. If folded, migrate `sceno*` declarations and patches with
  S10a and repeat the scene contract checks.
- **S11, Seiche (keep separate, Q9).** A whole move into Cambium without S10b creates
  Cambium ↔ Scenograph (`sceneshifter -> seiche`); after S10b it is
  loop-neutral. Keeping it separate isolates Burn, CubeCL and Rapier.
  Both `seiche/src/gpu.rs` and Isocosm's Isometer lens use
  `conatus::resident`; splitting 2D from 3D does not remove that shared
  need.

## Review choices

[Decision D1](#decisions) accepts the reviewer's recommendations except
where the reviewer deferred the choice to the host split (Q3 and Q4).

| Key | Decision | Accepted recommendation or open question |
| --- | --- | --- |
| Q1 | Community ports and release service | `mere-moot` and `community-list` with their guests → Turnstone; `release-gateway` → Gemot. Isocosm's `crates/isocosm-genet` then fetches Turnstone for `community-list`. |
| Q2 | Fetch and reading hooks | `mere-fetch`, `mere-ipfs-reader`, `smolweb-gateway` and `friend-reads` → `mere/presentation`. Inker with unchanged hooks restores the four-repo loop above. |
| Q3 | Script hosts, settings WIT and WASI pane | **Open until host split.** Keep through S10a or extract separately. |
| Q4 | `ux-events` | **Open until host split.** Generalize its addresses or move it to Mere presentation. Keeping its current graph import in generic hosting fails. |
| Q5 | D109 and `SymbolImage` | Keep D109. Emblem and Pictograph stay put. |
| Q6 | Bridge repositories | Merge Cue, Graft, Scry and Weld into `wgpu-bridges`. S4b stays optional and off the critical path. |
| Q7 | Murm and Gemot | Keep separate. Gemot consumes Murm. |
| Q8 | Errand | Keep separate as a wire-protocol library. |
| Q9 | Seiche | Keep separate as the shared spatial runtime. |

## Earlier claim audit (2026-12-26 snapshot)

Historical findings below refer to that scan, not today's publication order.
In particular, the current scan fixes the optional classification of the
quoted Retinue entry in Gemot's site-host and checks both S4a homes.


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
  behind a livery feature"*). Moving `SymbolImage` would contradict D109.
  Q5 retains it.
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
  `apps/signalman*` and `apps/linkboy` alone leaves `crates/station-route/Cargo.toml`
  linking `chirograph`, `graphshell-endpoint`, `graphshell-door` and `sceno`
  (creating `cambium -> murm -> retinue -> cambium` when `graphshell` joins
  `cambium`). Moving `station-route`, `station-custody` and `signalman-messages`
  (all `MPL-2.0`, consumed exclusively by Signalman) with Signalman leaves
  `retinue` with `0` outgoing family edges.

### Boundary reasons (earlier assessment)

| Repository (after plan) | Valid boundary reason (`upstream`, `license`, `audience/release`, `toolchain`) | Assessment |
| --- | --- | --- |
| `bole`, `vano`, `didgeridoo`, `p2mere` | Upstream Git history | Pass `[Measured]`. |
| `retinue` (transport only) | Reticulum license quarantine | Pass `[Measured]`. |
| `wgpu-bridges` (`graft`, `scry`, `weld`, `cue`) | Toolchain isolation (`weld` C++/CMake/CEF; `graft` Servo patch set) + standalone crate publishing for external wgpu toolkits (`demo-servo-egui/iced/gpui/xilem`) | Pass for `weld` and `graft` `[Inferred]`. Including `scry` and `cue` is justified by their direct `grafting` dependency (`scrying -> grafting`, `wgpu-cue -> grafting`); Q6 keeps the four together with separate build roots. |
| `armillary`, `netrender`, `genet` | Standalone external audience and engine compile weight (`genet` 80 pkgs) | Pass `[Inferred]`. |
| `eidetic` (merged with `dramatis`) | Shared trust/identity/storage foundation below all domains | Pass; separate `dramatis` had zero license or toolchain boundary `[Measured]`. |
| `murm`, `gemot`, `errand` | Peer transport vs governance vs pure wire protocols | `errand` has standalone zero-family-dep protocol audience; `gemot -> murm` has no direct reverse edge (`Q7`, `Q8`). |
| `inker`, `cambium`, `mere` | Distinct domain layers (documents vs UI/app-hosting vs linked-data/graphs) | Pass `[Inferred]`. |
| `turnstone`, `knot-editor`, `cleromancy`, `woodshed`, `isocosm`, `distillery`, `signalman`, sites | Independent end-user products | Pass; `signalman` already has its own binaries and workspace roots (`retinue b312b23b0`) `[Measured]`. |

### Git change-history evidence (`[Measured]`)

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

### Single-consumer library crates (`[Measured]` via `-Mode single-consumers`)

Excluding upstream forks, binaries, demos, probes and Wasm test fixtures, every
1-consumer library crate falls into one of four categories:
- **Toolchain / heavy-dependency firewall (keep as crate):** `graft-engine` and
  `weld-engine` (only consumer `turnstone`; isolate Servo and CEF builds from
  `inker`), `genet-didge` (`turnstone`), `mere-ipfs-reader` (`mere-fetch`;
  isolates `rust-ipns`), `audio-stems` (`hocket-genet`; isolates `esp` ML).
- **Sub-workspace / target / testkit boundary (keep as crate):** `djinn-testkit`
  (`mere-resident` dev; modeled in `armillary`),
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

## Findings

- 2026-12-26: The earlier 191-edge snapshot and historical steps are in the
  [receipts](../../archive_docs/receipts/2026-12-26_stack_consolidation_plan_receipts.md).
  The draft called “blind” was **informed**, not independent: it already
  inverts `uxtree` and moves `script-didge`. Its text is preserved unchanged.
  Agreement with it is not evidence for the sequence.
- 2026-12-28: [Measured] `turnstone/src/personae_surface.rs` is a second
  surface caller. `crates/tinct/Cargo.toml` uses Serde. The contract group
  uses neither renderer nor bridge. [Conditional] Restoring any one of
  four Gemot-facing dependencies from the Mere provider closes a loop;
  cutting the gateway alone is insufficient. The FLORA test adds a real
  reverse test dependency in the proposed move.
- 2026-12-28: [Simulated] The first stretch leaves one SCC. [Conditional]
  Required changes alone and the accepted choices with S4b both reach zero
  with the specified host back-edges removed. S4b, S5b, S8b and S10b are
  independently dispensable. S11 is unsafe by itself.

## Progress

- 2026-12-26: Saved the informed draft, built the graph scanner, audited
  claims a–i and drafted S1–S11.
- 2026-12-28: Rechecked fetched manifests and source sites, modeled separate
  resident pieces, tested intact alternatives and omissions, and prepared
  five handoffs. Implementation and build verification remain open.
- 2026-12-28: Recorded D1 and checked the accepted choices together
  without S8b or S10b. Q3 and Q4 remain open.
