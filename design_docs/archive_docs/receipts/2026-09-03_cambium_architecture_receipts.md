# Cambium architecture: receipts and superseded text

Moved on 2026-12-08 from
[`2026-09-03_cambium_architecture.md`](../../cambium_docs/technical_architecture/2026-09-03_cambium_architecture.md),
unchanged apart from link targets and the headings added here. These runs were
made while Cambium lived in Mere, against a revision-pinned Genet and a tracked
lock. "Mesquite" is the crate now named `mandrake`.

## 2026-09-08 surface lifetime (superseded text)

Application leaf identity and renderer-issued fragment identity have different
lifetimes. The native host preserves the application leaf registry, retained
layout and state during suspension, but retires `leaf_fragments` at the same
point it drops the renderer. Resume registers the retained leaves with its new
renderer, even when their content epochs have not changed.

S8 source review found that the old cleanup in `sync_leaf_fragments` could not
run through a suspended redraw: `redraw` returns before that call when there
is no surface. Clearing at `suspended` repairs that missed invalidation. Two
independent source reviews verified the path and the focused patch passes
`git diff --check`. Native suspend/resume GPU execution and rendered-pixel
acceptance remain open; this is a source correction, not that receipt.

## 2026-09-13 external viewport producers: validation

Validation on 2026-09-13 used Rust 1.97.1 and wgpu 30. Rootstock's 34 CPU tests
and two GPU tests passed, including ordinary custom-leaf paint-list translation,
document raster and byte-exact readback. The native host's seven integration
suites passed 62 tests covering input, zoom, focus, accessibility and lifecycle.
The producer fixture checks that decoration changes stage nothing, while typed
material changes, replacement, resize and recreation refresh the image. Linear
encoding and duplicate DOM keys refuse stale images.

A separate 598-package manifest checked the same host source and native test
files with `cargo +1.97.1 check --all-targets --release --offline`, using only the
committed engine patch entries and no ignored sibling redirects. Its lock resolves
21 Genet packages at `101d9e9ade8671564e723443d9f0498e899a33f1` and four Netrender
packages at `3961aca919f707ab09a786379eb4ce8bb121258e`, one source identity per family.
This is focused package validation; it does not claim a regenerated full Mere
workspace lock or a full workspace test run. Native specimen-bench acceptance
remains the consumer's receipt in the wing plan named above.

## 2026-09-27 scenario clicks: regression and consumer records

The below-fold `Far` regression failed before the fix (`count` stayed `0`).
The original fix passed 13 scenario tests, including tall and unrevealable
targets and Mesquite's transformed pointer delivery. The
existing click-scroll suite passes 3 tests, scroll-request suite passes 10, and
Mesquite's unit suite passes 17.
These are headless host receipts; native Knot acceptance is recorded in its
workspace slice plan. Taproot's additive hook is Genet `34626a6c82e` (21 tests).
Knot `fb09475` consumes this change, with 426 tests passing and 3 ignored across
its workspace, standalone document and retention gates. Its native step 7c
receipt shows the below-fold Close site action closing the site and its pages.
Mere's embedded editor/document pins follow that Knot revision; the resolved
Genet source is again singular. This dependency-graph check is recorded by
`cargo tree --offline -p djinn`, separately from the host tests above.

## 2026-09-27 runner unification: validation

Validation: 15 scenario integration tests, 17 Mesquite unit tests and 16 host
unit tests pass. Headed smoke and Mere View theme runs each captured three
nonblank, distinct frames. Evidence is under
`testing/knot-editor/images/2026-09-27_7c/unification/` *(historical citation)* <!-- doc-audit: historical-path --> in the workspace.
Knot `f14f9ef` consumes Mere `8fce5365` and passes 426 tests with 3 ignored
across workspace, standalone document and retention gates. Its native site run
passes with three nonblank frames; the final image confirms the site and pages
closed. Mere's embedded Knot pins follow `f14f9ef`; `cargo tree --offline -p djinn`
checks dependency lockstep separately from runtime acceptance.
Other products' independent runners are being migrated separately.

## 2026-09-27 consumer migration receipts

Consumer receipts on Mere `8106c7c2` / Genet `34626a6c`: Woodshed migration
`0f0cdf1` passes 223 product tests and the unchanged `stage_clipping` and
`nearby_candidates` native scenarios. The former now scrolls its arrangement
controls into view at requested width 1100; broader Stage layout remains open.
Cleromancy migration `32a4b94` passes 16 focused tests, an all-target check with
`analytic-ephemeris`, and native first/reopen with matching durable IDs and card
content. Mesquite owns captures and completion while each product retains its
semantic commands and observations. Evidence is under
`Code/testing/cambium/mesquite-migration`, with captures under the corresponding
Woodshed and Cleromancy testing directories. These are native automation
receipts, not new manual screen-reader acceptance.

## 2026-09-29 DOM selector parity: gates and integration

At Mere base `a31b9a14` with Genet `19c20687`, the focused gate passed 60
tests (16 host unit, 6 accessibility, 21 scenario, 17 Mesquite unit). Replacing
only the initial click matcher with the old raw-DOM matcher failed the new
referenced-name test with count zero and a missing target. Restoring the exact
source passed all 21 scenario tests. The native smoke passed 32 frames with
AccessKit installed (15 nodes), three nonblank distinct captures and two sizes;
the resize capture was visually inspected. Human AT remains pending. These are
isolated-branch receipts; publication follows the concurrent Mere integration.
The standalone Graphshell manifest also passed `cargo check --target
wasm32-unknown-unknown` with the same Genet pin and its required `wasm_js` cfg.

After merging the sealed formatting-line repair `8eca3e4c`, branch checkpoint
`ced161f1` passed all 199 Rootstock/winit-host/Mesquite tests, repeated the native
smoke's three capture digests, and passed Wasm checking against the primary
owner's accepted standalone lock. No package/version changed in that web lock;
the only new dependency edge is Taproot to document-session-api. Publication
still waits for the primary integration of the newer Insigne changes.

Final integration merged published primary `32edc2ad`, preserving the Insigne
migration and Knot pin. All 199 affected tests and the standalone Wasm check
passed again. Root and standalone locks retain their accepted package/version
sets after substituting the Genet revision; only the Taproot-to-document-session-api
edge is added. This supersedes the earlier integration-pending status.

## 2026-09-29 generated accessible names: fixture and source gate

The focused fixture clicks a button by `[Count 0]`, verifies the native tree and
document projection both expose `[Count 1]`, then changes its `data-prefix`
attribute and verifies both expose `<Count 1]` after relayout. The source gate
uses published Genet `c5470fcbc12805f0369c70f34a18178158fbe2d5`; its raw receipts
and lock/source classification live at `Code/testing/cambium/generated-names`.
All 207 focused native consumer tests and the standalone Graphshell Wasm check
pass against that source. See the [reproduction receipt](../../cambium_docs/testing/local-genet-development.md).
