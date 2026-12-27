# Cambium split: rehearsal and live cut

[Plan](../2026-12-14/2026-12-13_cambium_split_plan.md).
The initial isolated trials used synthetic commits. Live revisions are identified separately below.

## 2026-12-13: integration and export

- Inputs: Graphshell main `49633f0f` and hosting-contract `34585392`.
  The merge preview returned six content conflicts, fourteen file-location
  conflicts and one rename/rename. Kept the identical archive at its newer
  location. Six files outside the conflict list still used the old Rust
  import in Cambium or Pelt.
- In an isolated checkout, joined both histories, kept version 0.3.0 for
  the API and the old-name re-export, and lifted curation. A first generated
  manifest also inserted rows in comments containing the workspace section
  name. The TOML parser caught it. Corrected the edit to match the header.
- `cargo test --offline --workspace --all-features` at the combined contract
  root: 465 passed. This includes the original subgraph and fold wire tests.
  It does not exercise the separate host workspace.
- Exported only main's selected paths using Git history filtering. An initial
  filename callback failed on an already-excluded path. The next export
  passed Git processing but failed comparison with the selected source:
  `host/crates/cambium/cambium-rootstock/src/owned_layout/incremental_tests.rs`
  had blob `0a4c47ed` instead of `f785a87f`. Restored the exact source blob
  in a follow-up commit in the local export. Compared all 1,003 selected
  entries (mode, object ID and path) before layout edits: zero differences.
  `git fsck --no-dangling` passed. The corrected filtered history had 1,185
  commits, included the earlier Cambium, Uxtree, Mesquite and Scenomise paths,
  and had zero changes outside the selection. Excluded the four view
  directories and the old nested workflow. This tests the history available
  in Graphshell, not reconstruction from outside repositories.

## 2026-12-13: Cargo sources and negative control

Isolated checkouts under `Code/testing/graphshell/cambium-split/`. Cargo
1.100.0, Windows x86-64, stable. The Git cache used local objects and isolated
branch refs at the real dependency URLs. A fresh lock means
`cargo generate-lockfile --offline` starting without a lock, using the cached
registry and Git inputs. It does **not** test remote publication, an empty
registry cache or a future main. Existing worktrees and the ordinary Cargo
home were not switched to rehearsal revisions.

| Repository | Input main | Affected manifests | Cargo roots |
| --- | --- | ---: | ---: |
| Distillery | `3a287a73` | 2 | 2 |
| Retinue | `addfc3db` | 1 | 1 |
| Turnstone | `23e7089e` | 3 | 2 |
| Knot Editor | `a1f1bcd2` | 2 | 2 |
| Cleromancy | `60005a40` | 2 | 2 |
| Isocosm | `1a8aa607` | 6 | 6 |
| Woodshed | `b7d19284` | 6 | 5 |
| merelyllc.com | `c29a1e11` | 2 | 2 |

- Integrated host resolution passed. Exported workspace: 22 members including
  the re-export, plus the excluded dialog fork. Standalone lock: 993 packages,
  eight packages from Graphshell, all in the contract workspace. No Incipit
  or Mere Git source. The retired Graphshell source also resolved with
  Cambium as a consumer of its contract root.
- Negative control: switched Graphshell to the retirement tree while leaving
  Distillery unchanged. Cargo exited 101: the Graphshell Git patch location
  no longer contained `cambium`. Restored the combined Graphshell tree;
  Distillery resolved. Both Distillery and Athanor then resolved against
  Cambium with the temporary redirects.
- Reversed the direction for the still-local Graphshell host: an already
  migrated Distillery plus the host's temporary Cambium-to-path patch
  resolved to one local toolkit. Host resolution after retirement also passed.
- Mixed-source check: all 22 sibling roots resolved with direct and registry
  rows switched and a root patch redirecting residual Graphshell requests
  for moved packages to Cambium. In each lock the moved packages came from
  Cambium and contract packages from Graphshell, once per name. This checked
  each switched root, not every already-switched dependent after every
  hypothetical push.
- Final-source check: 164 Git URL rows across 24 affected manifests
  (152 distinct manifest/section-kind/package combinations, counting
  repeated declaration sites once). All 22 roots resolved again after
  removal of the old package sources and temporary redirects. All 44
  consumer locks passed the source and duplicate-name checks. Each root
  selected the same set of moved packages before and after retirement.
  Compared the final manifests with a direct URL-only change using parsed
  TOML. All were equivalent.

## 2026-12-13: exported workspace

- `cargo check -p cambium --lib` passed both by default and with
  `--features frozen-table` (warnings). Normal/build `cargo tree` contained
  graphshell-client only with the feature enabled; neither tree had Incipit.
- `cargo test -p surface-api -p mere-surface-api -p control-tokens -p scenomise --lib --test span_edits`:
  286 passed, including three span-edit tests using local template fixtures.
  The old-name crate compiled; it has zero unit tests.
- `cargo test -p scenograph --lib`: 107 passed. `cargo test -p cambium --lib`:
  495 passed, including the frozen projection tests.
- `cargo check -p cambium --lib --target wasm32-unknown-unknown` passed.
  The host's `cargo check -p incipit --lib` also passed against the
  re-export. The workspace checks emitted warnings.
- Local evidence: `Code/testing/graphshell/cambium-split/review/`.
  Verified the standalone Cambium Git bundle and the nine incremental
  bundles against their base histories. The source matrix and export
  commit map stay there. These are rehearsal objects, not publishable tips.
  The full host, native window, browser and eight application build/test
  suites were outside this dependency rehearsal.

## 2026-12-13: application builds after retirement

The first pass built 30 of 37 groups unchanged. Seven passed only after
diagnostic edits: resident, reservoir, caller-owned embed, Cleromancy,
Turnstone with `full-services`, Hocket and standalone Isomere with `host`.
Cleromancy and Hocket each exposed a second error during retries. The
original failures and patches remain in
`Code/testing/graphshell/cambium-split/builds/`.

The rerun used one set of ten local Git revisions, with all six file edits
committed before resolving the first root. Cambium stayed at `1506452415`.
Distillery, Retinue, Knot Editor and merelyllc.com kept their original
post-retirement revisions. The five incremental bundles restored onto the
original kit reproduced the tested trees and all six edited blobs.

| Rehearsal repository | Corrected tip | Change |
| --- | --- | --- |
| Graphshell | `7fb17a51f8` | Return a local refusal for the unsupported owner session plane. |
| Turnstone | `c4049f7071` | Supply Murm's 600-second redial ceiling for this run, without deciding a permanent setting. |
| Cleromancy | `231c12a4d5` | Carry Tabard measures through resolution and presentation. |
| Woodshed | `c188cf6124` | Use the audio backend's default block size and carry Tabard measures in Hocket. |
| Isocosm | `10833353e5` | Patch Isomere's registry dependency to Genet so both users share `document-session-api` 0.3.0. |

- **37/37 passed on the first attempt**, repeating the same
  `cargo build --offline --message-format=json-render-diagnostics` commands
  on Windows x86-64 MSVC and wasm32, dev profile, `CARGO_PROFILE_DEV_DEBUG=0`
  and `CARGO_INCREMENTAL=0`. Warnings remain.
- All 24 roots (Cambium, Graphshell host and 22 consumer roots) started
  without locks. After normalizing the changed Git revisions, all resolved
  package records, checksums and dependency edges matched the prior graphs.
  The comparison used the corrected single-source graph for Isomere and
  the original graphs elsewhere. Cambium resolved eight Graphshell contract
  packages and no host packages.
- Verified 38 Windows executable outputs across 37 names, counting both
  Turnstone configurations. Five browser modules passed `wasm-bindgen`
  0.2.129 with `--target web`: Graphshell, its physics worker, Woodshed,
  Redshank and the repository graph. Checked five WASI fixture binaries
  including the projection relay.
- Local matrix, commands, diagnostics, output digests, lock comparisons
  and bundle links: `Code/testing/graphshell/cambium-split/corrected/RESULTS.md`.
  These are build and link results for the recorded inputs, not runtime
  tests, a rerun of the test suites or a build of current publication tips.

## 2026-12-13: hosting contract merge on Graphshell main

Integrated `34585392` into `613759a9`, before the curation lift or export.
All 100 view paths followed the move. Compared with main, only the example
harness's scenario path changed inside those files. The four package names
are unchanged. Both surface package names resolve locally at 0.3.0.
The re-export let a Rust caller exchange `SettingValue` and `SurfaceDescriptor`
between the two names without conversion. Substituting the previous
independent `mere-surface-api` library produced two type mismatches.

- The first host build caught three obsolete `String` signatures on the
  new document review endpoint. After adapting them, paired review passed.
  The owner-route test sent `Close`, received a refusal with the original
  request ID and `beyond = false`, then read through that same route.
- Cambium's count assertion still expected 401 tokens. Main's compass
  change added `scope-controls-trail`; recounting the sheets found 402
  distinct names. Updated the expectation and reran the host suite.
- `cargo test --workspace --all-features` in the contract root: 456 passed.
  The selected host library suite across 12 packages passed 1,358 tests,
  including 373 resident and 501 Cambium tests. Scenomise's scene document
  and span edit integration tests passed six more.
- `cargo test --manifest-path host/Cargo.toml -p app-host -p settings-wit --tests`:
  19 passed, including one settings unit test also in the library run.
  The Wasm guest hosting another guest matched the native transcript.
  Across these runs 1,838 distinct tests passed; four were ignored.
- Cambium checked by default and with `frozen-table`. Normal/build trees
  included `graphshell-client` only with that feature; Incipit remains in
  both. Cambium and `cambium-web` checked for `wasm32-unknown-unknown`.
- `mere-resident` with `saved-views` linked `graphshell_native_host`,
  `djinn`, `djinn-devices` and `mere-reservoir-view` on Windows. The earlier
  37 application builds used the separate split rehearsal. Merge logs:
  `Code/testing/graphshell/hosting-contract-merge/`.

## 2026-12-14: contract lift

The two Rust source blobs moved unchanged. The contract workspace passed
with all features, including the subgraph wire tests, fold migration and
version refusal. Incipit's all-feature tests exercised the old import path
against the contract types. The Scenograph and Scenomise library tests and
the app-host relay and settings tests passed. See
`Code/testing/graphshell/cambium-split/main-rehearsal/` for local checks.

## 2026-12-14: live export and overlap

- Exported Graphshell `4b92e20bc7`, reconciled the Rootstock test parent,
  and checked all 1,012 selected paths, modes and blobs before relocation.
  Cambium `2ce7e873` passed 1,649 library tests (23 ignored), plus the scene,
  span and component catalog integration checks. Native and wasm checks passed.
  `3df74cbf` carries the Windows line-ending rules for four fixture files.
- Graphshell `bebd951567` redirected incoming toolkit sources to its local
  members. Consumer switches: turnstone `081cd83cb0`, knot-editor `f9b0649be2`, cleromancy `9d30afd510`, isocosm `d8d32aa3af`, woodshed `c8ad8f0377`, merelyllc.com `c6bf5f8bad`, retinue `f2faf77859`, distillery `517802bf84`.
- The 22 application roots, Graphshell host and Cambium resolved with
  one source per shared package at the overlap. Local checks and source
  mappings: `Code/testing/graphshell/cambium-split/main-rehearsal/`.
- All 37 application groups passed `cargo check` across the handoff,
  including the local Isocosm and Distillery candidates. These were compile
  checks, distinct from the earlier linked rehearsal. The Matrix tests
  passed after making resume refusal explicit. A test-only attested mesh
  fixture restored Distillery's library tests and allocator residue proof
  without changing production custody. Isocosm passed the all-feature,
  all-target check and manifest hooks; its separate whole-tree hook
  flagged three existing line-ceiling violations outside the change.

### Retirement control

- The resident, saved views, panel and relay checked against the public
  toolkit. The relay, settings and shared curation type tests passed.
  The host resolved 18 Cambium packages and all 12 local contracts.
- Compared both host inputs to Scenomise's original Git blobs. Cartography
  passed all three checkpoint tests. The frozen suite on the unmodified
  `5496f5d8` archive and on the candidate each passed 25 of 28 tests with
  Genet `95730592`. Test names and assertion messages match exactly:
  `a_probe_can_reach_every_instance_by_carried_identity`,
  `a_probe_resolves_an_instance_by_its_announced_name` and
  `two_instances_sharing_a_name_stay_distinguishable`. The selectors use
  `graphics-object` and `graphics-symbol`, which the resolved role table
  does not include. Compare `original-coastal.log`, `coastal.log` and
  `probe-control.json` in the local checks directory.

### 2026-12-14: live cut complete

Graphshell `1e65eaf9` consumes Cambium `3df74cbf`. The final consumer commits,
after removing the temporary patches, were:

| Repository | Revision | Independent roots |
|---|---|---:|
| turnstone | `98a4fd0e00` | 2 |
| knot-editor | `0b3a3313c3` | 2 |
| cleromancy | `097157ff36` | 2 |
| isocosm | `47b601c826` | 6 |
| woodshed | `7fdaa3a6aa` | 5 |
| merelyllc.com | `a7822ce21a` | 2 |
| retinue | `52782a77f9` | 1 |
| distillery | `f240b26c9f` | 2 |

All 164 declaration and registry-patch changes across 24 manifests preserve
their other settings. Fresh resolution passed before and after redirect
removal, then on the published tips. The 22 direct roots, Graphshell host,
Cambium and three transitive roots each have one source per shared type.
Uxtree now reaches wing integration via Cambium. The default toolkit tree
excludes graphshell-client; `frozen-table` includes it. Neither includes
Mere or Incipit.

All 37 application groups passed `cargo check` again without redirects.
These are native and wasm compile checks, distinct from the linked rehearsal.
The pre-existing probe failures above and Isocosm's whole-tree ceiling
findings remain. Both Isocosm fast-forwards preserved the staged diff.

### 2026-12-14: linked live applications

All 37 groups passed `cargo build --offline` in the dev profile on Windows
x64. The 24 roots used the ten published tips: Cambium `42736a78`,
Graphshell `4b759b56` and the eight consumer revisions above. The accepted
runs matched the cutover lock hashes and output sets, without rehearsal
redirects. Cargo reported each final artifact freshly built. The first
Isocosm link dropped five unused patch records. The package and edge lists
matched, and a repeat link preserved the lock.

- 25 native groups produced 38 executable links under 37 names. Turnstone
  default and full-services produced different executable hashes.
- Four browser groups produced six Wasm files including the notation helper.
  All five browser entry points passed `wasm-bindgen`. The eight groups
  that emit only Rust archives also got linked test harnesses or, for
  Cambium web, the accessibility example with its own browser binding.
  Five WASI guest artifacts were checked separately.
- Cambium passed 1,649 library tests (23 ignored) and three span-edit tests.
  App-host passed 12 tests and its separately invoked timing test. This
  checks linking and selected behavior, not interactive application startup.

Follow-up checks, separate from the published snapshot:

- Cambium `46c4c448`: the toolkit guard checks all 22 members at their
  new home and rejected three broken controls. Graphshell `40b7d52e`:
  the host kept all 1,595 resolved packages and their edges after removing
  30 unused workspace entries and the unused wgpu-cue patch. All four host
  groups rebuilt. The desktop smoke example linked; the four platform
  drivers passed syntax and routing checks, not window-system trials.
- Isocosm `eee78246`: the two GPU tests now check pixel identity and
  independently verified face ties. Vulkan and DX12 each matched 95 picks.
  Two broken controls failed. Isometer passed 500 tests (11 ignored).
  The fast-forward left the staged changes intact.
- Knot `4702a9b7`: tested the unsaved catalog state and used the desktop
  Save command so the guarded write updates the binding before review
  refresh. The desktop suite passed 396 tests (two ignored) and Knot relinked.

Six session-lock warnings cleared on separate non-incremental reruns.
The three frozen probe failures above matched the control again. The three
existing Isocosm line-ceiling findings, the site's unused legacy surface
patch and Turnstone's transitive `proc-macro-error2` future-compatibility
warning remain. Commands, source and artifact hashes, failed runs and
diagnostics: `Code/testing/graphshell/cambium-split/live-links/RESULTS.md`.
