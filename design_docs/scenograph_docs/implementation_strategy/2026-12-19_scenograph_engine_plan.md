# Scenograph as a layout and presentation engine

**Status: plan, 2026-12-21.** D1 to D4 settle what the engine does and D5 to D7 how the crates move. The
repository split and the shared view runtime are proposed, not landed.
This is the cross-repository record until Scenograph has its own home.

Give a host a placed scene and it should be able to display it, move through
it and pick what is under the pointer without constructing a graph. Give it
a document instead and Genet should be able to do the same without knowing
about scene layout. A host can put either one inside the other.

## Decisions

- **D1. Layout and presentation (Mark, 2026-12-19).** Refines the repository
  split. “Okay, let's go with the second. Let's see what that looks like.”
  The second option gives Scenograph its own repository as a peer of Genet,
  the six crates below, and the general canvas: camera, interaction and
  conversion to paint. Cartography becomes the graph adapter. The first
  option would have left presentation in each host. Curation stays a small
  contract with its existing imports and wire format; its home changes.
  Asked on 2026-12-21 whether curation moves with the family, given
  cambium-split D2: “yes.”

  Links: area The stack · amends cambium-split D2, cambium-split D3 · summary Scenograph owns scene layout and presentation independently of Graphshell and Cambium

- **D2. Content (Mark, 2026-12-19).** New.
  “Host-supplied content (Recommended). Scenograph paints standard marks and places content slots. A host supplies Genet for document-backed content.”

  Links: area The stack · draws on scenograph-engine D1, primitive-representations D19, hosting-relay D1 · summary Hosts fill scene slots and supply Genet for document content

- **D3. Motion (Mark, 2026-12-19).** New.
  “Optional Scenograph adapter (Recommended). Bind instances, holds and motion to Seiche once; Graphshell supplies graph-specific inputs.”

  Links: area The stack · draws on scenograph-engine D1 · summary One optional Scenograph adapter binds scene instances to Seiche

- **D4. Names (Mark, 2026-12-21).** New. “sceneshifter and scenery”.
  `scenery` is the shared view: camera, fitting, culling, representation
  choice, labels, picking and mark paint. `sceneshifter` is the optional
  adapter that binds instances to Seiche. The repository and the
  authored-projection crate both keep the name `scenograph`.

  Links: area The stack · draws on scenograph-engine D1, scenograph-engine D3 · summary The shared view is scenery and the Seiche adapter is sceneshifter

- **D5. History (Mark, 2026-12-21).** New.
  “Filtered from both (Recommended)”. Filter Graphshell and Cambium for the
  crates' current and former paths and join the two histories in the new
  repository. History before 2026-11-11 stays in Mere and is cited by path.

  Links: area The stack · draws on scenograph-engine D1 · summary scenograph.git carries filtered history from Graphshell and Cambium, not Mere

- **D6. Cambium edge at the move (Mark, 2026-12-21).** New.
  “Move as is, cut after (Recommended)”. The `authoring` and `editor`
  features take `backstep` and `workbench` from Cambium by Git. The two
  repositories name each other until the reducer split lands as its own
  change.

  Links: area The stack · draws on scenograph-engine D1 · summary The crates move with their Cambium feature edges and the reducer split follows

- **D7. Membership (Mark, 2026-12-21).** New. “All eight (Recommended)”.
  The six crates plus `scenery` and `sceneshifter` move together.

  Links: area The stack · draws on scenograph-engine D1, scenograph-engine D4 · summary Eight crates move to scenograph.git in the first cut

Pin scope and precedence, first recorded here as D4 and D5 on 2026-12-19,
moved to the [occurrence pins plan](2026-12-21_occurrence_pins_plan.md) on
2026-12-21 as its D1 and D2.

## Who owns what

The arrows here describe a frame, not Cargo dependencies. An application
can call either engine directly. Even a Graphshell relay can use the scene
contract without taking the renderer.

```text
local recipe + occurrences → compile → score → solve ─┐
remote snapshot + accepted diffs ─────────────────────┤
                                                      ▼
         Seiche ⇄ optional motion adapter ⇄ Scenograph view
                                                │     ⇅ slots and input
                                    marks, clips│    host ⇄ Genet
                                                ▼     │     or another view
                                     ordered paint + child surfaces
                                                ▼
                                    Netrender on the host's device
```

| Target home | What belongs there |
| --- | --- |
| Scenograph, from Graphshell `crates/` | `sceno`: spaces, footprints, scores and scenes. `scenotime`: epochs, diffs, picking, transitions and traces. `sceno-backdrops`: disclosed geometry. `curation`: subgraph specifications and fold records, not query execution. |
| Scenograph, from `cambium/crates/cambium/scenes/` | `scenograph`: definitions, readings, classes, marks, rule resolution and draft transformations. `scenomise`: validation, compilation, solver registry, arrangements, relation routing, facets and refresh. |
| Scenograph, shared view (`scenery`, with `sceneshifter` for motion) | Camera math, fitting, culling, representation choice, label placement, relation attachments, standard mark paint, spatial navigation, selection and drag geometry. Optional Seiche binding. The engine owns the visible result of these choices for a frame. |
| Graphshell | Incipit graph identity and workbench arrangements; Cartography's graph walks, signals, graph-specific styling and mappings; Mere-view, other application views and the planned [pane workspace](../../graphshell_docs/implementation_strategy/2026-12-19_pane_workspace_plan.md) that binds sources, recipes and tools. Chirograph offers and intents, client, endpoint, carrier, session, grants and resource resolution. |
| Cambium | Swatch, table and editor controls, focus traversal, accessibility publication, clipboard, history, panels, Rootstock producers, platform event delivery and surface lifetime. A table's reading and row placement are scene work; its sortable header is a control. |
| Turnstone | Which graph, recipe and panes to show, browser commands, link navigation, which selection links to enable, saved view choices and browser session restoration. Graphshell supplies the reusable coordination and rebinding machinery. |
| Genet and Netrender | Genet computes CSS boxes, line breaks and fragments within its allocation. Netrender draws and composites. The embedding host supplies the device, queue, surfaces, clocks and redraw scheduling. |

### The actual cuts

Keep the six packages independently usable. The projection wire requires
`sceno` and `scenotime`, not a dependency on the view, an editor, a GPU or
physics. Keep `incipit::curation` as a re-export of the same types. Preserve
fold migration and version refusal, `Score::received`, saved recipe and
arrangement IDs, snapshots and typed WIT conversions. Change the source of
each package once per consumer graph. Two copies with equal names and
versions still produce different Rust types.

Split [Cartography](../../../host/crates/canvas/cartography/src/canvas.rs)
by inputs, not by file name:

| Existing code | Move to the engine | Keep with the caller |
| --- | --- | --- |
| `adapters/score.rs`, `canvas/strategy.rs`, `canvas/projection_marks.rs` | Per-occurrence measurement and binding of the compiled result | `NodeKey` lookup, graph channels, source disclosure and persistence |
| `canvas/scene_paint.rs`, `board_camera.rs`, `board_scene.rs`, `node_billboard.rs` | View transforms and inverses, fixed-size versus world-size items, clipping, occlusion, attachments and paint order | Which graph channel supplies lift, which face or resource to show, browser overlays |
| `canvas/frame/render_loop.rs` and `frame/gnode.rs` | Visible instances, standard shapes, lines, regions, labels and ordered content slots | Retained Genet document, image lookup, product-specific faces and host texture registration |
| `canvas/physics_board.rs`, `roles`, `seiche_bridge.rs` | Item-to-body mapping, holds, anchored return, sampling and cancellation | Graph-derived forces' inputs, action permissions, transport and device provision |
| Mere-view `layout.rs`, Cambium `graph_canvas/label_layout.rs` | Separation and label clearance over measured instances | Widget bounds, label content, control events and accessible names |

In Cambium, split the optional `scenomise::authoring` reducer from its
`Workbench` and `backstep::History`. Keep rule drafts and validation in
Scenograph; let Cambium wrap them with the undo and save workflow now in
`scenograph::presentation::editor`. The [editor plan](../../graphshell_docs/implementation_strategy/2026-10-28_scenograph_editor_plan.md)
still governs editing. An editor gesture must remain one undoable edit.
The optional `script-engine-api` interface is a value evaluator, distinct
from embedding Genet documents. Check the `script-didge` test edge too;
a concrete backend test that would import a consumer belongs with that
integration. Check optional, development, build and target-specific edges.

## A frame in the proposed engine

The API names below are illustrative, not compile-ready. Reuse
`CompiledProjection`, `SceneSnapshot`, `SceneDiff` and `SceneEpoch`. A
host can bind a compiled local projection, or present an accepted remote
snapshot directly. A remote viewer must not need the producer's dataset
or run a second layout to recover its positions.

Keep the [client's existing transaction](../../../crates/graphshell-client/src/lib.rs):
`ClientState::apply_snapshot` and `apply_diff` admit the scene, its
presentation and resource changes together. The view sees the committed
result. It must not apply the raw scene half ahead of the session.

```rust
struct ItemRef { view: ViewId, epoch: SceneEpoch, instance: InstanceId }
struct FrameStamp { view: ViewId, epoch: SceneEpoch, revision: Revision, frame: FrameId }
struct Slot {
    item: ItemRef, content: ContentKey, allocation: Rect,
    local_to_view: Transform, clip: ClipId, generation: BindingGeneration,
}
enum Layer { Marks(Vec<PaintCmd>), Content(Slot) }
struct PresentedFrame {
    stamp: FrameStamp, layers: Vec<Layer>, hits: HitIndex,
    semantics: Vec<SemanticItem>, next_wake: Option<Wake>,
}
```

**Identity.** A source can occur twice. Carry the dataset's
`occurrence_id` through the compiler's existing maps in both directions.
An instance is a slot in an epoch, not a durable graph ID. A view is one
mount lifetime, not the source it displays. A camera move or sampled motion
can change the frame without changing the scene revision. Keep a separate
generation for replacing content in a still-live slot. Rebind across a
recompile by qualified occurrence identity where it survives; retire an
unmatched instance instead of assigning it to another occurrence of the
same source.

**Size.** Resolve the mark before asking for measurements. Use the existing
extent contract per arrangement and mark. The host reports dimensions in
the requested local space, not device pixels after camera zoom.

| Extent | Exchange | When text, an image or a font changes |
| --- | --- | --- |
| Measured | Ask for the representation's size under explicit width/height constraints. Write its footprint on the score item. | Measure that occurrence again. Re-solve the affected arrangement if its footprint changed. |
| Assigned | The arrangement supplies the rectangle. Lay the child out inside it. | Reflow and repaint the child. Its preferred size cannot grow the assigned cell. |
| Encoded | Respect the data-controlled dimension; constrain measurement on the other axis. | Preserve the encoded axis. Only an actual change of a solver input invalidates placement. |

An assigned width can determine a measured height. Break a cyclic size
request at the enclosing constraints and report the unresolved axis; never
oscillate between two layouts on redraw. An endpoint's published geometry
is authoritative for that scene. A viewer with different fonts fits the
content inside the offered footprint. It cannot silently repack the source.

**Motion.** The solved position is the arrangement's target. The optional
adapter maps each live instance to a Seiche body, with separate targets,
roles, holds, encoded axes and disclosed links. Keep pinning, seeding and
anchored return distinct. Reject a late worker sample after rebind or
removal. Ship neither simulation handles nor per-tick positions as authored
data. When disabled, the same view uses solved positions and Scenotime
transitions. A user committing a move is a separate, authorized operation.

**Projection and paint.** Sample once on the host clock. Compose space,
motion, camera and slot transforms. Derive visible geometry, relation
endpoints, label boxes, hit shapes and semantic bounds from that sample.
Preserve the distinction between a footprint, an explicit hit shape, a
collider and a face. Keep screen-sized labels and upright cards in their
declared space. Use the existing Netrender paint vocabulary for marks.
Interleave host content at its actual layer with its clip; putting every
child texture on top would break occlusion. Publish paint, picking and
semantics together, and route input against the frame actually displayed.

Concretely, the host can fill a content layer with commands or stage a
same-device texture and emit `PaintCmd::DrawExternalTexture` at the slot.
Use `paint_list_api::PaintList` for the resulting stream, not a parallel
renderer protocol. A changed child advances the staged texture generation
even when the parent geometry stays fixed. See
`netrender/paint_list_api/src/lib.rs` and
`cambium/crates/cambium/cambium-rootstock/src/producer.rs`.

**The return path.** A pick identifies a view, instance and local point.
Use Scenotime's order and fold rules; account for projected or occluded
geometry before accepting a hit. A child gets coordinates through the same
inverse transform used for its placement. The host owns focus and capture;
cancel capture on removal, lapse or replacement. Revalidate the binding,
revision and offered action before dispatch. A stale pick cannot open a
different occurrence. Spatial traversal and a keyboard-accessible ordered
reading must agree on targets even when the picture is unavailable.

### Documents and scenes inside one another

In a document, Genet allocates the embedded region. The host gives
Scenograph a viewport for that region. In a scene, Scenograph allocates a
slot and the host gives Genet its local constraints. Both routes return a
surface or paint, semantic children and invalidation, on the same device.
Scene `Frame::Flow` constrains arrangement width; it does not make a line
breaker. Narrative authoring remains Knot's under
[primitive representations D19](../../graphshell_docs/implementation_strategy/2026-11-14_primitive_representations_plan.md).

For a remote mount, follow the [hosting contract](../../graphshell_docs/technical_architecture/2026-12-06_hosting_contract.md)
and [relay plan](../../graphshell_docs/implementation_strategy/2026-12-06_hosting_relay_plan.md).
An instance selects a presentation binding. The host resolves the source's
live reference in the admitted session. A slot carries local geometry and
an opaque content key, never a route grant. Losing access retires that
binding and its input, preserving only still-permitted presentation.
The host enforces recursion rules. The engine does not open sessions.

## Feature targets and done-conditions

These describe the completed boundary, not a build order.

| Target | Done when |
| --- | --- |
| Independent packages | Contract-only, headless layout and interactive view builds work independently. A host without a graph or document engine draws and picks a disclosed scene. Contract consumers resolve one identity per moved crate and pull in neither host. Native and wasm consumers read old fixtures and reject incompatible versions. |
| One presentation path | Turnstone Map, remote boards, Mere-view and Cambium swatches use the same view geometry. Two occurrences of one source can have different marks, non-square sizes, focus, holds and hit targets. Reordering them, deleting one, then receiving its old click or measurement never targets the survivor. |
| Nested content | Both embedding directions work, including a scene inside a document slot on another scene. Check assigned versus measured reflow, pan versus page zoom, clipping, capture loss, keyboard traversal, stale callbacks and denied mounts. A denied child cannot draw stale pixels or receive input. |
| Motion and depth | Seiche on and off preserve identity, saved targets and authored coordinates. Check pin, release, pause, restore and stale samples. The [depth plan](../../graphshell_docs/implementation_strategy/2026-12-16_scene_depth_plan.md) keeps view lift separate from elevation. Flat and spatial picks agree with visible geometry, including tilted billboards and terrain occlusion. |
| Host parity | The portable application and its native and web hosts retain saved views, edits, projection offers and input behavior. Compare actual painted bounds, picks and accessibility bounds at multiple scales. A deliberately stale or shifted target must fail the check. |

## Consumer inventory

Read on 2026-12-21 from parsed manifests across `repos/` and `crates/`.
It lists every manifest that names `sceno`, `scenotime`, `sceno-backdrops`,
`curation`, `scenograph` or `scenomise`. Unless a row says otherwise, a
member inherits the dependency with `workspace = true`, the edge is a normal
dependency, and every Git source is `merely-made/graphshell.git` or
`merely-made/cambium.git` on branch `main`. There is no `[replace]` entry
anywhere. Feature activation on transitive paths was not resolved and no
lock was read.

The six depend on one another as follows. `scenotime` and `sceno-backdrops`
take `sceno`; `sceno-backdrops` also takes `scenotime` for tests.
`scenograph` takes `sceno` and `curation`, with optional `backstep`
(feature `editor`) and `script-engine-api` (feature `scripts`), and
`script-didge` and `libm` for tests. `scenomise` takes `sceno`,
`sceno-backdrops` and `scenograph` by path, `scenotime` for tests, and
optional `backstep` and `workbench` by path (feature `authoring`). `sceno`
and `curation` take none of the others.

### graphshell

| Root | Declares | Source |
| --- | --- | --- |
| `Cargo.toml` | sceno, sceno-backdrops, scenotime | path `crates/<name>`, `>=0.1.0`. `curation` is a member with no workspace dependency entry. |
| `host/Cargo.toml` | sceno, sceno-backdrops, scenotime, curation | path `../crates/<name>`, `>=0.1.0` |
| `host/Cargo.toml` | scenograph, scenomise | Git cambium, `>=0.1.0` |
| `host/crates/script/block-host/guest/Cargo.toml` | sceno, declared directly | Git graphshell, no version |
| `host/crates/script/mod-host/guest-viewer/Cargo.toml` | sceno, declared directly | Git graphshell, no version |

Patch entries, all in `host/Cargo.toml`:

| Section | Crates | Target |
| --- | --- | --- |
| `[patch."https://github.com/merely-made/graphshell.git"]` | curation, sceno, sceno-backdrops, scenotime | path `../crates/<name>` |
| `[patch.crates-io]` | sceno, scenotime | path `../crates/<name>` |
| `[patch.crates-io]` | scenograph, scenomise | Git cambium |

| Member manifest | Crates and edge |
| --- | --- |
| `crates/chirograph` | sceno, scenotime |
| `crates/graphshell-client` | sceno, scenotime |
| `crates/graphshell-endpoint` | sceno optional (feature `values`) and dev; scenotime dev |
| `crates/sceno-backdrops` | sceno; scenotime dev |
| `crates/scenotime` | sceno |
| `host/crates/canvas/cartography` | sceno, scenomise, scenograph; sceno-backdrops and scenotime optional (feature `canvas`) |
| `host/crates/graphshell/graphshell-client-tests` | sceno, scenograph, scenomise, scenotime, all dev |
| `host/crates/graphshell/graphshell-door` | sceno optional (feature `blob-door`) and dev |
| `host/crates/graphshell/graphshell-host` | sceno, scenotime; scenograph optional (features `link-inspection`, `mere-host`) |
| `host/crates/incipit` | curation; sceno optional (feature `view`) |
| `host/crates/script/app-host` | sceno dev |
| `host/crates/script/block-adapter` | sceno |
| `host/crates/script/mod-host` | sceno |
| `host/crates/views/dramatis-pane` | sceno |
| `host/crates/views/mere-overmap` | scenotime; sceno optional (feature `view`) |
| `host/crates/views/mere-view` | scenograph dev, features `["editor"]` |
| `host/ports/mere-resident` | sceno, scenograph, scenotime; scenotime dev |

Reached only through `graphshell-endpoint`: `host/testing/guest-runtime-p1/{tool,web-host}`
and `guest-runtime-p7/{tool,wasm-host}` by path, and `app-host/guest-projection`
and `app-host/guest-relay` by Git. `incipit::curation` appears in 12 Rust
files. No script, hook, line-ceiling entry or WIT file names a path into
the moving crates, and their fixtures stay inside their own directories.

### cambium

One root, `Cargo.toml`. It declares sceno, sceno-backdrops, scenotime and
curation from Git graphshell at `>=0.1.0`, and scenograph and scenomise by
path under `crates/cambium/scenes/` at `>=0.1.0`. Its `[patch.crates-io]`
sends sceno and scenotime to Git graphshell and scenograph and scenomise to
their paths. `sceno-backdrops` and `curation` are not patched.

| Member manifest | Crates and edge |
| --- | --- |
| `crates/cambium/cambium` | sceno, sceno-backdrops, scenograph; scenomise with features `["authoring"]` |
| `crates/cambium/cambium-rootstock` | sceno |
| `crates/cambium/backstep` | sceno, scenotime, both dev |
| `crates/cambium/cambium-genet-winit-host` (`cambium-desktop`) | sceno, scenograph, scenomise, all dev |
| `crates/cambium/cambium-genet-web-host` (`cambium-web`) | sceno, scenograph, scenomise, all dev under `cfg(target_arch = "wasm32")` |
| `crates/cambium/scenes/scenograph` | curation, sceno |
| `crates/cambium/scenes/scenomise` | sceno, sceno-backdrops; scenograph by direct path; scenotime dev |

`scripts/test_check_port_boundaries.py` names `crates/curation` as a
fixture path. Both scene crates set `readme = "../README.md"`, a file
outside their own directories.

### cleromancy

Two standalone packages, neither a workspace.

| Root | Crates and source |
| --- | --- |
| `Cargo.toml` | sceno, scenotime from Git graphshell, no version; scenograph `>=0.0.7` and scenomise `>=0.0.8` from Git cambium |
| `core/Cargo.toml` | sceno, scenotime from Git graphshell; scenograph from Git cambium; no versions |

`[patch.crates-io]` in the root sends sceno and scenotime to Git graphshell
and scenograph and scenomise to Git cambium. `core` has none.
`authority-guest/Cargo.toml` is its own root and reaches the crates only
through `graphshell-endpoint` and `incipit-graph`.

### distillery

| Root | Crates and source |
| --- | --- |
| `Cargo.toml` | workspace dependencies: sceno, scenotime from Git graphshell; scenograph, scenomise from Git cambium; no versions |
| `crates/athanor/Cargo.toml` | workspace dependency: sceno from Git graphshell, `>=0.1.0` |

`[patch.crates-io]` in the root sends sceno and scenotime to Git graphshell
and scenograph and scenomise to Git cambium. Athanor has none.

| Member manifest | Crates and edge |
| --- | --- |
| `crates/distillery` | sceno, scenograph, scenomise, scenotime |
| `crates/athanor` (`mere-athanor`) | sceno optional (feature `route`) |

### dramatis

One root. It declares sceno `>=0.0.7` and scenotime `>=0.0.5` from Git
graphshell and has no patch entries. `crates/dramatis-surface` takes both.

### isocosm

| Root | Crates and source |
| --- | --- |
| `Cargo.toml` | workspace dependencies: sceno, scenotime from Git graphshell; scenomise from Git cambium; no versions |
| `cosmograph-host/Cargo.toml` | direct: sceno from Git graphshell and scenomise from Git cambium, both optional (feature `endpoint`) |
| `mesocosm/Cargo.toml` | workspace dependencies: sceno from Git graphshell; scenomise from Git cambium |
| `shared/wing-integration/Cargo.toml` | direct: sceno from Git graphshell |

No patch entries.

| Member manifest | Crates and edge |
| --- | --- |
| `crates/isocosm-genet` | sceno |
| `crates/isocosm-graphshell` | sceno, scenomise |
| `crates/isocosm-views` | sceno, scenomise, scenotime |
| `crates/isonetry` | sceno optional (feature `family-net`) |
| `mesocosm/crates/mesocosm-views` | sceno, scenomise |

Reached only through Cambium or Graphshell packages: `eponym`,
`shared/isomere`, `shared/isometer` and `mesocosm-runtime`.

### knot-editor

One root names the crates. It declares sceno `>=0.0.7`, sceno-backdrops
`>=0.0.1` and scenotime `>=0.0.5` from Git graphshell, and scenograph
`>=0.0.6` and scenomise `>=0.0.7` from Git cambium. Its `[patch.crates-io]`
sends sceno and scenotime to Git graphshell.

| Member manifest | Crates and edge |
| --- | --- |
| `apps/desktop` | scenomise, scenograph, sceno, sceno-backdrops |
| `crates/knot-composition` | scenomise, scenograph, sceno, sceno-backdrops, scenotime |
| `crates/knot-editor` | sceno, scenotime; scenomise, sceno-backdrops, scenograph dev |
| `crates/knot-readings` | sceno, sceno-backdrops, scenomise, all optional (feature `portable-scenes`) |
| `crates/knot-sync` | sceno-backdrops |

`crates/knot-document` is a separate root that reaches the crates only
through Cambium. `incipit::curation` appears in 3 Rust files.

### merelyllc.com

| Root | Crates and source |
| --- | --- |
| `Cargo.toml` (`mer3ly-site`, standalone) | sceno, scenotime from Git graphshell; scenograph, scenomise from Git cambium; no versions |
| `crates/repo-graph/Cargo.toml` | sceno, scenotime from Git graphshell; scenomise from Git cambium; no versions |

Each root's `[patch.crates-io]` sends sceno and scenotime to Git graphshell
and scenograph and scenomise to Git cambium: eight entries in all.

### retinue

The workspace root declares none of the six; its members declare them
directly. No patch entries.

| Manifest | Crates and edge |
| --- | --- |
| `apps/signalman-desktop` (own root) | sceno from Git graphshell; scenomise from Git cambium; no versions |
| `apps/signalman` | sceno, sceno-backdrops from Git graphshell, both optional (feature `portable-scenes`) |
| `crates/station-route` | sceno from Git graphshell, `>=0.1.0` |

### turnstone

| Root | Crates and source |
| --- | --- |
| `Cargo.toml`, workspace dependencies | sceno `>=0.0.7`, sceno-backdrops `>=0.0.1`, scenotime `>=0.0.5` from Git graphshell; scenograph `>=0.0.7`, scenomise `>=0.0.8` from Git cambium |
| `Cargo.toml`, root package `turnstone` | sceno, scenograph, scenomise; scenotime under `cfg(not(target_arch = "wasm32"))` |
| `ports/graphshell/web/Cargo.toml` | direct: sceno, sceno-backdrops, scenotime from Git graphshell, no version; scenograph `>=0.0.7` with features `["toml"]` and scenomise `>=0.0.8` with features `["authoring"]` from Git cambium |

`[patch.crates-io]` in the root sends sceno and scenotime to Git graphshell
and scenograph and scenomise to Git cambium. The web root has none.

| Member manifest | Crates and edge |
| --- | --- |
| `crates/graphshell/graphshell-mcp` | sceno, scenotime |
| `ports/graphshell` | scenograph, sceno, sceno-backdrops, scenotime; scenomise with features `["authoring"]`; scenograph dev with features `["editor"]`; feature `workspace-editor` enables `scenograph/editor` |
| `ports/graphshell/blocks` | sceno |

`incipit::curation` appears in 1 Rust file.

### woodshed

| Root | Crates and source |
| --- | --- |
| `Cargo.toml` | workspace dependencies: sceno, sceno-backdrops from Git graphshell; scenograph, scenomise from Git cambium; no versions |
| `validation/relationship-recipe/Cargo.toml` | direct: sceno from Git graphshell; scenograph, scenomise from Git cambium; no versions |

No patch entries.

| Member manifest | Crates and edge |
| --- | --- |
| `crates/audio-pack-views` | sceno-backdrops, scenomise |
| `crates/woodshed-core` | direct from Git graphshell: sceno, scenotime, and sceno-backdrops optional (feature `portable-scenes`); scenomise inherited, optional under the same feature, with features `["djot"]` |
| `crates/woodshed-notation` | sceno, sceno-backdrops, both optional (feature `block-guest`) |
| `crates/woodshed-views` | sceno, scenograph, sceno-backdrops, scenomise |

`ports/hocket`, `ports/redshank` with its web package, and `ports/ringdown`
reach the crates only through Cambium. `incipit::curation` appears in 2
Rust files.

### Not consumers

Mere names none of the six in a live manifest. Its hits are historical
records under `support/family-promotion/` and two git-ignored scratch
copies. Armillary's `support/fixtures/check.sh` lists `sceno` among
forbidden names. No fork under `crates/` and no other repository names
them.

## Findings

**2026-12-19.** The [scene contract](../../../crates/sceno/src/scene.rs)
already separates a source from its instances.
`cambium/crates/cambium/scenes/scenomise/src/projection.rs` retains
occurrence maps but `projection/compilation.rs` starts items with one
reference card size. [Canvas strategy](../../../host/crates/canvas/cartography/src/canvas/strategy.rs)
supplies square node extents and keeps the first representation per node.
[Mark rebinding](../../../host/crates/canvas/cartography/src/canvas/projection_marks.rs)
also collapses occurrences. Preserve the maps through presentation rather
than inventing another source identity.

**2026-12-19.** The [frame loop](../../../host/crates/canvas/cartography/src/canvas/frame/render_loop.rs)
places node bodies before running a retained Livery/Buckram document.
[`LivePane`](../../../host/crates/canvas/cartography/src/canvas/frame/gnode.rs)
currently changes framing. It does not establish a live mount.
[PhysicsBoard](../../../host/crates/canvas/cartography/src/canvas/physics_board.rs)
already operates on items outside a graph but mixes body mapping with
permission checks. Extracting the whole type would import host policy.

**2026-12-19.** The [previous split](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md)
distinguishes Graphshell's contract and host roots. Both need checking,
as do Cambium, Turnstone and its separate web root. That set is not a
family-wide migration inventory. Check independent guests, source patches,
fixtures and external consumers before retiring donor paths.

**2026-12-21.** Checked which canvas sources name graph types. Of 262
Rust files in Cartography, 81 (about 16,150 lines) import no `NodeKey`,
`kernel`, `incipit`, `mere` or `petgraph` name. Some 60 of those use
`super::*`, so the figure is an upper bound on what is free of the graph,
not a list of what moves. The cut table above names donors for transforms,
paint, bodies and labels. The engine's fitting, culling, gestures and view
commands have these donors as well:

| Existing code | Keyed on | Move or keep |
| --- | --- | --- |
| `canvas/camera_host.rs` (`CameraHost`, `FitHost`), `canvas/controls.rs` (`CanvasCommand`), `canvas/gestures.rs` | `CameraView` and a host trait. No graph type. | Move. `FitHost::physics_paused` belongs to the motion adapter. |
| `canvas/cull.rs` | `PaintCmd` and a viewport rectangle | Move |
| `canvas/framing.rs` | `impl Canvas` over portable points | Move the fitting of points; keep which nodes are visible or selected |
| `canvas/input.rs`, `canvas/input/pointer.rs` | `impl Canvas`, `NodeKey`, URLs | Keep. Pointer state, rectangle selection and pick order move once they take an `ItemRef`. |
| `canvas/node_tier/lod.rs` | `NodeKey` slots | Move the slot assigner, generic over the item key |
| `minimap.rs` | `NodeKey` focus | Keep |

Woodshed's Stage already imports `CameraHost`, `FitHost`, `CanvasCommand`,
`FaceAlignment` and the wheel gestures from Cartography in
`woodshed/crates/woodshed-views/src/stage/canvas_camera.rs`. It is a second
caller of the shared view today and belongs in the one presentation path.
Isocosm's cameras (`isometer/src/camera.rs`, `isometer-render/src/camera.rs`,
`eponym-client/src/scene.rs`) are three-dimensional `glam` projections with
clip slabs. They are a spatial renderer in the sense of the depth plan, not
another copy of this view's camera.

**2026-12-21.** `Canvas::strategy_extents` returns `(side, side)` per
`NodeKey` (`canvas/strategy.rs`), confirming square extents and one
representation per node. `canvas/frame/render_loop.rs` expects a
“canvas Livery/Buckram node frame” after the bodies are placed.

**2026-12-21.** Consumer inventory, summarised from the
[per-manifest tables](#consumer-inventory) above. Eleven repositories name the six crates in 67 manifests,
across 23 independent roots with 34 patch entries. Mere names none in a
live manifest. No fork under `crates/` names any.

| Repository | Roots | Manifests | Patch entries | Crates |
| --- | ---: | ---: | ---: | --- |
| graphshell | 4 | 21 | 8 | all six |
| cambium | 1 | 8 | 4 | all six |
| isocosm | 4 | 9 | 0 | sceno, scenotime, scenomise |
| knot-editor | 1 | 6 | 2 | all but curation |
| woodshed | 2 | 6 | 0 | all but curation |
| turnstone | 2 | 5 | 4 | all but curation |
| distillery | 2 | 3 | 4 | sceno, scenotime, scenograph, scenomise |
| retinue | 2 | 3 | 0 | sceno, sceno-backdrops, scenomise |
| cleromancy | 2 | 2 | 4 | sceno, scenotime, scenograph, scenomise |
| merelyllc.com | 2 | 2 | 8 | sceno, scenotime, scenograph, scenomise |
| dramatis | 1 | 2 | 0 | sceno, scenotime |

Only three manifests name `curation`: the host root, Incipit and Cambium's
root, which Scenograph inherits. Two guest roots take `sceno` from Git
directly and sit outside both Graphshell workspaces:
`host/crates/script/block-host/guest` and
`host/crates/script/mod-host/guest-viewer`. The host root patches the four
contract crates from Graphshell Git to local paths and again under
`crates-io`. `cambium/scripts/test_check_port_boundaries.py` names
`crates/curation` as a fixture path. Roots that reach the crates only
through Cambium or `graphshell-endpoint` include Woodshed's three ports,
Isocosm's Eponym, Isomere and Isometer, Knot's `knot-document` and
Cleromancy's authority guest. Feature activation on those paths was not
resolved, and no lock was read.

## Progress

- **2026-12-19.** Recorded the engine boundary, host content, optional
  motion and pin scope decisions. The pin decisions moved to their own
  plan on 2026-12-21. The crates and running canvas remain in their current
  repositories. Runtime types above are design proposals.
- **2026-12-21.** Named the shared view and the motion adapter (D4).
  Confirmed curation's move. Added the remaining view donors and the
  consumer inventory to Findings.
- **2026-12-21.** Published `scenery` 0.0.1 and `sceneshifter` 0.0.1 as
  name-holding crates under `crates/`. Wrote the per-manifest consumer
  inventory into this plan.
