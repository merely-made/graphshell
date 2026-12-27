# Cambium publish plan

**Status:** 2026-11-21: P0, P1 and P2 are done. The Cambium desktop chain is on crates.io: 75
crates published on 2026-11-20 and 2026-11-21 from the vello fork, Netrender, Armillary,
Eidetic, Dramatis, Mere, Genet, wgpu-cue, Inker and Graphshell, every one that differed from
its registry copy (D12) and the new ones, with requirements written as lower bounds (D13). A
crate outside the family that names the six `host/` crates builds from the registry with no
git source. No tests were run for any rung beyond the checks Progress names. The Dramatis
application this plan was opened for no longer exists, so that part of P2's condition has
nothing to build. What is left is under "Open after P2".

**For:** publishing the Cambium desktop chain to crates.io so that applications outside Mere,
first the Dramatis application (source homes map, ownership cut 1), depend on registry
versions rather than `mere.git` pins. Opened by Mark's choice to publish the app's GUI
dependencies first and fall back to tracking `mere.git` main (D1).
Not here: the Dramatis application move itself (`dramatis/design_docs/`, the app plan after
its move); Genet's and Netrender's own release policy beyond the crates named below.

Receipts go to `archive_docs/receipts/2026-11-05_cambium_publish_plan_receipts.md`. That file
does not exist on 2026-12-08, here or in Mere's `archive_docs/receipts/`; the publish runs are
recorded only in Progress.

Revised 2026-12-08 against graphshell host code: the Status of 2026-11-21 stands and nothing has
been added since. Checked in `host/`: `cambium-rootstock`, `cambium-desktop` (directory
`cambium-genet-winit-host`), `cambium-a11y` (directory `cambium-winit-a11y`), `mandrake`,
`cambium`, `cambium-winit`, `meristem`, `sprigging` and `workbench` are `publish = true`;
`cambium-web` is `publish = false`. Registry state and the items under "Open after P2" were not
re-checked (unverified 2026-12-08). The composition plan this plan's D8 waited on is archived at
`archive_docs/2026-12-08/2026-10-29_cambium_composition_plan.md`.

## Constraints

- Every published crate depends only on crates.io versions; a family that two repositories
  consume keeps one type identity (the cambium family resolves from one source per graph).
- Names are checked on crates.io at the time of the ruling and claimed by a real publish.
- Requirements on the chain's crates are lower bounds (`>=x.y.z`), in every repository (D13).
- No upstream contact without Mark's authorization (Netrender's vello notes: "upstream contact
  remains unauthorized").
- Security domains follow standards: nothing here touches crypto.

## Closure

Measured 2026-11-05 by `cargo metadata` over Mere, Genet and Armillary and the crates.io API
(subagent read, spot-checked). About 30 crates: the eight the app needs, their unpublished
dependencies, and roughly seventeen published crates whose manifests drifted since release.

- **New:** `apparatus-core` (Armillary); `genet-render`, `genet-presenter`, `genet-winit`,
  `genet-flow` (Genet); `cambium-rootstock`, `cambium-a11y`, `mandrake`, `cambium-desktop`,
  `persona-picker` (Mere); the renamed vello sparse crates (D5).
- **Republish (drifted):** `cambium` (chartulary ^0.3), `cambium-winit` (registry 0.3.0 wants
  `cambium ^0.3.3`), `buckram`, `livery`, `cadency`, `genet-livery`, `genet-parley`,
  `genet-fontique`, `genet-host-api`, `genet-scripted-dom`, `genet-static-dom`,
  `layout-dom-api`, `taproot`, `netrender`, `netrender_device`, `paint_list_render`.
- **Order:** Armillary → Netrender (with D5's crates) → Genet → Graphshell, after engine-split P3
  moves the Cambium family there (D7). Mere-resident crates in the closure publish from Mere.
- Source drift of crates "already published at matching deps" was not diffed.

## Phases

### P0. Rename `mesquite` to `mandrake` (D2, D3)
`cambium/crates/cambium/mandrake`, package and lib `mandrake`. The receipt schema id
`mesquite.commands/v1` is a wire name and stays.
- Done when: every Mere consumer checks on all targets (native and wasm32), `mandrake`'s tests
  pass, and Woodshed (root and its `host/ports` workspaces), Knot, Cleromancy, Isocosm, Turnstone and
  Murm's `apps/signalman-desktop` take the new name with their Mere pin bump. Knot, Isocosm,
  Cleromancy, Turnstone and Signalman also drop their `[patch.crates-io] accesskit` row, which
  pointed at Mere's removed patch, at the bump that reaches the remap.

### P1. Remove the blockers
- accesskit (D4): `cambium-a11y` remaps through accesskit's public `Node` API (8 vector and 7
  single NodeId properties, text selection, tree root, focus, action targets) with a fixture
  test setting every property and a serde key-set canary; drop `support/patches/accesskit` *(historical citation)* <!-- doc-audit: historical-path -->.
- vello (D5): publish the fork's sparse crates under Netrender names and point Netrender at them.
- iced/egui (D6): move `embedding-egui`/`embedding-iced` out of `cambium-rootstock` into a probe
  crate under `crates/probes` *(historical citation)* <!-- doc-audit: historical-path -->; Graphshell's `caller-owned-toolkit-bench` follows.
- Metadata: `publish = false` lifted where the closure requires it; Genet crates' inherited
  `repository` (servo/servo) corrected.
- Done when: each crate passes `cargo publish --dry-run` against registry-only dependencies
  in order, and the accesskit canary test fails when a property is left unmapped.

### P2. Publish in order
Waits on engine-split P3 (D7, met 2026-11-12): the Cambium family publishes once, from
Graphshell. Waits also on the composition plan's API review (D8). A dry run of a crate needs
its unpublished dependencies in the registry, so across repositories the dry runs can only run
as a ladder, each repository after the one below it has really published (Findings, 2026-11-20).
- Done when: every crate in the closure is on crates.io at the planned version, consumers' exact
  pins are updated, and the Dramatis application builds from registry versions alone.

### Open after P2

**Repository handoff, 2026-12-14.** The [split](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
moved the toolkit into `cambium.git`. Its `mere-surface-api` package
still forwards to `surface-api`. Mark, 2026-12-14: retain it until the
Turnstone and Graphshell synthesis branches absorb the migration from main.
Retire it only after the last import and downstream patch have gone and
fresh resolution confirms the change. See
`cambium/design_docs/cambium_docs/implementation_strategy/2026-12-14_split_closeout_plan.md`.

Found while finishing P1 and publishing, 2026-11-20 and 2026-11-21. The first five are closed by
D12 to D15 and kept for their facts; the rest are open.

- **`genet-presenter`'s `native-webgl` feature** takes optional dependencies on `genet-runtime`
  and `genet-webgl`, both unpublishable. Either they join the chain or the published crate
  goes without the feature. Ruled: they join the chain (D14). The feature gates one module (`src/webgl.rs` and `src/webgl/`),
  and Genet's `ortet` port and Turnstone's `scripted-webgl` feature turn it on.
  `genet-runtime` reaches `genet-browsing`, `script-engine-api` and `xpath`; `genet-webgl`
  reaches `genet-compositor` and `genet-essl`; none of those is in the chain.
- **`cambium-desktop` builds against a local patch of `light-file-dialog`**
  (`host/support/patches/light-file-dialog`: it "reuse[s] the Windows password class across
  cancellation and sequential prompts"). Ruled: the patched copy publishes under our own name
  (D15) as `cambium-dialog` 3.21.3.
- **`host/` patches `document-session-api` to Genet's git main**, to share one input vocabulary
  with Webcue. It differed and republished at 0.2.0 with Genet's rung.
- **`mere-kernel` on the registry is 0.0.3 and cannot follow main**, which needs Mere's `mere`
  0.1.0 (registry: 0.0.1) and the unpublished `mere-rdfc`. `incipit`'s `graph` feature takes
  it. In registry form that feature builds, against the old kernel and with second copies of
  `hest` and `muniment` in the graph. No chain crate turns the feature on.
- **`graphshell-endpoint` differs from its registry copy** and is outside the chain's closure.
- **Version numbers.** All forty drifted crates republish (D12) with D11's numbering. Each
  rung's numbers go to Mark with its list.
- **The dry runs are a ladder.** `cargo package --list` passes for Genet's four new crates and
  Graphshell's six, but it resolves nothing. A real dry run of a crate needs its dependencies
  in the registry, so each repository's dry run follows the publish of the one below it: the
  vello fork, Netrender, Armillary, Genet, Graphshell's root, then `host/`.
- **Rows that still take the vello fork by git.** Netrender 0.2.0 takes the fork's crates from
  the registry, so a consumer row that names the fork's branch puts a second source of the same
  crate in the graph. Graphshell's `host/` had two and now takes the registry's. Cleromancy,
  Emblem, Inker, Isocosm, Woodshed and Turnstone's web port instead patch crates.io to the
  fork's branch, which keeps one source inside each of those workspaces but is no longer
  needed. Genet's workspace has an unused `vello_cpu` row naming a package the fork no longer
  has. Emblem's `pictograph` has a dev-dependency on `netrender_device = "=0.1.2"` from the
  registry beside a git row for the same crate.
- **A bump on a branch-tracked repository no longer moves its consumers** (D13). Netrender's
  0.2.0 needed exact-pin moves in six repositories in dependency order; rows are now lower
  bounds, so a consumer resolves across a bump without an edit.
- **The build wrapper refuses `cargo publish` and `cargo package`.** A dry run therefore runs
  as `publish --dry-run --no-verify` directly, which compiles nothing, followed by a wrapper
  build of each tarball. A real publish would run with `--no-verify` after that build, or the
  wrapper learns the two subcommands.
- **Inker and wgpu-cue** carry git-only rows (`webcue`, `grafting-frame`) that matter only if
  `uxtree` needs a newer `inker` than the registry's.

## Decisions

- **D1. Publish the app's GUI dependencies first (Mark, 2026-11-05):** "3, then 2", over
  tracking `mere.git` by rev or main from the start: publish, and track main for anything not
  yet publishable. Reaffirmed as "Full wave now" after the closure was shown at about eight
  crates, and pursued after it grew to about thirty with the blockers below examined.

  Links: summary The Dramatis app's GUI chain goes to crates.io; mere.git main is the interim.

- **D2. `mesquite` becomes `mandrake` (Mark, 2026-11-05):** "Mandrake", over `rhizotron`,
  `herbarium` and `burdock`; `mesquite` is taken on crates.io by an unrelated crate. Rhizotron
  is banked as a pane name. Outcome: new.

  Links: summary The scenario lane publishes as mandrake.

- **D3. Rename everywhere, consumers now (Mark, 2026-11-05):** "Rename everywhere", over a
  package-only rename; and "Now, in this wave" for Woodshed, Knot, Cleromancy and Isocosm,
  confirmed "Rename now regardless" when the wave's size was shown. Outcome: new.

  Links: summary Package, lib and imports take mandrake in Mere and its four consumer repositories now.

- **D4. Drop the accesskit patch (Mark, 2026-11-05):** "Drop patch, public-API remap", over a
  renamed fork and over keeping the patch. Put to Mark on finding every NodeId carrier public
  in accesskit 0.25.1 and no mapping API in 0.25.2. Outcome: new.

  Links: summary cambium-a11y remaps through accesskit's public API with an exhaustiveness canary; the local patch goes.

- **D5. Publish the vello sparse fork under Netrender names (Mark, 2026-11-05):** "Publish
  renamed sparse crates", over registry 0.3.0 with a pre-flight and over authorizing
  upstreaming. Put to Mark on finding Netrender's CPU path calling fork-only `FlattenError`
  refusal (`sessions.rs:345,352,553`, `webgl.rs:341`) and the fork's tolerance fix (`SQRT_TOL`
  0.5 → 1/16). Follows the `netrender-vello` precedent. Outcome: applies that precedent.

  Links: summary The fork's sparse vello crates publish under Netrender names, keeping exact curve refusal and the tolerance fix.

- **D6. Bench embeddings leave rootstock (Mark, 2026-11-05):** "Move to a probe crate", over
  dropping them and over pinning iced 0.14. The iced/egui embeddings serve only Graphshell's
  `caller-owned-toolkit-bench`; iced is an unreleased master rev. Outcome: new.

  Links: summary Toolkit-embedding benches live in a probe crate; published rootstock carries no git dependency.

- **D7. Publish after the move, from Graphshell (Mark, 2026-11-07):** "After P3, from
  Graphshell", over publishing from Mere now and over holding the wave. Put to Mark on finding
  that engine-split P3 moves the Cambium family, `mandrake` and `persona-picker` included, to the
  Graphshell repository. Consumers track git main meanwhile and repoint `mere.git` to
  `graphshell.git` at P3. Outcome: refines D1 (registry first, git main as the interim) and
  reorders the closure.

  Links: plans engine-split P3 · summary The Cambium chain publishes once, from Graphshell, after engine-split P3; consumers track git main until then.

- **D8. P1 now, the publish after the API review (Mark, 2026-11-20):** put to Mark on a
  survey finding the closure at 54 crates in eight repositories, the Dramatis application
  gone, and P1 unfinished (Findings, 2026-11-20). Four cards. "P1 now, publish later
  (Recommended)": finish the blockers and take every crate through a publish dry run in order;
  the real publish waits for the composition plan's P6 API review, so the API is not fixed on
  crates.io before it is reviewed, and Mark sees the list before anything is published; over
  "Full wave now", "Close the plan unpublished" and leaving it. Outcome: refines D1 and D7.

  Links: draws on cambium-publish D1, cambium-publish D7 · summary P1 is finished now; the publish waits on the composition plan's API review and on Mark seeing the list.

- **D9. The vello sparse crates take one-hyphen names (Mark, 2026-11-20):** the names recorded
  on 2026-11-06 (`netrender-vello-common`, `-cpu`, `-gpu`, `-gpu-shaders`) carry two hyphens and
  were not yet claimed. "Shorten them (Recommended)", over keeping them as recorded and over
  deciding at publish time; then, of three sets all free on crates.io that day, "sparse, cpu,
  hybrid, shaders": `netrender-sparse` (the common crate), `netrender-cpu`, `netrender-hybrid`
  (upstream's `vello_hybrid`) and `netrender-shaders`. Library names stay (`vello_common`,
  `vello_cpu`, `vello_hybrid`, `vello_sparse_shaders`); `netrender-glifo` and the published
  `netrender-vello` are untouched. Outcome: refines D5.

  Links: draws on cambium-publish D5 · summary The fork's sparse crates publish as netrender-sparse, netrender-cpu, netrender-hybrid and netrender-shaders.

- **D10. The GPU and shader crates are `netrender-gpu` and `netrender-wesl` (Mark, 2026-11-20):**
  put back to Mark the same day on two errors in what D9 was offered on. The GPU crate's
  library is `vello_gpu` in the fork and upstream, and "hybrid" is only Netrender's dependency
  alias; and `netrender-vello-shaders`, the classic Vello shaders, is already published, so
  `netrender-shaders` would sit beside it. "sparse, cpu, gpu, wesl (Recommended)":
  `netrender-sparse`, `netrender-cpu`, `netrender-gpu` and `netrender-wesl` (the shader
  sources are WESL), all free that day; over keeping D9's four and over changing only one of
  the two. Library names are `vello_common`, `vello_cpu`, `vello_gpu` and `vello_gpu_shaders`.
  Outcome: amends D9.

  Links: amends cambium-publish D9 · summary The sparse crates publish as netrender-sparse, netrender-cpu, netrender-gpu and netrender-wesl.

- **D11. Netrender's changed crates take minor bumps (Mark, 2026-11-20):** "Minor bumps", over
  patch bumps throughout. It was offered as 0.2.0 for `netrender`, `paint_list_render`,
  `paint_list_api` and `netrender_device`, with `netrender_text` at 0.1.2, on the size of the
  changes; the public APIs were not compared. `netrender_text` goes to 0.2.0 with the others:
  its functions take `netrender::Scene`, so a 0.1.x built on Netrender 0.2 would break callers
  under a compatible number. That correction is not Mark's; it goes to him with the publish
  list. The fork's `netrender-vello` goes to 0.11.1 first, because Netrender uses the
  diagnostics module that 0.11.0 was published without, and the change is additive.

  Links: summary Netrender's five crates publish at 0.2.0 after netrender-vello 0.11.1.

- **D12. Everything that differs republishes (Mark, 2026-11-21):** "1", the first of three
  choices put to him: republish every chain crate that differs from its registry copy,
  repository by repository; republish only what a new crate fails to build against; or stop at
  the renderer and leave the chain above Armillary on git. The numbering was offered with the
  choice as D11's: a minor bump where source changed. A patch bump where only a non-source file
  changed (`hodograph`'s README) is not Mark's ruling; it goes to him with the list. Each rung
  still goes to Mark with its list and dry run before it publishes.

  Links: summary Every chain crate that differs from its registry copy republishes, rung by rung.

- **D13. Requirements are lower bounds (Mark, 2026-11-21):** "only lower bounds on pins; don't
  constrain progress". A row on a chain crate says `>=x.y.z` and nothing else, in every
  repository, so a bump on a tracked main does not stop a consumer resolving and no pin moves
  with a publish. Inside a workspace a row on a bumped crate rises to the new version. Across
  repositories a row keeps the lower bound it had: raising it would stop one main resolving
  until the other had pushed or published. A published crate therefore resolves the newest
  release of each dependency, breaking or not.
  Outcome: supersedes the constraint that exact pins move in every consumer with each bump.

  Links: summary Rows on chain crates carry only a lower bound, so a bump never breaks a consumer.

- **D14. The WebGL crates join the chain (Mark, 2026-11-21):** "Publish 'em, renaming as
  needed", over moving the `native-webgl` module to a git-only crate or leaving
  `genet-presenter` on git. `genet-runtime`, `genet-webgl`, `genet-essl`, `genet-compositor`
  and `genet-browsing` publish under their own names, which are free. Servo owns `servo-xpath`
  on crates.io, so Genet's xpath crate is `genet-xpath`. `script-engine-api` is already
  published and keeps its name.

  Links: summary genet-presenter's native-webgl dependencies publish, with the xpath crate renamed genet-xpath.

- **D15. The dialog fork publishes as `cambium-dialog` (Mark, 2026-11-21):** "Yes and yes" to
  two questions, the second offering to publish the patched `light-file-dialog` under our own
  name as was done for taffy, parley and fjall (recommended), or to publish `cambium-desktop`
  against upstream and lose the Windows fix in registry builds; the second "yes" was read as
  the recommended one. Then "Bring names", and to `cambium-dialog` (recommended, the branch's
  name), `mere-dialog` or `mandrake-dialog`: "Publish the recommended names". The library name
  stays `light_file_dialog`.

  Links: summary cambium-desktop's patched light-file-dialog publishes as cambium-dialog.

## Findings

- 2026-11-21: renaming a patched copy breaks consumers that patch the old name to it. Turnstone
  and Isocosm had `[patch.crates-io] light-file-dialog` rows naming Graphshell's git, which
  stopped resolving when the copy became `cambium-dialog`; a fresh resolve of Turnstone found
  it. Both rows are removed, with Cleromancy's deny skip for the duplicate.
- 2026-11-21: the 2026-11-20 closure skipped optional and test-only dependencies. Counting
  them, `cambium`'s `persona-picker` feature reaches `dramatis` and through it `gaz`; both
  differ from the registry, whose `dramatis` 0.0.5 asks for `personae ^0.3.1`. They join
  Graphshell's rung. A test-only dependency with a version also has to resolve at publish, so
  the publish order counts those rows.
- 2026-11-21: crates.io admits five new crate names at once and then one every ten minutes.
  Genet's rung has ten new names and Graphshell's five.
- 2026-11-21: a crate that matches its registry copy still republishes when a crate it names
  is bumped. The registry's `genet-events` 0.0.1 asks for `genet-scripted-dom ^0.1.2`, so
  beside a `genet-scripted-dom` 0.2.0 it would bring a second copy of the DOM types. It goes to
  0.1.0 with Genet's rung. `genet-text`, `genet-paint-types` and `genet-taffy` name no bumped
  crate and stay.
- 2026-11-21: Eidetic and Dramatis publish as one rung. `eidetic` takes `personae` and
  `insigne` (its default `pack-signing` feature), `sporran` takes `eidetic` and `muniment`, and
  Mere's `catchment` takes both repositories' crates, so the order is `muniment`, `periplus`,
  `hodograph`, `insigne`, `personae`, `notochord`, `eidetic`, `sporran`, `catchment`. Dramatis
  takes `eidetic` and `muniment` from the registry with no patch, so its `gaz`, `castellan`,
  `castellan-client`, `dramatis-resident` and `djinn-custodian` build against the new versions
  from the moment they publish. `webcue` needs Genet's `document-session-api` and moves to
  Genet's rung. The vendored `mere-fjall` and `mere-lsm-tree` sources match the registry.
- 2026-11-20, each already-published first-party crate that the six `host/` crates reach was
  compared with its published copy (the files `cargo package --list` names against the
  registry's tarball, and dependency requirements against the published manifest; nothing
  built). **40 of 46 differ.** Identical: `engine-observables-api`, `genet-events`,
  `genet-paint-types`, `genet-text` (Genet), `backstep` (Graphshell), `grafting-frame`
  (wgpu-graft). Different, by repository: Genet 13 (`genet-livery` by 108 files, `livery` 32,
  `genet-scripted-dom` 18, `buckram` 14); Graphshell 18 (`cambium` by 121 files, `scenomise`
  46, `incipit` 34, `scenograph` 25; `cambium-winit` still asks for `cambium 0.3.3`); Dramatis
  all four; Eidetic all four (`hodograph` in one non-source file); Inker both; Mere's
  `catchment`; wgpu-cue's `webcue`. With the eight new crates that is 48 publishes above
  Armillary, in the order Eidetic, Dramatis, Mere, wgpu-cue, Genet, Inker, Graphshell's root,
  `host/`. A new crate published against a stale registry copy of its dependency builds only if
  it uses nothing added since; that was not tested.
- 2026-11-20: `genet-scripted-dom` takes `regress` 0.11.1 from a local patch
  (`support/patches/regress-0.11.1`); a published copy resolves upstream's. The patch is a
  two-line parser fix for nested negated Unicode sets. Upstream has since released 0.12.0, and
  0.12.0 carries the same fix, and `genet-scripted-dom`'s three pattern tests pass on it. On
  the rung's branch the row takes the registry's `>=0.12.0`; the vendored copy is then unused
  and still in the tree. The same
  holds for Genet's other patch directories (`fontique`, `parley`, `taffy`, `sonic-rs`,
  `gpu-allocator`) wherever a chain crate reaches them.
- 2026-11-20, a survey of each repository's main (manifests read, nothing built; counts skip
  dev and optional dependencies, so feature-gated edges are approximate):
  - **The closure is 54 first-party crates** across Armillary, Netrender, the vello fork, Genet,
    Graphshell (root and `host/`), Inker, Eidetic, Mere and wgpu-cue. 29 are on crates.io, all
    owned by one account; 14 are new names, all free; about 20 published crates have a
    dependency set that differs from the registry's at the same version and need a bump.
  - **The first consumer is gone.** `dramatis/Cargo.toml` (lines 22 to 23): "There is no
    application here"; no Dramatis manifest names a cambium crate (cycle-breaks D26). Six
    repositories take the chain from `graphshell.git` main: Turnstone, Knot, Woodshed, Isocosm,
    Cleromancy and Murm's Signalman.
  - **P1 left undone.** D6: `embedding-egui` and `embedding-iced` are still features of
    `cambium-rootstock`, with `iced_wgpu` at a git rev. Genet's workspace still inherits
    `repository = servo/servo` and `publish = false` (`genet/Cargo.toml` 124, 129). Git-only
    rows with no version: `genet-render`, `genet-presenter`, `genet-winit` and
    `document-session-api` in `host/Cargo.toml`; `webcue` in Inker and `grafting-frame` in
    wgpu-cue; cambium's optional `tinct` is path-only.
  - **Local patches do not travel.** `cambium-desktop` builds against a `[patch.crates-io]`
    fork of `light-file-dialog`, and Genet's patch table redirects several crates to local
    copies; a published crate resolves the registry's versions instead.
  - **`persona-picker` is no longer a crate.** It is the cambium feature of that name.
  - **Forced order:** the vello fork, Netrender, Armillary (`apparatus-core`), Genet,
    wgpu-cue and Inker where a republish is needed, Graphshell's root, then `host/`
    (`cambium`, `cambium-winit`, `cambium-rootstock`, `cambium-a11y`, `mandrake`,
    `cambium-desktop`).
- 2026-11-05: `persona-picker` alone is publishable today: its name is free and `cambium`,
  `dramatis` and `personae` are published.

## Progress

- 2026-11-21: Graphshell's rung published (Mark: "Publish the recommended names"), from
  Graphshell `f7b8823d` and Dramatis `ab38462`: the 18 republished crates, `cambium-rootstock`
  0.1.0, `cambium-a11y` 0.3.0, `mandrake` 0.1.0, `cambium-desktop` 0.1.0, `cambium-dialog`
  3.21.3, `dramatis` 0.1.0 and `gaz` 0.1.0. Graphshell's main had moved in `chirograph` and
  `graphshell-client`, so the 25 were repackaged and rechecked from their tarballs against the
  live registry, default and all features, before the push. Afterwards Turnstone's main
  resolves from scratch with one source per chain crate, and a crate outside the family that
  names the six `host/` crates checks from 573 registry packages and no git source.
- 2026-11-21: Genet's rung finished: all 29 are on crates.io at the planned versions.
- 2026-11-21: Graphshell's rung is prepared and not pushed (D12, D15): 22 crates, the dialog
  fork under the provisional name `cambium-dialog` 3.21.3, and Dramatis's `dramatis` and
  `gaz`. All 25 package, and their unpacked tarballs check together on default features and on
  all features, with Genet's rung patched in from its tarballs. No tests ran.
- 2026-11-21: Genet's rung is publishing (Mark: "Yes and yes") from Genet `9d57062e20d`,
  wgpu-cue `e20862b` and Inker `76cc0ed`. 25 of 29 are on crates.io; `genet-xpath`,
  `genet-runtime`, `genet-presenter` and `genet-winit` wait on the registry's limit on new
  names.
- 2026-11-21: Genet's rung is prepared and not pushed (D12, D14), with wgpu-cue's `webcue` and
  Inker's two crates. 29 crates are committed on local branches, package, and check together
  from their unpacked tarballs with only each other patched in, `native-webgl`, `genet-donor`
  and `markdown` on; the resolve holds one version of every first-party crate. Graphshell's
  and Inker's `script-engine-api` rows took lower bounds first. No tests ran beyond
  `genet-scripted-dom`'s pattern tests.
- 2026-11-21: the Eidetic, Dramatis and Mere rung published (Mark: "1. Yes"). `muniment` 0.3.0,
  `periplus` 0.2.0, `hodograph` 0.1.1, `insigne` 0.1.0, `personae` 0.4.0, `notochord` 0.2.0,
  `eidetic` 0.1.0, `sporran` 0.1.0 and `catchment` 0.2.0 are on crates.io from Eidetic
  `4f3fc7f`, Dramatis `4dd0cb8` and Mere `63d07ed30`.
- 2026-11-21: the Eidetic, Dramatis and Mere rung is prepared and not pushed (D12). `muniment`
  0.3.0, `periplus` 0.2.0, `hodograph` 0.1.1, `eidetic` 0.1.0, `insigne` 0.1.0, `personae`
  0.4.0, `notochord` 0.2.0, `sporran` 0.1.0 and `catchment` 0.2.0 are committed on a local
  branch in each repository. All nine package, and their unpacked tarballs check together with
  only each other patched in, on default features and on all features. Dramatis's whole
  workspace checks against the new `eidetic`, `muniment`, `periplus` and `hodograph`. No tests
  were run.
- 2026-11-21: rows on the chain's crates are lower bounds on every main (D13): 173 rows across
  Cleromancy, Distillery, Dramatis, Eidetic, Emblem, Gemot, Graphshell, Inker, Isocosm, Knot,
  Mere, Murm, Netrender, Turnstone, wgpu-cue and Woodshed, in dependency and patch tables.
  `receipts/` manifests were left as they were. Nothing else in a manifest changed, and the
  three repositories that track a lock (Emblem, Netrender, wgpu-cue) still resolve with it.
  Nothing was built.
- 2026-11-21: the Netrender rows are `>=0.2.0`, no longer `=0.2.0`, in all six consumers (Mark:
  "the lower bound remains 0.2.0, the upper bound includes all values above 0.2.0"). An exact
  requirement stops resolving once Netrender's main moves. Each commit is named in its own
  repository's log; nothing resolves differently while main carries 0.2.0.
- 2026-11-20: Armillary's rung published (Mark: "Go ahead"). `apparatus-core` 0.1.0 is on
  crates.io from Armillary `0bad2d7`; it packaged and built from its tarball with and without
  `serde`.
- 2026-11-20: Netrender's rung published (Mark: "Publish and push"). `netrender`,
  `netrender_device`, `netrender_text`, `paint_list_api` and `paint_list_render` are on
  crates.io at 0.2.0 from Netrender `4f00a4553`, and a crate outside the family resolves the
  whole renderer from the registry. The `=0.2.0` pins are on main in Genet (`ba4a4740756`),
  Inker (`9f1c9eb`), wgpu-cue (`0db46c3`), Emblem (`ac930ad`), Graphshell (`69d010ff`) and
  Turnstone (`19239856`); each resolves with one source per Netrender crate. wgpu-cue's and
  Emblem's locks moved to current Genet with the pin and were not built here.
- 2026-11-20: `netrender-vello` 0.11.1 published (Mark: "Publish 0.11.1"), from the fork at
  `8e76ca38`. Netrender's rung is dry-run and not pushed: with every vello row on the
  registry the workspace checks, the five crates package at 0.2.0, and each builds from its
  tarball. The pin moves are committed on local branches in the six repositories. Genet and
  Inker resolve against the local 0.2.0; Graphshell's `host/` and Turnstone cannot until Genet's
  main carries its move; Emblem and wgpu-cue track a lock, so theirs waits on the pushes and
  moves the lock with the pin.
- 2026-11-20: Netrender's rung prepared and not pushed (D11). The fork's `mark-ik/all-vellos`
  is `8e76ca38` with `netrender-vello` at 0.11.1; it packages and builds from its tarball, and
  is not published. On a Netrender branch the five crates say 0.2.0 and the sparse rows take
  registry versions; the workspace checks with `vello-all` and `serde`. Its own dry run waits
  on 0.11.1 reaching the registry.
- 2026-11-20: P2's first rung published (Mark: "Go ahead"). `netrender-sparse`,
  `netrender-cpu`, `netrender-wesl` and `netrender-gpu` 0.3.0 and `netrender-glifo` 0.4.0 are
  on crates.io from `mark-ik/all-vellos` at `b55d11f9`, and a crate outside the fork resolves
  all five from the registry. Netrender still takes them from the fork's branch; its rung
  moves those rows to registry versions.
- 2026-11-20: the ladder's first rung is dry-run and not published (Mark: "Dry run first"). The
  fork's five sparse crates package from `mark-ik/all-vellos` at `b55d11f9`, and each builds
  alone from its packaged tarball with its siblings patched in. All five names are free on
  crates.io under both spellings. The run found the four READMEs still linking upstream's
  crate pages (badges and documentation links); `b55d11f9` points them at the netrender names.
  Netrender's lock stays on `551cd5da`, which differs only in those READMEs.
- 2026-11-20: D10's rename landed. The fork's `mark-ik/all-vellos` is `551cd5da` and Netrender's
  main `1c375bd5d`, moved together; Netrender's workspace checked against the renamed crates
  first, with `vello-all` and `serde` (`--all-features` turns on a wasm-only feature that
  refuses a native build). Turnstone's deny reasons name `netrender-wesl` (`c8b749be`).
- 2026-11-20: Graphshell's host manifests (`aa1f31a4`): `cambium-rootstock`, `cambium-a11y`,
  `mandrake` and `cambium-desktop` are publishable; `genet-render`, `genet-presenter`,
  `genet-winit`, `document-session-api` and `tinct` carry versions on their rows; the `host`
  workspace still resolves. What remains is under "Open before P2".
- 2026-11-20: the D10 rename is prepared on the vello fork and not pushed (`551cd5da` on a
  local branch off `mark-ik/all-vellos`: nine files, package names and both lock files only;
  `cargo metadata --locked` passes in the root and in `fuzz/`). The fork's branch and
  Netrender's manifest have to move together, since Netrender takes the fork by branch and
  consumers track no lock; Netrender's side is not yet built.
- 2026-11-20: Genet's P1 metadata landed (Genet `e75a72ce34b`, manifests only, nothing built):
  the chain's crates name `merely-made/genet`, with the workspace default left at servo/servo
  for the vendored media crates; `genet-render`, `genet-presenter` and `genet-winit` are
  publishable; path dependencies between the chain's crates carry versions. Open for the
  publish list: `genet-presenter`'s `native-webgl` feature takes optional dependencies on
  `genet-runtime` and `genet-webgl`, both unpublishable; and Genet takes `netrender`,
  `paint_list_api` and `paint_list_render` by git with a version, so Netrender publishes first.
- 2026-11-20: survey taken and D8, D9 ruled. P1's remainder started: the embeddings move (D6)
  first, on Graphshell.
- 2026-11-20: D6 done (Graphshell `9163ad09`). The embedding module is the probe crate
  `cambium-embed` at `cambium/testing/cambium-embed`, a member of the Cambium workspace; rootstock
  has no egui or iced dependency and no `embedding` features, and `cambium_rootstock::embedding`
  is gone. Nothing else used it; no `caller-owned-toolkit-bench` exists in any manifest. The API
  review the publish waits on will include its tier 2 (`cambium-composition D17`).
- 2026-11-06: P1's Vello item done (D5). The fork's sparse crates are `netrender-vello-common`,
  `-cpu`, `-gpu`, `-gpu-shaders` (0.3.0) and `netrender-glifo` (0.4.0; Mark, 2026-11-06,
  "netrender-glifo"), with library names unchanged, on `mark-ik/all-vellos` at `7784613` on top
  of `dfb9b53b` (Mark: "Branch tip dfb9b53b"). Netrender `ad4be200e` takes them; its lock is a
  pure rename. A combined `cargo publish --dry-run` packages and verifies all five against
  cargo's temporary registry. Netrender's `vello-all` tests pass except three Classic-path GPU
  tests that fail identically on the parent (`compose_into_01_identity_matches_render`, two
  `cast_slice` alignment panics); no Netrender test triggers `CurveFlattening`, which only the
  fork tests.
- 2026-11-06: P0 done. The rename reached every consumer in the same round that restored the
  family source convention (family brief, "Family source convention", upheld 2026-11-06):
  Woodshed 17ff090d, Knot 40ac979, Cleromancy 4df159b, Turnstone 5be7608c, Murm/Signalman
  1aebf9c1542, Isocosm 26306b02. Each also dropped its accesskit-from-Mere patch row. The
  `mesquite.commands/v1` wire id and Isocosm's `mesquite_byte_scope` receipt key stay.

- 2026-11-05: closure mapped; blockers examined; D1 to D6; P0 rename landed in Mere.
- 2026-11-05: accesskit remap (`cambium-winit-a11y/src/remap.rs`) replaces the patch: 28
  `cambium-a11y` tests pass, including a fixture over all 16 NodeId properties and a canary that
  reads AccessKit's own `Properties` schema; Mere and the standalone `native-id-consumer` probe
  resolve registry accesskit. The probe's dependency also had a stale package name, fixed.
