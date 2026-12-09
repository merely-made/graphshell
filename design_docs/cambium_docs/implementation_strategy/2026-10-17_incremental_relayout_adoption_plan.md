# Cambium native hosts: incremental relayout adoption plan

**Date:** 2026-10-17. **Status:** 2026-12-08: in progress. P0 and P1 landed. P2 and P3 exist as two
routes rather than the general session: a batch of text edits, and the table's scroll batch, both
at an unchanged viewport. P4 is open here. Work after 2026-11-20 is carried and recorded by the
[table projection plan](../../graphshell_docs/implementation_strategy/2026-11-14_table_projection_plan.md)
(its D59 to D85); see "State on 2026-12-08". Approved by the owner 2026-10-17 as proposed; P1 landed
be7906481.

Revised 2026-12-08 against graphshell host code: status brought up to date; the measurement tables
moved to the receipt file with one summary line left for each; `testing/graphshell/frame-cost/` is
cited as `Code/testing/graphshell/frame-cost/`, where it is; a "State on 2026-12-08" section added.

Receipts are in `archive_docs/receipts/2026-10-17_incremental_relayout_adoption_plan_receipts.md`
(DOC_POLICY section 8).

Citations are `file:line`. `mere:` paths are Rootstock's, relative to
`host/crates/cambium/cambium-rootstock/src/` (in Mere when read, in Graphshell since 2026-11-11);
line numbers are from the 2026-10-17 read and have moved since. Other Mere paths are repo-root-relative; Genet paths are relative to `components/genet-livery/src/` unless marked `genet:`.
Genet was read at `fa27ea5421c`; Mere pins `e37762d752e` (`Cargo.lock:6425`), which contains the
same retained path (`document/frame.rs` there references `layout_retained_formatting_root`).

## Verdict

1. Rootstock does a full restyle and a fresh layout for every drained mutation and never looks at
   the mutation list (`mere:frame.rs:335`, `:341`, `:359`; `mere:owned_layout.rs:156`, `:168`).
2. Genet has a complete retained pipeline, but only inside `LiveryDocument<D>`, which *owns* its
   DOM (`document.rs:185-190`). Rootstock's DOM is shared and borrowed through `WindowDom<'a>`
   (`mere:window_dom.rs:29-32`), so Rootstock cannot adopt it as is.
3. Even where the retained pipeline is admitted it is only about 2-3x faster, not the hundreds of
   times the owner wants, and it has one correctness bug and one coverage hole (measured below).
   Adoption therefore needs Genet work as well as Rootstock work.

## Answers

**1. Does any host drive retained layout? What would Rootstock call?**

- `genet-winit-host` does not. It is presentation plumbing only: surface, renderer, wheel and
  AccessKit (`genet:components/genet-winit-host/Cargo.toml:10`).
- The retained path is driven by `LiveryDocument<ScriptedDom>` in three Mere/Genet consumers:
  `genet:components/genet-documents/src/engines/livery.rs:434` and `:598`,
  `host/ports/pelt/desktop/frisket_surface.rs:741`, and
  `crates/canvas/pictograph/src/canvas.rs:407` *(historical citation)* <!-- doc-audit: historical-path -->.
- The entry points are `LiveryDocument::apply_dom_mutations(&[DomMutation])` (`document.rs:377`) or
  `mutate_dom` (`:399`), then `frame(w, h)` (`document/frame.rs:301`). `frame` tries, in order:
  repaint-only for positioned motion (`:354-360`), repaint-only for `background-color` (`:462`),
  one selected-root formatter (`:475-545`), and finally `layout_with_text_system` (`:553`).
- Rootstock cannot call `LiveryDocument` because of ownership (verdict 2). The recommended seam is
  to extract the retained state (`LayoutState`, damage, `IncrementalStyle`, identity source,
  transitions, text system; `document.rs:92-98`, `:185-221`) into a DOM-borrowing type whose
  `frame` takes `&D` per call, leaving `LiveryDocument` as a thin owner. Rootstock's
  `OwnedLayout` would hold that type and pass its `WindowDom` view (`mere:frame.rs:336-339`).

**2. Can the drained `DomMutation`s feed the damage record directly?**

Yes, with no translation. `record_dom_layout_damage` takes `&[DomMutation<NodeId>]`
(`document/frame.rs:46`), the same type Rootstock drains (`mere:frame.rs:334-335`), and maps each
mutation to its nearest formatting context via `formatting_damage_root` (`:140-165`). Caveats:

- The selected-root formatter runs only for a single damage root (`document/frame.rs:475-481`).
  Several changed rows in one frame fall back to full layout (a multi-root splice exists only as
  post-layout publication, `:566-577`).
- Multi-window: `MutationRouter` files each mutation under its window and sends unplaceable ones to
  every window (`mere:multi_host.rs:228-236`, `:326-327`). That is conservative and gives at worst
  a full-document damage.
- Interaction, stylesheet, resource and viewport events are full-document by design; their receipts
  are listed as missing in the K5h plan (`genet:docs/2026-08-11_buckram_k5h_dirty_root_execution_plan.md`,
  damage-class matrix). Rootstock's hover and focus path is one of them (`mere:owned_layout/interaction.rs:82-88`).

**3. Is style resolution incremental since the Stylo fork was deleted?**

Yes, in Livery's own `IncrementalStyle` (`invalidation.rs:65-299`). It snapshots changed
attributes, builds restyle hints, coalesces roots and re-cascades only those subtrees. It consumes
the same `DomMutation` batch (`invalidation.rs:116-124`), and it is public and DOM-borrowing, so
Rootstock could use it without the larger extraction. It falls back to full on a stylesheet or
device change (`invalidation.rs:136-153`). Differential tests exist
(`genet:components/genet-livery/tests/invalidation.rs`, 5 tests). The 2026-05-25 "fine-grained
Stylo restyle" plan (`genet:docs/2026-05-25_fine_grained_restyle_plan.md:1-8`) describes the
deleted Stylo machinery and is stale; `IncrementalStyle` is the plan of record.
Residual linear work remains (see below): `resolve_counters` over the whole plane
(`invalidation.rs:282`) and a whole-plane clone and `ch` pass in `frame` (`document/frame.rs:333-342`,
`layout.rs:1057-1059`).

## Measurements (2026-10-17, release, macOS, no fonts registered)

Keyed list, one row = row `div` (flex) + 4 cell `div`s + 3 text nodes = 8 nodes. One text node in
the middle row changes. "Rootstock-equivalent" is `resolve_styles` + `layout_with_text_system`
over the final DOM (what `OwnedLayout::rebuild` does). The retained numbers are
`LiveryDocument::frame` after `mutate_dom`. Source and raw output are in the session notes folder
(`livery_document_spike.rs.txt`, `spike_results.txt`); the probe was deleted from the repo.

Summary (table in the receipt file): a full restyle and layout, which is what `OwnedLayout::rebuild`
did, took 69 ms at 100 rows, 685 ms at 1,000 and 3,363 ms at 5,000. The retained path with flex
cells, which is admitted, took 26-28, 300-311 and 2,342-2,388 ms. With block cells it is not
admitted and costs a fresh layout. Meristem's diff took 0.15, 1.6 and 10.5 ms.

### P1 timing gate (T), 2026-10-17

One changed text node in the middle row of the keyed list, run through the real frame path
(`Harness` over `GenetAppRunner`, `Host::relayout`; release, macOS, no fonts registered). Row =
`div(span label, span count, button)` with `on_click`, so 8 nodes as above. Median of 5 frames
(3 at 5,000) after one warm-up. "Before" is the same build with `IncrementalStyle::invalidate()`
forced each frame, which is the old full `resolve_styles` path plus the plane bookkeeping; the
probe was an untracked example and is deleted. Times in ms.

Summary (table in the receipt file): at 100, 1,000 and 5,000 rows the style stage fell from 11.6,
133.3 and 678.1 ms to 0.1, 1.2 and 10.3 ms; layout stayed full at 36, about 400 and about 2,250 ms;
`layout_update` fell from 49.7, 546.6 and 2,957.3 ms to 37.2, 424.5 and 2,426.9 ms.

The style stage fell to about 1 percent of its former cost (the residual is
`resolve_counters` and plane bookkeeping); the frame fell about 22 percent, as the plan expected
from leaving layout full. Layout is now 94-95 percent of the Rootstock frame at every size, so P2/P3
carry the remaining gain. The 5,000-row text-change frame is 2.4 s against the P3 bar of 50 ms.

Findings:

- **Coverage hole.** A plain text change under a block container (the common Cambium leaf) takes
  *no* retained path: 0 selected-root relayouts, and the timing equals a fresh layout. The text's
  nearest formatting context is `Inline`; `retained_root_box` accepts only Block, Flex and Grid
  (`layout/retained.rs:287-299`), and the frame loop breaks on `Unsupported` instead of promoting
  to the parent (`document/frame.rs:545`; promotion only happens from the formatter,
  `:539-544`). Admitted: text directly in a flex cell, or directly in the flex row. Rejected: text
  in a block cell, or in a block inside a flex cell. Confirmed with a temporary in-crate test using
  `retained_root_relayout_generation`, since reverted.
- **Correctness bug.** When the selected-root formatter *is* admitted, the retained paint list
  differs from a fresh document: the changed text is painted at the local origin (`y=0`) instead of
  its row (`y=1000` for row 50 of 100), at 100 and 1,000 rows. The formatter translates fragments
  to the retained origin (`layout/retained.rs:151-158`) but the paint shows the text frame was not
  translated. The existing receipts miss it because their changed text sits at the origin. The
  K5h reconciliation says `TextFrame::translate_subtree` exists for the positioned routes
  (`genet:docs/2026-08-24_k5h_retained_text_frame_reconciliation.md:17-21`); that it is the missing
  call here is my hypothesis, not verified.
- **Remaining linear cost.** Even admitted, the frame is O(N): the style phase does about 90 us per
  row with zero restyled elements, layout rebuilds the whole box tree (`layout/retained.rs:37`) and
  clones the previous styles and fragments (`document/frame.rs:487-488`), and paint re-emits the
  whole list (`document/frame.rs:599`). Incremental layout alone will not reach the diff's cost.
  Whether Rootstock's own paint (`mere:owned_layout.rs:649`) is also linear is unmeasured.
- The spike built Genet's working tree, which had another session's uncommitted
  `genet-scripted-dom` edits; they do not touch layout or style, but the numbers are not from a
  clean checkout.

## Adoption plan

Every phase lands only if its two gates pass. **Equivalence gate (E):** after each mutation the
retained result must equal a fresh layout of the same final DOM: paint-list commands, content
extent, hit-test of every row's rect, and text-find rects. This reuses Genet's pattern
(`retained_mutation_paints_like_a_fresh_final_document`, K5h plan) and compares an
`OwnedLayout` built by `new` against one updated incrementally. Cover: text change, attribute
change, row insert, row remove, row move, and two rows changed in one frame, at 100 and 1,000 rows,
with and without a scrolled viewport. **Timing gate (T):** rerun the 100/1,000/5,000-row keyed list
(recreate the probe under the scratchpad or as an untracked example, delete it afterwards), record
`stage_timings` (`mere:owned_layout.rs:190-196`) and total, one changed text node.

- **P0 (Genet, fix first): correctness and coverage.** Translate the local text frame in the
  selected-root path; add a failing receipt with the changed row away from the origin. Make an
  `Inline`-context damage root promote to its nearest Block/Flex/Grid ancestor instead of breaking.
  Gates: E on Genet's own suite plus the new receipts (not Rootstock yet); T on the
  `LiveryDocument` probe: block-cell 1,000 rows must beat the current 668 ms by a wide margin.
- **P1 (Rootstock only): incremental style.** Replace `resolve_styles` in `rebuild`
  (`mere:owned_layout.rs:156`) with `IncrementalStyle::update`, feeding the drained mutations
  through `relayout` instead of discarding them (`mere:frame.rs:335`). Full on stylesheet change,
  including the titlebar sheet (`mere:frame.rs:328-332`, `:340`). Gates: E on resolved styles
  (style plane equals `resolve_styles`) plus layout equality; T expects the style stage to fall
  from 164 ms to near the residual at 1,000 rows. Honest expectation: about 25 percent of the
  frame, because layout stays full.
- **P2 (Genet): borrowed-DOM retained session.** Extract the retained state machine from
  `LiveryDocument` so `frame` takes `&D`; `LiveryDocument` keeps its API. Moves with it: fonts and
  images (`document/resources.rs:22-76` versus `mere:owned_layout.rs:104-120` font registration),
  element and viewport scroll (`nested_scroll`, `scroll`, versus `mere:owned_layout.rs:240-262`),
  interaction states, and `caret_into_view`. Gate: zero behavior change in Genet's suite, Pelt,
  and Pictograph.
- **P3 (Rootstock): switch `OwnedLayout` to the P2 session.** Route `rebuild` through
  `apply_dom_mutations` and `frame`; keep `new` for size, sheet or font-ledger change. Gates: E
  as above across all of Rootstock's layout tests (`mere:owned_layout/tests.rs`,
  `hidden_panel_tests.rs`, `text_paint_tests.rs`); T must show the 1,000- and 5,000-row single-text
  case below the proposed bar. Proposed bar for the owner to set: 5,000 rows under 50 ms, and
  5,000-row time under 2x the 1,000-row time (sublinear).
- **P4 (Genet): remove residual O(N).** In priority order by measured share: whole-plane style
  passes in `frame` (450 ms at 5,000), box-tree regeneration and clones in the local formatter,
  and paint-list reuse for unchanged regions. A multi-root local formatter is needed for Meristem
  batches that change several rows. Hover/focus: map `set_interaction` to the existing
  `background-color`-only path (`document/frame.rs:462`) rather than `layout_resolved`
  (`mere:owned_layout/interaction.rs:82-88`); needs its own E receipt since K5h marks interaction
  events unproven.

## Measurements (2026-11-19, release, Windows laptop, a 10,000-row table)

Taken on the table view of the table projection plan (its D21, D22, D33, D34), whose gate is a
16.7 ms scroll frame at the 95th percentile and a sort shown within 100 ms. Medians; other
builds were running, so the 95th percentiles are not quoted. Raw runs, scripts and both positive
controls: `Code/testing/graphshell/frame-cost/`.

Summary (table in the receipt file): a changed scroll frame cost 75.9 to 111.4 ms of UI time, of
which style 20.0 to 30.1, layout and text 24.3 to 32.0, the accessibility publish 14.3 to 20.9 and
the paint list 5.6 to 6.8. An unchanged frame cost 21.1 ms, 15.3 of it the accessibility publish.
A sort cost 73.1 ms. The render worker took about 40 ms a changed frame, off the UI thread.

- **Style.** A scroll writes `top` on the strip's `style` attribute. `IncrementalStyle::update`
  makes that element a hint root and `resolve_subtree` re-cascades its whole subtree: 529 of 543
  elements, about 37 us each. Nothing checks whether inherited values changed.
- **Sort hints.** `form_validity_tree_root` walks the document once per inserted or removed
  node; a sort makes about 190 of them (5.3 of the 7.4 ms).
- **Layout.** `OwnedLayout::layout_resolved` always calls the full `layout_with_text_system`.
  K5h's positioned-inset translation route, which is exactly the strip move, lives only inside
  `LiveryDocument::frame` and cannot be reached from the host. Inside the pass: inline groups
  18.6 ms, container-relative styles 4.5 ms (whole plane), box tree 1.9 ms.
- **Accessibility.** `sync_a11y_tree` re-projects the whole document and submits the full tree
  every presented frame, changed or not (about 21 us a node).
- **Host view.** `data_grid_with` built rows positionally, so a one-row window shift rewrote
  about 155 nodes instead of about 14.

Order, with the expected effect of each (estimates until measured):

1. Host, in Graphshell (table plan D33, in hand): no accessibility republish on an unchanged
   frame (21 to about 6 ms); keyed grid rows.
2. Genet: the form-tree check once per batch, not per mutation (sort style 7.4 to about 2 ms).
3. Genet: descend in restyle only when the element's inherited or custom values changed
   (strip-move style 20 to about 0.5 ms). Descend as before when any of
   the element's own children explicitly inherits a non-inherited property (table plan D50).
4. P2 and P3 here, carrying the positioned-inset route, with P4's whole-plane passes
   (strip-move layout 24 to about 1 to 2 ms).
5. Genet: a retained route for inserting or removing an absolutely positioned row in a
   positioned containing block, two roots a frame (window-shift layout 32 to about 2 to 3 ms).
6. Incremental accessibility updates (needs a changed-node set from Genet's layout) and
   paint-list reuse. Without these a scroll frame stays near 30 ms; with them about 12 to 17.

Not diagnosed: the render worker's 40 ms a changed frame, in presentation and netrender; it
counts toward a sort being shown.

### State on 2026-11-20

The uncommitted work in Genet's and Graphshell's main checkouts was taken over and landed
(table plan D43, D44).

- **Genet (6225f4690b5).** P0 was already on main (9a0e91074cd). `relayout_borrowed_dom`
  in `layout/retained_session.rs` is P2 for one case: a batch of text mutations at an
  unchanged viewport, refused under container queries. The positioned-inset route is not
  carried yet.
- **P3, text only.** `OwnedLayout::rebuild` takes `retain` and calls
  `relayout_borrowed_dom` when a batch is text edits at an unchanged viewport; a refusal
  falls back to the full layout. Receipt:
  `cards_title_edits_use_retained_layout_and_match_fresh_paint`. The T gate is not run, and
  a table scroll is not a text edit, so the table's numbers above do not move.
- **Label-only accessibility updates** (a first part of step 6). A producer reports a
  semantic revision and the label changes since an earlier one; the browser mirror patches
  list-item text in place, or moves the items together on a camera change, instead of
  rebuilding. The client derives the update when a diff only replaces offer labels. The
  mirror's path has no test; wasm check and clippy only.
- **Board culling.** Cartography's board emits no fill, card or title outside the viewport
  plus one pixel.
- **Portable scene reuse.** A producer may tell presentation to keep the last admitted
  portable scene when source identity, revision and size are unchanged; export always asks
  for a full scene.

Steps 2 and 3 are on Genet's main. Step 2 (48e5524aa07): a batch walks each DOM tree for
form dependencies once. Step 3 (06c3630b189, table plan D50): a change to an element's own
`style` attribute cascades that element alone when its inherited and custom values are
unchanged and none of its own children explicitly inherits a non-inherited property; restyle
roots below it are restyled on their own. Steps 4 and 5 are open and belong to the table
plan's session.

Measured after both, 2026-11-20, same table, release, one run with the machine otherwise
quiet (`Code/testing/graphshell/frame-cost/after-genet-step3/`):

Summary (table in the receipt file): the scroll frame's 95th percentile fell from 51 to 67 ms to
33.1 ms; in a frame where a row arrives, style fell from 20 to 30 ms to 1.2 ms, layout and text
from 24 to 32 ms to 11.6 ms and the accessibility publish from 14 to 21 ms to 6.6 ms; an unchanged
frame's 95th percentile fell from 21 ms to 5.3 ms; sort to shown went from a 73 ms median to 84 to
102 ms over ten sorts.

The body now scrolls by whole rows (table plan D46), so every changed frame is a window
shift of one row (83 mutations). The breakdown is one sampled frame, not a distribution.
The scroll gate (16.7 ms) is not met: layout and the accessibility publish are what is
left, which is steps 4 to 6. Sort to shown did not improve and sits at the 100 ms gate;
its style share was not sampled in this run.

Steps 4 and 5 are one step (table plan D51). Because a changed scroll frame always carries
the strip's inset, rows built and rows removed together, an inset-only route never applies.
The merged route in `relayout_borrowed_dom` admits a batch that is one absolute element's
inset change plus inserted and removed absolutely positioned subtrees under one positioned
containing block, and refuses anything else. It needs a local formatter that takes an
absolute root with absolute children (today `supports_retained_root_formatting` refuses any
positioned box), and insert and remove, not only replace, for fragments, boxes and the text
frame. Expected, until measured: layout 11.6 ms to about 1 to 3 ms, which leaves the frame
near 20 ms until step 6's accessibility publish.

Landed 2026-11-20 (table plan D51, D53 to D58). Buckram's `FragmentTree` gained
`insert_subtree` and `remove_subtree`; the style session reports the nodes it re-cascaded
and the route resolves and compares only those, patching the caller's plane in place; every
refusing check runs before the first change; the text frame is spliced in place. Measured
on the table, release, a busy machine, the mean of the 142 changed scroll frames of one
run each (`Code/testing/graphshell/frame-cost/scroll-batch-baseline/`, `scroll-batch-2/`):

Summary (table in the receipt file): with the route, layout and text fell from 19.0 to 3.3 ms, the
whole UI frame from 46.9 to 31.1 ms and the scroll frame's 95th percentile from 58.7 to 36.5 ms;
the accessibility publish (11.1, 11.4), paint list (4.8, 4.9) and style (1.8, 1.9) did not move.

The route was taken on all 142 frames. These runs are slower throughout than the quiet
run above (layout 11.6 ms, scroll 33.1 ms on Genet main), so compare the columns, not the
tables. Left in the route, by Genet's own release breakdown on a 546-element fixture
(5.3 ms a frame against 39.6 ms for a full layout): rebuilding and reconciling the box
tree 2.3 ms (table plan D56, undecided), patching restyled styles 1.1 ms, formatting the
entering row 0.6 ms. The scroll gate now turns on step 6: the accessibility publish is
the largest cost in the frame.

### State on 2026-12-08

Read from source and from the table projection plan; nothing was built or run.

- **Rootstock.** `OwnedLayout::rebuild` is in `owned_layout/construction.rs`. It takes `retain` and,
  at an unchanged viewport, calls Genet's `relayout_borrowed_dom_profiled_with_delta`; a refusal
  falls back to the full layout. The style session is `IncrementalStyle` (P1). Receipts in
  `owned_layout/incremental_tests.rs`: `cards_title_edits_use_retained_layout_and_match_fresh_paint`,
  `incremental_style_equals_a_fresh_session_at_100_rows` and `..._at_1000_rows`.
- **Carried by the table plan since 2026-11-20:** the partial accessibility publish (its D59 to
  D78, step 6 here), the box tree (D56, D60, settled by D82's splice for entering rows), and the
  per-frame whole-document work its profile named (D82). Its Progress records Windows runs passing
  the 16.7 ms scroll gate and the 100 ms sort gate, and a Linux host missing both. Those results
  are that plan's and were not re-read against receipts here.
- **Open here:** P2 as written (the retained state machine extracted so `frame` takes `&D`) and
  P3 over all of Rootstock's layout tests; the two routes above are narrower. P3's T gate (5,000
  rows under 50 ms, sublinear) has no recorded run. P4's multi-root local formatter, the
  hover and focus route and paint-list reuse were not checked against Genet (unverified
  2026-12-08). The render worker's 40 ms a changed frame is not diagnosed in this plan.

## Decisions for the owner

1. Approve the Genet extraction (P2) as the route, versus owning a Rootstock-side copy of the
   retained logic. A copy would diverge from Pelt and Pictograph.
2. Set the T bar for P3 (my proposal above is a placeholder).
3. Order: P0 is independent and fixes a real divergence; P1 is the only phase that is Rootstock-only
   and can land now for a modest gain.
