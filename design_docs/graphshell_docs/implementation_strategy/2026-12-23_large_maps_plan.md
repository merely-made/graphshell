# Large maps

**Status:** in progress, 2026-12-23.
**For:** Turnstone's desktop map, and any other host of `mere-cartography`'s
canvas. Turnstone's own half (Roster, address bar, toolbar, saving) is in
`turnstone/design_docs/2026-12-23_large_graphs_plan.md`.
Run evidence: [receipts](../../archive_docs/receipts/2026-12-23_large_maps_plan_receipts.md).

## Goal

A map stays usable when its graph is a linked dataset instead of one person's
tabs. Mark, 2026-12-22: "given that we might have to process linked datasets
that aren't just some guy's 1000 tabs, lets get to the big numbers with no
lag!"

No target sizes were given. This plan borrows the ones Mark ruled for tables
([table projection](2026-11-14_table_projection_plan.md), 2026-11-14): 10,000
gated, 100,000 measured.

## Done-conditions

Measured by `canvas::tests::scale::frame_cost_by_map_size` in a release build,
three links per page, 1280 by 800:

1. At 10,000 pages, resting, panning and zooming frames each take under 8 ms to
   build on both drawing paths, and selecting a page takes under 16 ms.
2. At 10,000 pages, a new title or a new page, with the frame after it, takes
   under 16 ms.
3. At 100,000 pages the same table runs to the end and its numbers are in the
   receipts.
4. An incremental result always equals a fresh one: random runs of edits leave
   the canvas with the links, looks, positions, drawing and GPU rows that a new
   canvas over the same graph would have (`canvas/tests/edits.rs`).
5. Fitting a map shows every page of it, whatever its size.

## How it works

### The graph says what changed

`kernel::graph::Graph` already had one input key per kind of edit: structure,
content, address grouping, visits. A key answers only "did anything change".
Each key now has a log beside it.

- `Graph::changes_since(held) -> Option<GraphChanges>` returns the pages and
  the page pairs that moved between a held key and now. `None` means "read
  everything again": the key belongs to another history, the log no longer
  reaches back that far (it keeps 2,048 steps), or a write did not name what it
  changed.
- `GraphChanges::touched()` is every page named, alone or in a pair.
- A fifth key, `description_input_key()`, covers media type, tags,
  classifications and properties. The RDF projection's cache key reads it.
- `install_facets` compares the stores page by page and names only the pages
  whose visits or description differ. Installing equal values moves no key, and
  the check for statement handles runs only when a page's properties differ.
- Writes that still name nothing, so their readers start over: a replay of
  captured deltas (`capture.rs`), a cross-graph copy (`cross_graph.rs`), the
  three snapshot loaders and `facets_mut`.

### The canvas keeps what it derived

Each of these holds the keys it was read from, asks `changes_since`, and
patches. Past 256 touched pages or pairs it reads everything again, because by
then a full pass costs less than the lookups.

| Holder | File | Keeps |
|---|---|---|
| `HeldLinks` | `canvas/edge_cells/held.rs` | One row per drawn link, sorted by page pair, with its marks, strength and the count of visible statements each way. Physics takes its edge topology from the same rows. |
| `LookTable` | `canvas/node_looks.rs` | One row per page: side, height, shape, corner, rung, state and site colour, plus the marks a frame sets (selected, hovered, pinned, labelled and so on). |
| `Places` | `canvas/node_places.rs` | Where each row is drawn. |
| `SiteRanks` | `canvas/site_ranks.rs` | Each page's site and the rank of that site by name, which picks its colour. Grammar fills and territories read the same ranks. |
| `WeightedEdges` | `canvas/gloss.rs` | Pair weights for the minimap's arrangement, read only when that arrangement asks. |

`Tracked<T>` (`canvas/tracked.rs`) counts writes to a plain value, so a holder
can compare a number instead of hashing a map. The counter is global, so a
value that was replaced can never repeat an older count.

`Canvas::reconcile_derived` applies structural edits. Up to 256 touched pages it
admits and retires only those pages, pushes links only if a pair moved, and
rebuilds law forces only when the inputs of the law in use moved (`LawKey`).

### A resting map reads no positions

`Canvas::step_physics` (`canvas/stepping.rs`) skips the physics step and the
copy of positions when nothing could have moved them: the physics handle, the
view and the count of wakes from the physics thread are all as they were at the
last step, and physics is either at rest or on its own thread.
`Physics::Remote` always takes the full step.

Only an edit that can move pages wakes a resting map (`Canvas::ingest_graph`):

| What changed | Steps it settles for |
|---|---|
| The structure: a page, a link, what a page shows | 360 |
| An input of the law in use, such as a page's site under a law that pulls sites together | 360 |
| Anything at all, while a field pulls on pages | 360 |
| Only the size of a page, when sizes follow links or visits | 90 |
| A title, an icon, a stored fact, a visit | none |

### Drawing

- A frame makes one pass over the rows to find the pages in view. Everything
  after that pass (captions, elements, bodies, icons) handles those pages only.
- At most `max_dom_gnodes` pages hold a real element, on both paths. Selected,
  pinned and hovered pages come first, then captioned ones, then pages that held
  an element in the last frame, then the nearest to the middle. A pan or a zoom
  restyles those elements and no others.
- On the default path every other page in view is painted as a shape straight
  into the scene (`canvas/frame/body_paint.rs`).
- On the GPU path the node tier draws every page and link in view as instances.
  It keeps its rows in buffers and rewrites only the rows whose look or marks
  changed. It draws site colours, suggestion, retained and selected marks and
  arrowheads, so both paths carry the same grammar.
- `gpu-nodes` is the drawing half of the old `gpu` feature. `gpu` still means
  drawing and physics together. A host that wants only the drawing no longer
  compiles CubeCL.
- `GpuNodeDevice::lacking` says what a graphics device is missing for the GPU
  path, or nothing. The pass places its shapes from five stored lists read in the
  vertex stage, which WebGL and older desktop drivers may not offer. A host asks
  before it hands the canvas a device, and keeps the default path when something
  is missing.

### An overview reads an outline

A small picture of the whole map needs every page's place and every linked pair,
and little else. `Canvas::outline(&mut MapOutline)` (`canvas/outline.rs`) brings a
host's copy of those up to date and says what moved: nothing, places only, or
pages and links. Links are read again only after a structural edit or a change
in what is hidden. Pages are numbered by `NodeKey::index()`, and a number with no
place is one that no page has.

`Canvas::first_selected` names the page to mark when several are selected. The
outline replaces `Canvas::minimap_geometry`, which copied an identity and a
position for every page on every call.

### A checkpoint is written in steps

A session writes a full copy of its graph once per 1,000 journal entries, so that
reopening it replays little. The commit that crossed the mark wrote it in one go.
In the browser extension, with 500 pages, that held the page for 0.18 seconds.

- `MereHost::checkpoint_ahead(rest)` writes it between commits, from half that
  distance on, and calls `rest` after every 64 KB. A host passes whatever gives
  its frame loop a turn. A commit still writes the checkpoint itself if nothing
  did so ahead of it.
- `Graph::snapshot_json_at(timestamp, rest)` writes the same bytes as encoding
  `to_snapshot_at` whole, one item at a time. A link is encoded once, for the
  sorting and the writing.

## Behaviour that changed

- Hidden links and assertions leave an overview too.
- A small edit no longer clears scene bodies and fluid until the next frame.
- A new title, icon or stored fact leaves a resting map at rest. Every such edit
  used to restart its physics, and a page load makes several.
- Faces, sizes and sprites set for a page the graph does not have are dropped on
  a full pass instead of at every edit.
- `LayoutStats::stretch` is an estimate on graphs with loops: the longest
  shortest path is taken from two sweeps of each connected part. The exact
  figure needed a search from every page.
  `layout_stats_without_stretch` leaves it out.
- Links are drawn, and handed to physics, in the order of their page pair. The
  order they were made in no longer matters.
- A caption that would be under 4 px tall on screen is not chosen.
- The zoom floor is 0.1 or the zoom at which every page fits, whichever is
  smaller. A fixed 0.1 floor cut off wide maps.
- A scope is kept sorted without repeats, so asking whether a page is in it is a
  binary search.

## Settings

| Setting | Default | Meaning |
|---|---|---|
| `set_max_dom_gnodes` | 64 | Most pages that hold a real element at once. |
| `set_min_dom_side_px` | 12 | Smallest page side, on screen, that earns an element when there are more pages in view than elements. Selected and captioned pages always earn one. |
| `set_min_face_side_px` | 8 | Smallest page side, on screen, whose icon is painted. |

## Findings

1. **2026-12-22.** Almost half of a resting frame rebuilt a style string per page
   and then found it equal. Panning restyled every page's element.
2. **2026-12-22.** Every frame read the pair weights of the whole graph, for the
   minimap's arrangement, even with no minimap open. That was 48% of the cost of
   opening a page on a 100,000 page map.
3. **2026-12-22.** `projected_neighbors` scanned every shown resource for each
   linked one. It now goes through the index from resources to pages.
4. **2026-12-22.** The far zoom limit was 0.1, which shows about 13,000 units
   across. A 100,000 page map is several times wider, so "fit" could not fit.
5. **2026-12-23.** Physics runs that differ only in link order part ways. Over
   ten starting layouts they agree to 0.0004 units after 30 steps and by up to 47
   units after 360. `a_weighted_mix_runs_as_each_pure_law_at_one_and_zero` had
   allowed half a unit after 360 steps and held for its one starting layout by
   luck: the old link order breaks that bound from two of the other nine. It now
   allows 0.01 units after 30 steps, from three layouts.
6. **2026-12-23.** Writing numbers with the standard formatter was most of the
   cost of a moving page's style (`push_decimal`, from `cd356b57`).
7. **2026-12-23.** A caption first laid out while hidden stayed invisible after
   it was shown. This was in Genet: shaped text carries a transparent colour
   while it is hidden (`brush` in `genet-livery/src/text.rs`), and the shortcut
   that keeps a layout when only visibility changed (`e5956a3ff85`) painted that
   text again. Genet `44ae171` fixed it, and
   `any_run_of_edits_draws_what_a_rebuild_draws` compares caption colours again.
8. **2026-12-23.** One physics step took 44.5 ms at 10,000 pages and 6 seconds at
   100,000. The forces with a limited reach (page spacing, hubs, Flock and Kinds)
   compared every pair of pages and then dropped those out of reach. Seiche
   `e63d3ed` sorts the pages into cells a little wider than the reach and
   compares neighbouring cells only: 6.3 ms and 0.18 seconds. Every page ends in
   exactly the same place, because each page adds up the same pushes in the same
   order. Whole table:
   [receipts](../../archive_docs/receipts/2026-12-23_large_maps_plan_receipts.md).

## Open

- **For Mark:** a site's colour is its rank by name, so opening a page from a new
  site can shift the colours of others. No ruling was found. The behaviour is
  kept.
- Changing one page's state or size still reads every look again.
- Every new page sends physics the whole page list.
- Icons on the GPU path are painted on the CPU in every frame.
- `follow_step` measures all pages in every frame while following.
- `fold_hides` walks every fold for each page.

## Progress

- 2026-12-23: all of the above landed together: the change log, the patched
  holders, the resting frame, the element limit, site colours and marks on the
  GPU path, and the `gpu-nodes` feature. Kernel 530 tests and incipit 83 pass.
  The map suite passes 788 of 788 without a GPU feature, and 788 of 789 with
  `gpu-nodes` and with `gpu`. The one failure,
  `fast_forward_on_the_canvas_stops_at_the_budget_and_reports_the_speed`, times
  single physics ticks and depends on the load of the machine: alone at a load
  of 52 it failed 1 run in 10 here and 4 in 10 on an earlier build of this
  branch. Done-conditions 2 to 5 hold. Condition 1 holds except for zooming on
  the default path with about 4,300 icons in view, which read 9.8 ms on a busy
  machine and has to be read again on a quiet one.
- 2026-12-23: the stepped checkpoint landed, over Mere `d923df0a` and Eidetic
  `3fb3f98b`. The kernel passes 503 tests and `graphshell-host` 218. The browser
  extension does not call it yet.
- 2026-12-23: the outline for overviews landed. The map suite passes 798 of 798
  with `gpu-nodes`.
- 2026-12-23: a resting map wakes only for an edit that can move its pages, and
  `minimap_geometry` is gone, since Turnstone's Overview reads the outline
  (Turnstone `a32d1124`). The map suite passes 800 of 800 with `gpu-nodes`.
- 2026-12-23: Seiche `e63d3ed` made the forces with a reach cheap (Finding 8), and
  `GpuNodeDevice::lacking` landed, for Turnstone to draw on the GPU path by
  default. The map suite passes 801 of 801 with `gpu-nodes` on that Seiche.
