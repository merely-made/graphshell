# Cambium repository split

**Status: landed, 2026-12-14.** Graphshell consumes Cambium from Git.
All eight applications and suppliers use the new source. Both directions
of the temporary redirects are gone. The host retains its own contract
patches, including curation, which Incipit re-exports.

The toolkit architecture is in
`cambium/design_docs/cambium_docs/technical_architecture/2026-09-03_cambium_architecture.md`.
The repository cut is separate from the [publish plan](../../graphshell_docs/implementation_strategy/2026-11-05_cambium_publish_plan.md).
[Rehearsal and live results](../receipts/2026-12-13_cambium_split_plan_receipts.md)
distinguish local tests from published changes.

## Decisions

- **D1. Hosting contract first (Mark, 2026-12-13, new):**
  “Integrate the whole hosting-contract branch before extracting.” Keep the relay,
  guest, endpoint and resident changes together with the view relocation, feature
  gate and API rename. The branch catalog describes a branch, not a manifest of
  the combined tree.

  Links: area cambium · summary Integrate the full hosting contract before export

- **D2. Curation is a contract (Mark, 2026-12-13, new):**
  “A small contract crate under Graphshell crates/, re-exported as incipit::curation.”
  One definition of the subgraph specification, kinds and fold records. Preserve
  the old imports, wire shape, version refusal and v1 migration.

  Links: area cambium · summary Scenograph takes curation below the host workspace

- **D3. Toolkit ownership (Mark, 2026-12-13, new):**
  “Move all 22, including Pelt and Workshop, as proposed.” The compatibility
  package for the surface rename is additional and temporary.

  Links: area cambium · summary Move the toolkit, its ports, probes and dialog fork together

## Ownership at the cut

| Owner | Packages or material |
| --- | --- |
| Cambium foundations | `meristem`, `sprigging`, `backstep`, `workbench`, `control-tokens` |
| Controls and hosts | `cambium`, `cambium-winit`, `cambium-rootstock`, `cambium-a11y`, `cambium-desktop`, `cambium-web` |
| Contracts and scenes moving with their consumers | `surface-api`, `uxtree`, `scenograph`, `scenomise`, `tabard` |
| Tools and support | `mandrake`, `cambium-embed`, `cambium-dialog` |
| Ports | `tabard-workshop`, `pelt-core`, `pelt-desktop` |
| Compatibility | `mere-surface-api` re-exports `surface-api` until the last old import and downstream patch are gone |
| Graphshell contracts | Existing root packages, including `tinct`, plus curation. Inker keeps the same Tinct source. |
| Graphshell host | The four views (`mere-view`, `mere-overmap`, `sheet-leaf`, `graphshell-dramatis-pane`), Incipit and its graph and session crates, Cartography, Platen, resident, scripts and other host members |
| Other owners | Djinn and Armillary remain in Armillary. Emblem and Signalman stay in Emblem and Retinue respectively. |

Cambium may name Graphshell packages **only** from its contract root, never
`host/`. Check the resolved package and source, not the spelling of an alias.
This applies to build, development, optional and target-specific dependencies.
Graphshell's host may consume Cambium. Contract crates must remain independent
of both host layers. A Git URL in each direction is not a Cargo package cycle.

## Phases and done-conditions

### Integrated source

Merge both histories. Keep main's control token build dependency, typed settings
and newer API together with the renamed package and the old-name re-export.
Follow new files into the four moved views. Update old imports even in files
Git merged cleanly. Preserve the current docs index and the hosting contract.
With the relay changes in place, use `CarrierFailure::refused` for unsupported
session requests in `host/ports/mere-resident/src/resident_mere/owner_route.rs`.
This is a local refusal, not a lost session. The constructor is part of the
hosting contract and does not exist on the original main branch.
Test both the default consumer and `frozen-table`: Cambium's self dev-dependency
enables the feature in tests and can mask a broken default library.

Move curation, including fold, into the contract workspace. Change Scenograph's
swatch import and re-export the crate through Incipit. The host's Git-source
patch must unify the new contract type with the one its path dependencies use.

**Done when** the combined contract and host workspaces resolve and compile,
the relay and settings tests pass, both curation import paths share one type,
wire tests pass, and the default toolkit has lost both the Incipit edge and
the hard client dependency.

### History and physical boundary

Export in isolation from a recorded integrated revision. Compare the path,
mode and object ID of **every** selected file before relocating anything.
History filtering can exit successfully yet produce a stale file. Inspect and
reconcile any mismatch against the recorded tree, then repeat the comparison.
Select historic paths as well as current ones, including the nested Cambium
crates, edit-history, Mesquite, the old Uxtree path and the earlier Scenomise
tree. Exclude the view paths even before their rename. Include
the excluded dialog fork, embed probe, Cambium design system and relevant
licenses. Preserve font fixtures for tests and examples. Make the three
Scenomise template fixtures local to the tests, with their Cartography origin
recorded; ownership of the product templates stays with Cartography.

**Done when** the exported tree agrees with the package inventory and source
blobs, older commits are reachable under former paths, and Cargo, examples
and tests work without a sibling Graphshell checkout. Repair repository
metadata, documentation paths, policy hooks and source patches before release.

### Consumer transition

Rehearse the exact before, mixed and after states using Git sources and fresh
locks. An existing lock or a local developer override is not evidence for a
new checkout. Run the tests from each independent root, not just each repo.

| Repository | Roots relative to the repository |
| --- | --- |
| Turnstone | root, `ports/graphshell/web` |
| Knot Editor | root, `crates/knot-document` |
| Cleromancy | root, `core` |
| Isocosm | root, `cosmograph-host`, `eponym`, `mesocosm`, `shared/isomere`, `shared/isometer` |
| Woodshed | root, `ports/hocket`, `ports/redshank`, `ports/ringdown`, `validation/relationship-recipe` |
| merelyllc.com | root, `crates/repo-graph` |
| Retinue | `apps/signalman-desktop` |
| Distillery | root, `crates/athanor` |

A declaration in a member manifest still needs changing, even where its lock
belongs to a parent. In particular, Turnstone's Graphshell port names
`cambium-embed`, and Redshank's web package belongs to the Redshank root.
Keep the old package name and new package name distinct from the **source**:
`mere-surface-api` forwards to `surface-api`; it cannot make a removed package
discoverable at its former Git URL.

#### Rehearsed handoff and publication checks

1. Make the integrated contracts available while the complete toolkit is
   still available in Graphshell. Publish the verified Cambium tree against
   that contract revision. Keep family Git declarations on branch `main`.
2. For the overlap, let the host root patch incoming **Cambium Git** packages
   to the corresponding still-local members. This protects its Distillery
   dependency. Keep its existing Graphshell contract redirects. A patch
   declared by a dependency does not govern its caller's workspace.
3. Repoint the sibling declarations and matching registry patches to Cambium.
   In each switched **consumer root**, temporarily patch the moved names
   from **Graphshell Git** to **Cambium Git**. This catches old transitive
   requests. Do not redirect Incipit, Cartography, the views or contract
   packages. Rehearse downstream roots before their suppliers, including
   Turnstone before its app dependencies and Distillery after its consumers.
   Check the changed root and affected dependents after each public change.
4. Retire the toolkit in one Graphshell change once consumers can resolve it
   elsewhere. Replace member and direct path dependencies, including the
   resident's dialog alias. Remove the overlap patch and moved-name entries
   from Graphshell's self-patch; repoint the applicable registry entries.
   Retain contract unification, including curation. Remove temporary redirects
   from consumers and check the final sources again.

For each lock, group all packages by actual name and version, then compare
their sources. Filtering to moved packages or Git sources first hides
registry copies of transitive types. Refuse simultaneous path, Git or
registry identities for a shared type. Check the resolved path of every
Graphshell package in Cambium against the contract workspace's package list.

#### Recovery

Before retirement, keep the original packages available. If a consumer fails,
keep the known-working redirects and repair the failing edge before further
source changes. After retirement, a missing legacy request means a consumer
or a patch was missed. Restore the last verified overlap tree and its source
mappings in a forward commit if necessary, preserving intervening host edits.
Re-run both the failing root and the already-migrated dependents from fresh
locks. Do not delete the new repository or rewrite either published history.
Keep the original revisions, filtered commit mapping and resolved notes so that
the same trees can be compared. A lock restored from notes is diagnostic only.

**Done when** the toolkit, Graphshell and every affected root resolve at every
published boundary; native and wasm consumers compile where supported; the
final graphs agree on type identity; the broken-order control fails; obsolete
patches and references are gone. Leave locks untracked.

## Findings

- 2026-12-13: `host/ports/mere-resident/Cargo.toml` depends on Distillery.
  Its normal dependencies include Cambium, the surface API, Scenograph and
  Scenomise. Removing the old source before consumers can follow is unsafe.
- 2026-12-13: `host/crates/cambium/scenes/scenograph/src/swatch.rs` uses
  `SubgraphSpec` and, in tests, `SubgraphKind`. The default dependency on
  Incipit brings in Catchment from Mere, not the optional Mere facade.
- 2026-12-13: The filtered Rootstock tree retained the sidebar submodule but
  an older parent test file. A clean Git object check alone cannot establish
  source equality. The verified export includes the corrected parent.
- 2026-12-13: The exported workspace resolved through Chirograph, curation,
  graphshell-client, Hest, Sceno, sceno-backdrops, Scenotime and Tinct, all in
  the Graphshell contract root. Its lock did not include a Mere package.
  This is independent of gating Uxtree's Inker projection: Cambium's
  optional Illume, Scenograph's script-didge tests and Uxtree's Nematic tests
  still use Inker's repository.
- 2026-12-13: A removal-first cut failed on Distillery's registry patch,
  before any application could build. Changing the workspace dependencies
  alone would leave that patch pointing at a missing package.
- 2026-12-13: Fresh resolution worked in both directions during overlap:
  Cambium Git to local in the host, Graphshell Git to Cambium Git in switched
  consumers. Both the overlap and the final roots had one source per
  checked toolkit and contract package. The ordinary toolkit build excludes
  graphshell-client; the opted-in build includes it.
- 2026-12-13: Building the resident exposed a merge omission. The relay added
  `kind` and `beyond` to `CarrierFailure` in `crates/chirograph/src/carrier.rs`.
  The owner route still constructed it with only `message`. The same code
  reached the embed example and Cleromancy through the host.
- 2026-12-13: The other build failures came from the application inputs.
  Turnstone's `src/distillery_installed_surface.rs` omitted the resident
  redial ceiling. Hocket's `hocket-engine/src/lib.rs` omitted the native
  audio block size. Hocket's `hocket-genet/src/appearance.rs` and Cleromancy's
  `src/ui/native/appearance.rs` both needed to preserve the selected Tabard
  measures and pass the effective measures to the presentation.
- 2026-12-13: Isocosm built while standalone Isomere with `host` failed.
  Webcue and Inker used the same version of `document-session-api` from
  different sources. Mirroring the product's Genet patch in
  `shared/isomere/Cargo.toml` unified the types. A parent workspace patch
  cannot cover an independent root.
- 2026-12-13: The live merge also reached the newer document review
  endpoint in `host/ports/mere-resident/src/sync/document_review/endpoint.rs`.
  Its snapshot, resource and intent handlers implement `ResidentEndpoint`
  directly. They now report local failures through `CarrierFailure` while
  a rejected review command still returns `IntentResult::Rejected`.
- 2026-12-14: Use the independent roots above for consumer checks. The
  package catalog in
  `cambium/design_docs/cambium_docs/technical_architecture/cambium-family-catalog.md`
  describes the exported workspace, not its callers.
- 2026-12-14: Scenomise uses three Cartography inputs across the span,
  scene-document and catalog tests. The exported fixtures match the source
  bytes. The reverse dependency also existed: host tests read Scenomise's
  coastal map and site checkpoints. Each host test now keeps its own
  byte-identical input. Cartography and Tabard Workshop share the Roboto
  test font.
- 2026-12-14: The capsule library proof must digest the toolkit source
  Cargo resolves for the caller's web build. A sibling checkout is not
  evidence of that resolution.
- 2026-12-14: Three independent roots inherit moved dependencies without
  naming them: Cleromancy's authority guest, Distillery's remote fixture
  and Isocosm's wing integration. Check them after retirement too. During
  overlap only Graphshell Host supplies Uxtree to wing integration.

- 2026-12-14: In `graphshell-client-tests/tests/frozen.rs`, Taproot's
  estimated probe does not recognize the two Graphics ARIA role tokens.
  The same three selectors fail on the published pre-cut host and the
  candidate. Keep role behavior outside this repository cut.

## Progress

- 2026-12-13: Recorded the ownership and integration decisions. Rehearsed the
  full merge, curation lift and history export locally. Contract tests passed;
  the standalone toolkit resolved with contract-only Graphshell imports.
- 2026-12-13: Verified the failure of removal-first ordering and the
  mixed-source and retired-source lock matrices. Checked the exported
  library natively and on wasm, and exercised the toolkit and scene tests.
  Repository changes from the rehearsal remain local.
- 2026-12-13: Folded the owner-route and consumer fixes into one local
  revision set. All application build groups passed together, including
  the resident, caller-owned embed, Turnstone with full services and the
  independent Isomere host. The live repositories have not been cut over.
- 2026-12-13: Integrated the full hosting contract into Graphshell with the
  owner-route refusal, 0.3.0 settings types and re-export, control-token
  build dependency, four views and optional frozen table. Curation still
  belongs to Incipit and the toolkit remains in the host workspace.
- 2026-12-13: Checked the four affected application roots against the merged
  Graphshell before extraction. Cleromancy already preserved the measures.
  Built Hocket's desktop and headless binaries, standalone Isomere with
  `host` and Turnstone with `full-services`. The inference-only Distillery
  tests also pass with Murm's own redial ceiling, independently of peers.
- 2026-12-14: Moved the subgraph and fold definitions into `crates/curation`.
  Scenograph now consumes that contract directly. Incipit re-exports it for
  existing host callers. The host patches the Git source to its local copy.
- 2026-12-14: Published the verified export and switched all eight consumers
  while Graphshell still served the old packages. The host now takes the
  toolkit and resident dialog from Cambium. The contract patches, scene
  runtime, application views and Cartography stay here.
- 2026-12-14: Retired Graphshell's copies and removed the overlap patches
  in all 22 consumer roots. The separate registry release plan tracks
  the old-name re-export while consumers still use it.
