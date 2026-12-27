# Scenes with depth: flat scenes viewed at an angle, and spatial scenes

**Status: plan, 2026-12-16.** Nothing here is built. D1 to D7 record the
rulings.

**Ownership, 2026-12-19.** Read the locations below against the
Scenograph engine plan (`scenograph/design_docs/scenograph_docs/implementation_strategy/2026-12-19_scenograph_engine_plan.md`).
The general camera, projection, placement of upright content and picking
belong to the engine. Cartography supplies the graph reading for lift;
the host supplies the terrain backend, content and device. D1 to D7
continue to distinguish a view effect from a fact about the subject.

There are two kinds of scene, and a viewer offers whichever fits:

- A **flat scene viewed with depth**. Positions are 2D. The view tilts, and
  nodes rise by some fact about the graph: recency, distance from the focus,
  number of links. The height belongs to the view and changes nothing stored.
- A **spatial scene**. Positions have a real elevation, because the subject
  has one. The first is a Cosmograph world: terrain drawn by isometer, with
  the world's graph standing on it as upright cards that hills can hide.

## Decisions

- **D1. Both kinds (Mark, 2026-12-16).** New.
  "I don't think that one is the correct solution for all situations. I think
  that both make sense." Each is an option a view offers. Neither replaces
  the plain flat view.

  Links: area The stack · summary Offer tilted flat scenes and true spatial scenes as separate view options

- **D2. Ground format (Mark, 2026-12-16).** New.
  "1 if there is an existing open format that would work. Otherwise, why not
  2 via the host contract/wit?" Option 1 was sending voxel blocks. One does
  work: MagicaVoxel `.vox`, sent as tiles ([format](#the-ground)). The
  in-process route through the host contract is therefore not needed, and
  worlds on another machine can be shown in 3D too.

  Links: area The stack · summary Send ground to viewers as content-hashed vox tiles

- **D3. Placement (Mark, 2026-12-16).** New.
  "Is there an argument for 2 for xr/ar/vr? Otherwise 1". Option 2 was a full
  3D transform per item, option 1 an added height. XR does need a full 3D
  pose, but one for the whole scene, held by the host that mounts it. Items
  get an elevation ([reasoning](#xr)).

  Links: area The stack · summary Give scene items an elevation and keep any full 3D pose at the mount

- **D4. Things with no place (Mark, 2026-12-16).** New.
  "Anchor, else list (Recommended)". A thing with no position of its own sits
  over the places it is linked to. With no such link it goes in a list beside
  the view, never at an invented spot.

  Links: area The stack · summary Anchor placeless things over linked places and list the rest beside the view

- **D5. No waiting for another consumer (Mark, 2026-12-16).** Amends the
  projection grammar's promotion rules.
  "I don't accept gates like these. I am the consumer. I am the one doing it."
  A capability Mark wants is reason enough to build it. No addition to the
  projection grammar waits for a forcing proof, a first product consumer or a
  second one. What stays is quality: provenance, deterministic behaviour and
  an accessible way to use the result.

  Links: area The stack · amends primitive-representations D3 · summary Projection grammar work never waits for a forcing proof or a second consumer

- **D6. Bevy is out (Mark, 2026-12-16).** New.
  "Bevy is not an embeddable option here." It is too large to adopt and too
  large to cut down.

  Links: area The stack · summary Bevy is not a renderer candidate for the stack

- **D7. The kiss3d fork may return (Mark, 2026-12-16).** New.
  "resurrecting the fork is ok, if actually used. close the dang loops".
  The change that brings it back is the change that calls it. The same goes
  for every part of this plan: nothing lands without its reader.

  Links: area The stack · summary The kiss3d fork may return in the same change as something that uses it

On packaging isometer, Mark accepted any form: in place, moved out, or
published.

## Two heights that never mix

| | View depth | Elevation |
|---|---|---|
| What it is | A reading of the graph | A fact about the subject |
| Where it lives | The view's settings | The scene |
| Who sets it | The person looking | The endpoint |
| Sent over a carrier | Never | Yes |
| Example | Recent pages stand taller | This site is on a hill |

Invariants:

- A view never writes view depth into a scene, a score, a hold or a file of
  positions. Only the choice of reading is saved.
- `(x, y)` is the same in every mode. Switching mode moves the camera only.
- View depth is not applied in the spatial mode, where it would read as
  elevation. The control is disabled there and says why.
- A mode that cannot run falls back to flat, with the reason shown in the
  pane. One pane falling back does not affect another.

## View settings

Illustrative. Cartography translates its channel settings into per-instance
lift for the Scenograph view, replacing `height_by_degree: bool` and the
unused `ProjectionDimension`.

```rust
pub enum ViewMode { Flat, Tilted, Spatial }

pub struct ViewDepth {
    pub channel: Channel,      // saved by id, such as "rings.focus"
    pub scale: DepthScale,
    pub invert: bool,
}

pub enum DepthScale {
    /// (value - base) * per_unit, clamped to 0..=cap.
    Step { base: f32, per_unit: f32, cap: f32 },
    /// The largest value reaches `max`; the rest in proportion.
    Fit { max: f32 },
}

// Added to the per-pane Viewport:
pub mode: ViewMode,
pub depth: Option<ViewDepth>,
```

- **Usable channels** hold one number per node: `mass.*`, `depth.*`,
  `rings.focus`, `weight.*`, `importance.*`, and `order.*` by rank. Kinds,
  groups, pairs, distances between pairs, coordinates and edge subsets are
  not heights, so the picker leaves them out.
- **Distance from the focus** is `rings.focus` or `depth.focus`. With no focus
  the channel is empty, every node stays down, and the pane says a focus is
  needed.
- **A node missing from the channel** stays at ground level and is marked as
  having no value, so it does not read as a low one.
- **Today's behaviour** becomes a preset: degree, `Step { per_unit: 16, cap: 80 }`.
  `weight.degree` counts degree plus one, so that preset uses `base: 1`.
- **Cost.** `channel_values` takes `&mut self` and may compute. Heights are
  resolved once per graph or channel change into a map that `node_height`
  reads, because billboards, folds and the GPU node tier all call it per node.
- **Per view.** `height_by_degree` is canvas state today, so two panes on one
  graph share it. Moving it to `Viewport` separates them.
- **Saved.** Mode, channel id, scale, yaw and tilt go in the saved view record.
  This takes over the open yaw and tilt item in the graph view curation plan.
  An unknown channel id loads as no depth, with a notice.

Turnstone's `ToggleIsometric` and `ToggleHeightByDegree` stay as commands that
set these fields, so existing bindings and scripts keep working. New commands
set the mode and the channel by id.

## Elevation in `sceno`

Illustrative. Each field is skipped when empty, so existing scenes keep their
exact bytes.

```rust
// ProjectedItem and Space
pub elevation: Option<f32>,     // scene units, up from the parent space
// RoutedRelation
pub elevations: Vec<f32>,       // empty, or one per point
// Space
pub role: SpaceRole,            // Scene (default) or Aside
// ProjectedItem
pub anchored_to: Vec<InstanceId>, // empty for a thing with its own place
// ScoreItem
pub elevation: Option<f32>,
```

- **Composition.** Going up the space chain:
  `up_parent = space.elevation + space.transform.scale * up_child`. Yaw turns
  about the vertical only. There is no tilt in the format.
- **`None` and `Some(0.0)` differ.** `None` means the subject has no elevation
  and the thing rests on the ground where it stands. `Some(0.0)` is sea level.
- **Footprints stay 2D.** On the ground a footprint is the area occupied. An
  upright card uses the same width and height, facing the camera.
- **Regions** drape over the ground. They carry no elevation.
- **Solvers** place `x` and `y` and pass elevation through. Dropping it from a
  score would change placement, so `SCORE_VERSION` goes from 6 to 7. Holds
  stay 2D: dragging a node moves it across the ground.
- **scenotime.** Diffs and deltas carry the new fields. Transitions
  interpolate elevation between two values, and cut when one side is `None`.
  `SceneTables::pick(Vec2)` is unchanged and still answers flat views. A new
  `space_to_world_up` composes elevation.
- **Older readers.** These structs refuse unknown fields, so an older reader
  rejects an item with an elevation instead of drawing it wrongly. The
  endpoint sends elevation only to a viewer that asked for it, and otherwise
  sends the same scene without it.
- **`Aside`** marks a space laid out in its own panel. This is the list of
  unplaced things. It is never drawn over the ground.

Adding fields breaks every place that builds these structs by hand. A search
finds `ProjectedItem {` in 67 Rust files and `RoutedRelation {` in 21, across
graphshell, cambium, isocosm, cleromancy, woodshed and knot-editor.

## The ground

### Two ways to have it

| Viewer | Where the ground comes from | What crosses the network |
|---|---|---|
| Holds a full copy of the world | Grown locally from the world's starting data and its changed cells | The accepted log. A dig is one command |
| Looks in without a copy | `.vox` tiles made for that viewer | Index and tiles |

- Both give the same `GroundSource`, so the view does not know which it has.
- A full copy already works this way for play: peers replay the accepted log
  without deciding anything again (isocosm Host 5). The viewer reads that copy
  and fetches no tiles.
- **A full copy holds every secret.** Host 5 makes it a separate grant from a
  seat or a view. A player without that grant gets tiles cut to what they may
  know, even where the link is slow.
- **Tiles may arrive by any route:** the session, another peer, or a file on a
  stick. The index names each by content hash, and the viewer checks it. The
  index itself comes from the endpoint, since it carries what this viewer may
  see.
- **Low-bandwidth links such as LoRa** suit the log, never tiles. Two things
  are not known: how large a typical command is, and which carrier would do it.
  The session network plan does not mention radio.

### Why `.vox` for tiles

| Need | `.vox` |
|---|---|
| Published format with Rust support | Yes. The specification is public in an MIT repository (ephtracy/voxel-model). `dot_vox` 5.2.0 (MIT) reads and writes it, and isometer already reads it |
| Enough materials | 255 colours. Isometer's terrain table holds 64 entries, one of them "unknown" |
| Large worlds | One model is at most 256 cells a side, so the ground is cut into tiles |
| Partial updates | Each tile is its own file with its own hash |
| What a material is | Colour only. Names go in the index |

Others looked at: the glTF voxel extension is an open proposal, unmerged
(KhronosGroup/glTF 2496), and the 3D Tiles one that builds on it is a draft on
a branch. OpenVDB is mature, but its Rust crate, `vdb-rs`, was last released in
January 2024 and the format suits sparse volumes of numbers.

The cost is size. `.vox` spends 4 bytes on each filled cell, where isometer
holds 1 byte for every cell. Ground that fills the 8 MiB terrain budget can
take up to 32 MiB as `.vox`, before any carrier compression. Tiles load
nearest first, so a view can start before all of it arrives.

### What is sent

Illustrative. `PresentationManifest` gains `grounds`, keyed by space.

```rust
pub struct GroundOffer {
    pub index: ContentHash,
    pub byte_size: u64,
    pub label: String,          // what a person is told this ground is
}

/// Versioned CBOR, like the other chirograph values.
pub struct GroundIndex {
    pub cell: f32,              // scene units per cell
    pub origin: [i32; 3],       // lowest corner, in cells (x, up, y)
    pub tile: u16,              // cells a side: a multiple of 8, at most 256
    pub bounds: [[i32; 3]; 2],  // what this viewer was sent
    pub materials: Vec<GroundMaterial>, // palette index 1 upward, at most 63
    pub tiles: Vec<GroundTile>,
}
pub struct GroundMaterial { pub name: String, pub colour: [u8; 3], pub water: bool }
pub struct GroundTile { pub at: [i32; 3], pub resource: ContentHash, pub bytes: u32 }
```

- **Carriage.** Tiles are ordinary resources. They use the existing `fetch` and
  `chunk` calls and work over every carrier.
- **Changes.** An edited tile gets a new hash and a new index. The viewer
  fetches the tiles it lacks. `PresentationChange` gains `ReplaceGround`.
- **Negotiation.** `PresentationCapability` gains `Elevation` and `Ground`. An
  older provider cannot decode an unknown capability, so the viewer reads the
  descriptor from `discover` first and sends them only to a provider whose
  version knows them.
- **Not source data.** The hosting contract says an endpoint discloses scenes
  and never source data. A tile is a picture of the ground in voxels, prepared
  for one viewer, with no simulation state in it.
- **Disclosure.** Only cells the viewer's seat may know are written. Ground
  ends in a sharp edge there (isocosm Presentation 7). A missing cell means
  "not sent". The viewer never describes it as empty, and nothing in the index
  hints at what was left out.
- **Axes.** `.vox` is Z-up and scene `y` runs south. The writer and reader
  share one conversion, tested on a lopsided tile so a mirror image fails.
- **Bad input.** A tile over its declared size, off the grid, or using a colour
  with no material is refused. Its area shows as missing, with a notice.

### Cosmograph's side

- **Position.** Every map shape (plane, ring, torus, sphere) is stored as a
  rectangle of sites, and `Grid::at(site)` gives column and row. The site's
  centre is `(column + 0.5, row + 0.5) * side`. The graph view uses a spiral
  today and keeps it for the flat mode's own arrangement.
- **Elevation.** The site's elevation condition, read through the world's
  skeleton rules. `climate::height` computes height above water but is private.
  It needs a public reading of elevation and water separately, so the sea can
  be drawn at its own level.
- **Wrapping worlds** are shown as their flat map. The edges that join are
  marked, and a route crossing one is drawn as two labelled stubs, never as a
  line across the whole map. A globe is not part of this plan.
- **No terrain, or no grid.** A world without skeleton rules has no elevation.
  It is offered flat, with that reason.
- **Two levels.** *World ground*: each site as a block of cells at its
  elevation, with water filled to its level. *Site ground*: the site's stored
  volume (`Volume::paged_stored`), so past digging shows. Opening a site moves
  between them. Each level is its own space.
- **Anchoring.** A group, person or other placeless thing uses its direct
  `holds`, `resides`, `in-region` or location links to disclosed places. One
  place: above it, stacked with others there. Several: above their midpoint,
  with a line to each. `anchored_to` is filled in, and the card is drawn as
  anchored so it does not claim an exact spot. Kinship alone places nobody.
- **Hidden places.** If a person's home is undisclosed, they go to the list as
  "no place shown". The wording is the same whether a place exists or not.

## Drawing a spatial scene

Illustrative. The view consumes a replaceable spatial renderer. The host
binds its concrete renderer to the view.

The trait is built in `scenery`, with a CPU height field as its test
renderer, by the shared view plan
(`scenograph/design_docs/scenograph_docs/implementation_strategy/2026-12-25_shared_view_plan.md`,
scenograph:shared-view D3). Isometer's cards, lines, tiles and the host
adapter stay in this plan.

```rust
pub trait SpatialRenderer {
    fn abilities(&self) -> Abilities;   // shadows, transparency, perspective...
    fn set_ground(&mut self, ground: &dyn GroundSource);
    fn frame(&mut self, view: &SpatialView, cards: &[Card], lines: &[Line])
        -> Result<wgpu::TextureView, SpatialError>;
    fn project(&self, at: [f32; 3]) -> Option<ScreenPoint>; // with depth
    fn pick(&self, at: [f32; 2]) -> Option<SpatialHit>;
}
pub enum SpatialHit { Card(InstanceId), Ground { at: [f32; 3], material: u8 } }
```

| Layer | Work | State |
|---|---|---|
| netrender | Places the finished picture in the page | Exists |
| Cambium | `TextureProducer` leaf that owns the picture's area and input | Exists |
| isometer | Terrain, camera, depth, ground picks | Exists |
| isometer | Upright image cards and lines that test against terrain depth | To build. Sprites are baked from bodies and glyphs are strokes, so neither takes a card image |
| isometer | `.vox` tiles as a `BrickSource` | To build. The current loader reads the first model of a file |
| Scenograph | View projection, card placement, depth ordering and pick coordination | To build |
| Graphshell host | The renderer adapter and host-supplied card images | To build |
| Turnstone | The `spatial` feature, mode switch, side list | To build |

- **Cards** are painted by the existing card painter to textures on the shared
  device, then drawn at one texture pixel per screen pixel so text stays sharp.
  A focused or edited card lifts out as ordinary UI above the picture, and is
  never hidden.
- **Hidden cards.** Terrain hides them. The selected card and its neighbours
  show an outline through terrain, as a setting that is on by default.
- **Crowding.** Cards that overlap on screen collapse by the detail ladder:
  card, then label, then dot.
- **Camera.** The 2:1 dimetric view in quarter turns is the default (isocosm
  Presentation 1). Free orbit and perspective are settings.
- **Picking** takes the nearest of cards and ground. A ground hit selects the
  site under it. Both produce the same `InstanceId` intents as a flat click,
  and selection is shared with every other view of the scene.
- **Without 3D.** The flat view and the side list come from the same snapshot,
  hold every item, and allow every action. Keyboard order and screen reader
  names come from the snapshot, so the picture never owns them. A place's
  elevation is read out where it is disclosed.
- **Failure.** No suitable device, lost device or memory refusal: flat view,
  same selection, same centre, reason shown.

**Packaging.** Graphshell's adapter takes isometer as a git dependency on
isocosm's `main`, the family's usual form. Isometer's own workspace names no
graphshell crate, so there is no cycle. It is marked `publish = false` and its
own git dependencies would have to be on crates.io first, so publishing is
possible later and not required here. Everything named above is already on wgpu
30.0.2. Isocosm is MPL-2.0.

## The renderer

Isometer is the right tool for voxel ground: it traces paged terrain, gives
exact picks, runs on the app's device and is already a Cambium leaf. It draws
no shadows, ambient occlusion, transparency or water, all of which isocosm
case 22 asks for.

kiss3d 0.47.0 has those, and our fork is much closer to fitting than this plan
first said. Read and tested 2026-12-16:

| Question | Answer |
|---|---|
| Our device, our encoder, our target | Yes. The fork's GPU test passes |
| Hidden by isometer's terrain | Yes. It starts a frame from a depth texture we give it, in isometer's format and direction |
| Hands back shadows and lights for the tracer to use | Yes, `light_exports`. No isometer shader reads them |
| Terrain casting shadows | No. Its shadow maps hold only meshes it draws |
| Ambient occlusion on terrain | No. It works from kiss3d's own geometry |
| Sharp image cards | Partly. Textured quads work and tone mapping can be off. A card already on the GPU has no public way in as a texture |
| Same math types as Rapier | Yes, `glamx` 0.3 |
| Dependencies | 9 crate names Turnstone lacks, and winit 0.30 beside its 0.31 beta |
| Thread-local context | Still there, scoped by our patch |
| Upkeep | Our 7 commits, about 830 lines. Upstream is 2 commits ahead |

Isocosm case 1313 retired the fork partly because no crate called its shadows,
tone mapping or glTF loading. Those had never been connected, so their being
unused said nothing about whether they were wanted.

**Who draws what** (a reading of the 2026-12-16 review, under D7):

- **Isometer** draws ground, bodies and hunks, and lights them. It already
  builds an occlusion volume holding terrain and everything moving over it, one
  bit a cell. One ray through it answers "is this lit?" for all of them, in both
  directions, which shadow maps of meshes cannot. Nothing reads it yet. Wiring
  it to the terrain and body shaders is the missing step, and ambient occlusion
  uses the same rays.
- **Cards and lines** are one depth-tested pass in isometer, outside scene
  lighting so text stays true.
- **The kiss3d fork** draws ordinary meshes: imported glTF models, which case
  1265 asks for and isometer has no path for. It starts from isometer's depth.
  It comes back with that importer as its caller.
- **Not chosen:** renderling calls itself alpha and needs the Rust GPU toolchain
  to change shaders. Rerun's `re_renderer` embeds well but adds 61 crate names,
  video codecs among them. three-d is OpenGL.

Against this: isometer is ours to maintain for good, and kiss3d already has
much of the lighting. Using it for the ground would still leave the tracer, with
a second lighting system beside it.

## XR

Nothing for XR is built by this plan. D3 asked whether it changes the format:

- **Two eyes and head tracking** are extra cameras. wgpu has had multiview on
  Vulkan, Metal and DX12 since 28.0.0, and the `openxr` crate is maintained.
- **Putting a world on a table or wall** needs a full 3D pose for the whole
  scene. That belongs to the mount, beside size and clipping, because the
  person places it and the endpoint never learns where.
- **Tilting one card inside a scene** is the only case needing rotation per
  item. No case calls for it yet. It could be added later as another optional
  field, the way elevation is here.

## Feature targets

Dependencies: S3 needs S2. S4 needs S2 and S3. S5 needs S3. S6 needs S4 and S5.
S1 stands alone.

### S1. Flat scenes viewed with depth

- Every usable channel can be chosen as height, in two panes on one graph, each
  with its own choice.
- The degree preset matches today's `node_height` for every node in a fixture
  graph, including the cap.
- Node bodies, fold stand-ins and the GPU node tier agree on height, and clicks
  land on what is drawn.
- Saving and reopening restores mode, channel, scale, yaw and tilt, with node
  positions byte-identical before and after.
- `height_by_degree` and `ProjectionDimension` are gone from the tree.
- Screenshot of one graph by recency, by distance from focus and by degree.

### S2. Elevation in the scene format

- Scenes and scores without elevation serialize to the same bytes as before,
  apart from the score version.
- Round trips, diffs, deltas and transitions cover elevation on items, spaces
  and relations, through nested and scaled spaces.
- A relation whose elevations do not match its points is rejected by validation.
- Every repository listed above builds against the new types.

### S3. Ground over the contract

- A viewer with a full copy draws the same ground as one sent tiles, cell for
  cell, and fetches none.
- Tiles loaded from a file pass the same hash check as tiles from a session, and
  an altered one is refused.
- A world's ground goes out as index and tiles, comes back, and matches cell
  for cell, over both an in-process and a remote carrier.
- The same tiles open in MagicaVoxel the right way round.
- One edit changes one tile's hash and refetches that tile only.
- A viewer without the new capabilities gets the flat scene from the same
  endpoint, and an older provider still opens.
- Malformed, oversized and off-grid tiles are refused without a panic.

### S4. Cosmograph worlds as spatial scenes

- All four map shapes place every site at its grid position and elevation, with
  joining edges marked.
- Every graph node is placed, anchored or listed, and the three counts add up
  to the node count.
- Two seats with different knowledge get different ground, and a byte search of
  the smaller one finds no tile, name or count from outside it.
- World ground and site ground both open, and a dug site shows the digging.

### S5. The 3D view

- Isometer draws tiles, cards and lines behind `SpatialRenderer`. A test
  renderer passes the same trait tests.
- A hill in front of a card hides it, and the card returns when the camera
  turns. A click on the hidden part picks the hill.
- Card text at rest matches the flat view's text pixel for pixel.
- Terrain stays inside the 8 MiB default budget, with the bytes sent recorded.

### S6. Turnstone

- A world offers flat, tilted and spatial. Selection, centre and actions carry
  across all three.
- The side list shows unplaced things with their links.
- Every item and action is reachable by keyboard and named to a screen reader
  with the spatial view open.
- Forced device loss falls back to flat, with its reason, in that pane only.
- Building without the `spatial` feature pulls in no isometer crate.
- Screenshots of one world in all three modes.

## Findings

**2026-12-16, read from the code.**

- `cartography/src/canvas/cartography.rs:459`: `node_height` is the only source
  of height, `min(16 * degree, 80)` when `height_by_degree` is set.
- `cartography/src/request.rs:113`: `ProjectionDimension` is set, and only
  tests read it.
- `cartography/src/canvas/types.rs:89`: `Viewport` holds yaw and tilt per pane.
- `sceno/src/scene.rs`: items, spaces, relations, regions and backdrops refuse
  unknown fields. `Scene` does not.
- `chirograph/src/lib.rs:416`: resource chunks are at most 512 KiB.
- `isocosm/shared/cosmograph/src/map/grid.rs:143`: `Grid::at` gives a site's
  column and row. A sphere is six faces in a 3 by 2 layout.
- `isocosm/shared/cosmograph/src/climate.rs:74`: `height` is private, and 0 for
  a world without skeleton rules.
- `isocosm/shared/isometer/crates/isometer-lens/src/lib.rs:132`: 64 terrain
  materials, entry 0 meaning unknown.
- `isocosm/shared/isometer/crates/isometer-mesh/src/bake/vox.rs:24`: `load_vox`
  takes the first model and ignores scene transforms.
- A search of isometer's WGSL found no shadow or ambient occlusion shading.

**2026-12-16, checked online.** Release dates and licences from crates.io and
GitHub. The glTF and 3D Tiles drafts and wgpu's changelog were read directly.
Not checked: how any
alternative looks on this scene.

## Progress

- 2026-12-16: plan written. Nothing built.
- 2026-12-16: D7. The ground section now separates a full copy from a viewer
  without one, and the renderer section says who draws what.
- 2026-12-16: D5 and D6. The second-consumer question and the three-way picture
  comparison are removed, Bevy with them. The renderer section is rewritten
  from kiss3d's code, and a review of rendering and physics is under way.
- 2026-12-25: the `SpatialRenderer` interface and its test renderer moved to the
  shared view plan (scenograph:shared-view D3).
