# platen

The pane composition home for the [mere](https://crates.io/crates/mere)
browser. Platen compiles a `forme::Arrangement` into the presentation plans a
host renders panes from: the workbench split tree, its tree projection, the
projection-geometry sidecar, and the document-canvas scene input for a pane
holding a document tile.

Platen emits structure and ratios. The host supplies the final rectangles.

`document-layout` is enabled by default and supplies `document_scene` and
`build_document_scene`. Consumers that need only pane plans, tree geometry and
structural accessibility can use `default-features = false`. This excludes the
document producer and its complex-script dictionary feature from their dependency
cone; ordinary document hosts retain it. The independent `workspace-editor` feature adds
checked Forme edits, previews, saves and history on either target.

## Modules

| Module | Contents |
| --- | --- |
| `tree_projection` | `ProjectionKind`, `TilePlan`, `PlanSlot`, `WorkbenchPlan`, `project_tree`, `tile_tree_from_plan` |
| `workbench` | `TileLayout`, `SlotView`; the live split tree, plus the forme bridge. `Workbench` is a compatibility alias. |
| `panes` | `PaneWorkspace`, `PaneKind`, `active_ids`; outer placement and pane state |
| `workspace` | `FormeSession`, `FormeWorkspace`, `WorkspacePreferences`; graph-backed reading views and layout editing |
| `accessibility` | `project_tile_layout`; AccessKit/uxtree structural projection of the live layout |
| `projection_geometry` | `Axis`, `TreeGeometry`, `TreeBranch` |
| `document_scene` | `build_document_scene` |

Root re-exports: `build_document_scene`, `Axis`, `TreeBranch`, `TreeGeometry`,
`PlanSlot`, `ProjectionKind`, `TilePlan`, `WorkbenchPlan`, `project_tree`,
`SlotView`, `TileLayout`, the compatibility `Workbench` alias, `project_tile_layout`, plus the
`VERSION` and `STAGE` consts.

## Key entry points

| Item | Signature / role |
| --- | --- |
| `project_tree(&Arrangement) -> WorkbenchPlan` | Root-level tile-bearing members into ordered slots; `StackedWith` members collapse into a tab-stack. |
| `tile_tree_from_plan(&WorkbenchPlan, impl FnMut(&TilePlan) -> Tile) -> Option<TileTree>` | Projects a plan onto `workbench::TileTree`. One slot maps to a bare stack; several map to an even `Row` split. |
| `TileLayout::to_tile_tree(impl FnMut(GraphMemberId) -> Tile) -> Option<TileTree>` | Same seam from the live split tree, preserving nesting and fractions. |
| `TileLayout::slot_views() -> impl Iterator<Item = SlotView<'_>>` | Flattened leaf stacks (members, active index, parent fraction) for the a11y / automation projection. |
| `TileLayout::to_arrangement() -> (Arrangement, Option<TreeGeometry>)` | Derives graph membership and the view tree. Repeated views also require their document bindings. |
| `TileLayout::to_persisted_json` / `from_persisted_json` | Saves geometry, document bindings and remembered identities. Prefer `from_persisted_json_with_limits` for recoverable errors. |
| `accessibility::project_tile_layout(&TileLayout) -> UxTree` | Structural AccessKit/uxtree projection. Graph-resolved labels and bounds stay host-owned. |
| `build_document_scene(&EngineDocument, Viewport, &DocumentStyleSheet) -> LaidOutDocument` | Wraps `document_canvas::layout_document` for a pane holding a document tile. |

`TileLayout` mutation API covers `open_tile`, `open_split`, `open_stack`,
`open_in_slot_of`, `close_tile`, `activate`, `move_to_slot_of`, `split_beside`,
`split_beside_axis`, `split_out`, `stack_all`, `split_all`, `clear_tiles`, and
the divider reads/writes `weights` / `set_weights` / `split_fractions` /
`set_split_fractions`. Mode state is `mode`, `set_mode`, `toggle_mode`,
`is_tiled`, `ensure_tiled`; a new workbench starts in
`ProjectionKind::Cartography`.

## Saving placement and reading state

`FormeLimits` defaults to 256 open tiles, 1,024 remembered tile identities and
32 split levels. Pass the host's limits through `validate_config` and use
`TileLayout::try_edit` and `from_persisted_json_with_limits` for changes and
restore. A refused edit leaves the prior tree intact. A refused restore must
leave the stored bytes available for retry with compatible limits.

The original view uses its graph member's UUID. Ordinary opening reuses
the focused showing of that document, falling back to layout order.
`duplicate_view` inserts an active tab beside its source with its own UUID.
Each showing consumes one open tile. Resolve graph operations and labels
through `document_for_view`; key focus, passage, appearance, history and
close actions by view. Copy reading state in `WorkspacePreferences::duplicated_view`
before focus moves. Duplicating does not append a navigation to the copy.

`FormeWorkspace::view_region` retains all visible targets. `region` projects
one pin per graph member. `panes::active_ids` reads the host's projected
workspace, so temporary switcher layouts leave the saved splits untouched.

With the editor enabled, use `FormeSession::from_bytes_with_limits`.
`personal_edit` returns a save request. Prepare it immediately, write its
bytes against the supplied baseline, then call `finish_save`. A failed write
keeps `pending_personal` available for retry or discard. A named draft uses
`unlock`, `edit` and Apply or Discard. The host chooses which session to
write and owns graph scope and publication rights.

JSON keeps the original nested geometry through 30 splits. Four JSON containers
per split plus the enclosing record and history leave insufficient room for
the default 32 in a 128-level parser. Deeper trees use a checked preorder
list: each split names its axis and one share per child, each stack its ordered
view IDs and active index. The reader checks arity, shares, identities and
nesting before rebuilding that tree. `FormeLimits::MAX_DEPTH` keeps the same
127-level structural ceiling for decoded layouts without relaxing JSON parsing.

## Dependencies

| Crate | Why |
| --- | --- |
| `incipit` | Owns `forme::Arrangement` and `FormeDocument`. |
| `workbench` (Cambium) | `Tile`, `TileTree`, `TileBranch`, `SplitAxis`, `TileId`, and `ContentSource`, the reusable workspace contract Platen projects onto. |
| `document-canvas` (Mere workspace, optional) | Document layout behind the default-on `document-layout` feature and `build_document_scene`. |
| `inker` (git, genet `main`) | `EngineDocument`, the document scene input. |
| `serde` / `serde_json` | Plans and persisted workspaces. |
| `uuid` | Graph member and view identifiers. |

## Decomposition, 2026-07-09

The graph-scene paint lane left platen for the `canvas` crate: `scene_paint`,
`cartography_scene`, `coupling_paint`, the underlay, and cartography geometry
now live in pictograph's `canvas` module (`crates/canvas/pictograph/src/canvas`). Platen keeps the pane lane.

## Status

Pre-1.0 (`STAGE = "pre-alpha"`). `project_tree` surfaces root-level members
only; tiles nested inside an arrangement `Group` are not yet projected. Sibling
projections (lattice, corridor) are added when a surface needs one.

## License

MPL-2.0 (see LICENSE).
