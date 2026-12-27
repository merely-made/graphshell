# Virtualized line-based editor buffer (the IDE-editor ladder, rung 3)

**Date**: 2026-07-09
**Status (2026-10-06):** partially implemented. The rung-3 infrastructure is
built in Mere, not Genet: Cambium's `arrangement`, `placed` and `placed_with`
(`cambium/crates/cambium/cambium/src/arrangement.rs`) and Sprigging's `VirtualWindow`
(`cambium/crates/cambium/sprigging/src/arrange.rs:52`, formerly chisel), which left
Genet with Cambium in genet `ce79fd44a4d` (2026-09-03). Cambium's read-only
fold projection landed 2026-09-13 (`2676c5e9`), and its line layout with a
gutter cell per line on 2026-09-25 (`0d341dee`), P2's gutter without the
virtualization; Knot's folded source tile puts its fold controls there. Open:
P1's virtualized line render and the rest of P2 over it, the editable-fold
slices (the `EditableFoldProjection` coordinate map, Rootstock's projected
focused text, the folded styled textarea), then P3 and P4. Grew out of the
djot editor plan (`mere/design_docs/archive_docs/2026-08-06_completed_plans/2026-06-24_djot_editor_knot_nodes_plan.md`)
Phase 3 (folds), which is blocked on this.

## Why (what the textarea cannot do)

The knot editor today is a single `<textarea>` (`xilem_serval::styled_textarea` over a
`TextInput`), laid out by genet-layout/parley as one element. That is why it edits so
cheaply: `TextInput` + parley give **caret, anchor selection, IME, word motion, soft-wrap
vertical nav, and click-to-place for free**. But a textarea is one element the engine lays
out whole, so it cannot:

- **Fold** — hide a heading's section while keeping the buffer intact (line-hiding needs a
  display that differs from the edit buffer, with caret mapping between them);
- **Gutter** — place line numbers / fold arrows / diagnostics aligned to each line as
  sibling content;
- **Scale** — a 10k-line file lays out entirely; only visible rows should materialize.

**Corrected 2026-10-06 (S14 pass):** genet-layout and meerkat are both gone
(genet `55c05d11759`, 2026-08-21; `c5f01064`, 2026-07-18). The textarea is now
Cambium's `styled_textarea` (`cambium/crates/cambium/cambium/src/styled_field.rs:190`).

The chisel catalog's "djot-to-IDE editor ladder" names this: rung 1 highlighting (done,
genet `highlight`), **rung 2 gutter**, **rung 3 virtualized buffer**, rung 4 structure
decorations. Folds sit on rungs 2–3.

## What already exists (genet-side, built)

- `xilem_serval::arrangement(width, height, children)` — a `position: relative` container
  claiming an explicit content extent (keeps the scrollbar honest while only visible rows
  are DOM).
- `xilem_serval::placed(placement, child)` / `placed_with(..)` — a child absolutely
  positioned at a `Placement` (x/y/z); a re-placement is an attribute diff on a retained
  element, not a rebuild, so hit-test / focus / a11y ride through.
- `chisel::VirtualWindow` — fixed-height row virtualization: `range()` (the visible row
  band), `total_height()` (the honest scroll extent), from `(total_rows, row_height,
  viewport_height, scroll)`.

So the **virtualization mechanism is done**. No meerkat consumer uses it yet; the editor
would be the first.

**Corrected 2026-10-06 (S14 pass):** this infrastructure lives in Mere, not
Genet. `arrangement`, `placed` and `placed_with` are Cambium's
(`cambium/crates/cambium/cambium/src/arrangement.rs`, lines 27, 41 and 62), and
`VirtualWindow` is Sprigging's (`cambium/crates/cambium/sprigging/src/arrange.rs:52`,
formerly chisel); Cambium and Sprigging left Genet in genet `ce79fd44a4d`
(2026-09-03). Meerkat is gone, so P1's "first meerkat arrangement consumer"
and Decision 1's "genet's" read as the 2026-07 layout.

## The architecture

A line-based editor over the arrangement:

1. **Buffer stays the source of truth.** `knot_source` (a `TextInput` today; a rope at
   scale, per the djot plan's deferred Phase 6) holds the full text. Lines are derived.
2. **Visual-line model.** Split the buffer into lines; apply the fold state (collapsed
   heading sections omit their lines) to get the **visible rows**. `illume::folds(src)`
   already yields the foldable heading regions.
3. **Virtualized render.** `arrangement(width, total_height)` inside an `overflow: scroll`
   box; for each row in `VirtualWindow::range()`, a `placed(y = row * row_height, ..)` line
   element carrying the line's highlighted spans (illume, per line) plus a gutter cell
   (line number, and a fold arrow on foldable headings).
4. **Fold controls.** A fold arrow is a disclosure control in the gutter (a Unicode ▸/▾ in
   a DOM span for v1; a chisel Path-A glyph later for crisp animated vectors). Clicking it
   is a real DOM click (routable, unlike a rasterized tile), toggling the heading's fold
   state; the model re-derives visible rows and the arrangement re-places them. Line-hiding
   falls out for free: folded lines are simply not placed.

## The gating decision: the text-editing layer

Everything above is the **display**. The hard, large part is **editing over a line model**,
because the textarea's free caret/selection/IME/motion do not carry over to N separate line
elements. Three ways, in rising cost and fidelity:

- **A — Hidden-textarea input (reuse `TextInput`).** Keep a real (offscreen / overlaid,
  1-line-tall or full) textarea that owns input: keystrokes, IME, clipboard, and the caret
  byte all stay `TextInput` + parley. The arrangement is a **display layer** synced to the
  buffer; the caret is drawn over the placed lines from the buffer caret. This is how
  CodeMirror/Monaco work (a hidden input + a custom render). Reuses the editing we have;
  the sync + caret-draw + fold/caret interaction (a caret entering a folded region
  auto-unfolds) is the new work. **Lowest cost, good fidelity.** Recommended starting point.
- **B — Full custom editing over lines.** Reimplement caret positioning, cross-line
  selection, IME, and motion natively over the placed line elements. Highest fidelity and
  control; it is essentially building a code editor's editing core from scratch (the bulk
  of Monaco/CodeMirror). **Highest cost; a multi-slice project on its own.**
- **C — Read-only virtualized view first.** Ship the virtualized line render + folding +
  gutter as a **read-only source view** (a foldable, navigable rendering of the source),
  keeping the textarea as the editor for now. Delivers folding + gutter + scale on the
  *display* without touching editing; editing over the line model (A or B) comes later.
  **Lowest cost, no editing risk; the display and the editor are two surfaces until merged.**

The recommendation is **C then A**: land the virtualized display (folding, gutter, scale)
read-only first to prove the mechanism and get folding into users' hands, then adopt the
hidden-textarea input so it becomes the live editor without a from-scratch editing rewrite.
B stays the door if pixel-exact editing control is ever wanted.

## Phased plan

- **P1 — read-only virtualized line render.** `arrangement` + `VirtualWindow` over the
  source lines: highlighted lines placed at row Ys, honest scroll extent, only visible rows
  materialized. No gutter, no folding yet. Proves the mechanism as the first meerkat
  arrangement consumer. Done-when: a long source renders line-by-line through the
  arrangement, scrolls correctly, and materializes only the visible band.
- **P2 — gutter + fold controls + line-hiding.** A gutter column (line numbers + a fold
  arrow on `illume::folds` headings); clicking folds/unfolds; the visible-row model omits
  collapsed sections. Done-when: clicking a heading's arrow collapses its section in the
  render and the scroll extent shrinks.
- **P3 — hidden-textarea input (option A).** Wire the buffer's `TextInput` input +
  drawn caret over the placed lines, so the virtualized view becomes the live editor; a
  caret entering a folded region auto-unfolds. Done-when: typing / caret / IME / selection
  work on the virtualized editor with folds.
- **P4 — migrate + retire.** Make the virtualized editor the knot editor's edit surface,
  retire the plain `styled_textarea` path (or keep it as a fallback). Promote the reusable
  pieces (the line-render view, the gutter, the fold-glyph) to genet so every host — an
  IDE pane, Isometry's log/console, a Strophe list — gets a virtualized code view.
- **Deferred:** the chisel Path-A fold glyph (polish over the Unicode arrow); a rope buffer
  for very large files (djot plan Phase 6); diagnostics dots in the gutter.

## Editable-fold follow-on scope

The first slice of the live-fold track is a pure Cambium coordinate map. It can
proceed independently of P1/P2's virtualized line display and gutter, and does
not count as their receipt. An
`EditableFoldProjection` or equivalently named value borrows one source witness,
normalizes concealed UTF-8 ranges, and publishes source-to-rendered and
rendered-to-source boundary mappings. Marker interiors do not invent source
offsets: their two edges map to the concealed range's start and end with
explicit affinity, while a marker hit reports the concealed source range as an
action target. The map also projects source selections into visible spans and
reports when an edit, visual movement, pointer drag, or IME selection must
expand a fold before continuing.

The second slice extends Rootstock's focused-text slot with an optional
state-built projection. Pointer placement and drag selection convert rendered
hits back to source positions. Visual key movement, caret and selection paint,
and the IME candidate rectangle convert source positions into rendered
geometry. The ordinary unprojected path remains behaviorally identical. A
product value is rebuilt from current state for each use; Rootstock does not
retain a borrow into product state or learn Knot grammar.

The third slice adds a Cambium folded styled textarea beside
`styled_textarea`. It renders exactly the text described by the coordinate map,
including active IME preedit, while routing edits to the same authoritative
`TextInput`. Activating an inline marker prevents the normal click-to-caret
default and requests expansion. Movement, selection, composition, or a
destructive edit that would enter concealed source expands the outer fold,
rebuilds layout, and applies or retries only after the refreshed projection is
current; concealed source is never silently skipped or removed.

Only after those shared slices pass does Knot replace its alternate read-only
fold reading with the live field. Fold state remains transient per-view state;
source edits invalidate and rederive fold ranges. Native Scroll, Gemtext and
Micron formats do not borrow Djot fold ranges. Turnstone adopts the same retained
Knot component only after the standalone headed receipt passes.

The coordinate-map gate covers combining marks, ZWJ emoji, CRLF, nested and
crossing ranges, stale witnesses, marker-edge affinity, and round trips. The
Rootstock gate covers click and drag around a marker, visual arrows, selection
and caret rectangles, and IME geometry under zoom. The Knot gate covers typing
beside folds, reveal-before-destructive-edit, Japanese or Korean composition,
undo/redo, exact save/reopen bytes, marker accessibility, and a headed native
receipt. The existing marker's read-only `role="note"` is not an editable
accessibility receipt.

Stop if the design requires a mirrored editable buffer, persisted fold facts,
Knot-specific mapping inside Cambium or Rootstock, text operations that cross
hidden source without revealing it, or a Knot consumer before every Rootstock
coordinate path uses the projection.

## Decisions

1. **The infra is genet's `arrangement` + `VirtualWindow`** — built; the editor consumes
   it, does not rebuild it.
2. **Display before editing (C then A).** Land folding/gutter/scale read-only, then adopt
   hidden-textarea input; avoid a from-scratch editing rewrite (B) unless proven necessary.
3. **Fold arrow is a DOM disclosure control** (Unicode v1), so its click routes through the
   chrome hit-test (a rasterized tile's would not). Chisel Path-A glyph is deferred polish.
4. **Fold state is view state**, not buffer state — the buffer stays full and editable; the
   render omits folded lines. Undo/save never see the fold state.

## Risks

- **The editing-layer rewrite is the 90%.** Options B is a code-editor-from-scratch; even A
  (hidden textarea) is real work (input sync, caret draw, fold/caret interaction). The
  display (P1–P2) is comparatively cheap; scope expectations to that split.
- **Soft-wrap vs fixed row height.** `VirtualWindow` assumes a fixed row height; a
  soft-wrapped line occupies multiple visual rows. v1 can disable soft-wrap in the
  virtualized view (a code editor convention) or measure per-line heights (loses the simple
  fixed-height window). Decide at P1.
- **Two surfaces during C.** Until P3/P4, the virtualized view and the textarea editor
  coexist; keep them from drifting (one buffer, the view is derived).

## Cross-references

- djot editor plan (`mere/design_docs/archive_docs/2026-08-06_completed_plans/2026-06-24_djot_editor_knot_nodes_plan.md`): Phase 3 folds/gutter,
  blocked on this; the illume `folds`/`outline`/container-tree the model reads.
- genet `docs/2026-07-08_chisel_widget_catalog.md`: the editor ladder + the arrangement /
  `VirtualWindow` tier-3 mechanism this consumes.
- illume text lexer plan (`mere/design_docs/archive_docs/2026-10-28/2026-06-26_illume_text_lexer_plan.md`): the per-line highlight +
  `folds` the render uses.

## Progress

- **2026-09-13, read-only fold projection landed.** Cambium now provides
  `fold_projection`: a source-borrowing, generic read-only projection which
  validates the caller's byte-length witness and UTF-8 fold ranges, removes
  nested ranges under their outer fold, rejects crossing ranges, clips existing
  `StyleRange` highlights to visible source, and emits a semantic `fold-marker`
  span for each collapsed region. This advances the shared P1/P2 display rung;
  it does not virtualize lines, provide a gutter/control, or make folding live.
  Editable folds still require P3's coordinate map and hidden-input path.

  **Corrected 2026-10-06 (S14 pass):** the gutter half is now done; see the
  2026-09-25 entry below.
- **2026-09-25, fold rows with a gutter cell landed (recorded 2026-10-06 by
  the S14 pass).** `0d341dee` added `FoldProjection::lines()`, `rows(gutter)`
  and `FOLD_ROWS_CSS` (`cambium/crates/cambium/cambium/src/fold_projection.rs`, lines
  196, 251 and 37), described in its commit as the gutter of this plan's P2,
  without the virtualization. Knot's folded source tile puts its fold controls
  in that gutter (`knot-editor:apps/desktop/src/document_folding.rs`). Lines
  are not virtualized and folding is not live.
- **2026-07-09, design written.** Confirmed the rung-3 infra (arrangement + `VirtualWindow`
  + `placed`) is built genet-side with no meerkat consumer yet; framed the editor over it;
  surfaced the editing-layer as the gating decision (A hidden-textarea / B full custom / C
  read-only-first) and recommended C→A. No code yet — the editing-layer call gates P3+.
- **2026-10-06 (S14 pass).** Status and claims corrected against the tree at
  mere 535bca11, from the D2 record in
  support/doc-audit/d2/batch_49_s14_phase_b11.md: the infrastructure located in
  Mere (Cambium's arrangement and Sprigging's `VirtualWindow`), the gutter rows
  of `0d341dee` recorded, and the genet-layout and meerkat framing of the
  textarea and P1 marked as the 2026-07 layout.
