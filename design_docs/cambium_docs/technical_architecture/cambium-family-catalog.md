# Cambium family catalog

**Status: branch inventory, 2026-12-07, reconciled with the hosting merge
2026-12-13.** The four application crates live in `host/crates/views/`.
`surface-api` and its old-name re-export `mere-surface-api` are both 0.3.0.
For repository ownership and the independent consumer roots, use the
[split plan](../implementation_strategy/2026-12-13_cambium_split_plan.md).
[Component catalog](component-catalog.md) covers acceptance of base controls.

Line counts are `src/**/*.rs` including tests, at branch `hosting-contract`. "Dir" is relative to `host/crates/cambium/` unless it starts with `views/` (`host/crates/views/`).
"Class" is a proposal: **base** (generic toolkit), **host** (platform glue),
**domain** (names a product contract or data model), **tool** (test/probe).

## 1. Crates in the family

| Dir | Package | Lines | Class | What it is | Notable deps |
|---|---|---|---|---|---|
| meristem | meristem | 3.6k | base | View/element/message core, reactive trace | kurbo, anymore |
| sprigging | sprigging | 3.0k | base | Layout geometry: slots, grid, arrange, paths, glyphs | accesskit, vello |
| backstep | backstep | 0.6k | base | Undo history, clipboard, nav | none |
| control-tokens | control-tokens | 0.6k at merge | base | Control sheet validation, token tables and build-time CSS expansion | none |
| cambium-winit | cambium-winit | 0.3k | host | winit scroll mapping | cambium, winit |
| cambium | cambium | 54.7k | base + domain (mixed) | Controls, runner, composition; see section 2 | see section 2 |
| workbench | workbench | 1.9k (no src/, files at crate root) | base | Split-and-tab workspace model | serde |
| cambium-rootstock | cambium-rootstock | 34.8k | host | Host runtime: frame, input, a11y publication, multi-host, presentation | genet-*, netrender, wgpu, accesskit |
| cambium-genet-winit-host | cambium-desktop | 5.7k | host | Desktop window host, decorations, placement | rootstock, cambium-a11y, taproot, genet-winit |
| cambium-genet-web-host | cambium-web | 5.8k | host | Web host, mirror, mount, recovery | rootstock, genet-presenter |
| cambium-winit-a11y | cambium-a11y | 6.1k | host | AccessKit forest publishing for winit | rootstock, sprigging, genet-winit |
| mandrake | mandrake | 6.3k | tool | Scripted probe harness: clicks, captures, checkpoints, cost | cambium, rootstock, apparatus-core |
| views/mere-view | mere-view | 11.2k | domain | Mere graph views: query, subgraph, tiers, editors | cartography, incipit, kernel, uxtree, platen |
| views/mere-overmap | mere-overmap | 5.1k | domain | Owner graph history, saved views, routes, wire | graphshell-client, graphshell-door, cartography, portolan |
| views/sheet-leaf | sheet-leaf | 0.5k | domain | Sheet surface theme leaf | cartography, tabard |
| views/dramatis-pane | graphshell-dramatis-pane | 0.5k | domain | Dramatis pane (personae, vault) | cambium, control-tokens, dramatis-surface, graphshell-client, graphshell-endpoint |
| scenes/scenograph | scenograph | part of 19.1k | domain | Authoring model for Scenograph projection definitions | |
| scenes/scenomise | scenomise | part of 19.1k | domain | Placement algorithms for scenograph scores | |

Observations:
- Meristem, Sprigging, Backstep, Workbench and control-tokens are independent of the application views.
- mere-view, mere-overmap, sheet-leaf and dramatis-pane are consumers of Cambium and now live in `host/crates/views/`. The scenes crates stay: sceno and scenograph are shared vocabulary (ruling below).

## 2. Modules inside `cambium`

### 2a. Runtime (base)
runner 2.5k, composition 1.1k, composition_scheduler 0.7k (+0.3k tests), retained_composition 3.6k, retained_mount 0.7k (uses workbench), reactive_diagnostics 0.5k, component 0.8k, context 0.6k, element, event, events, propagation, focus, focus_request, focusable, key, keyed, pointer, hover, wheel, splice, pod, value, portable, face, file, multi 0.6k (one state, N windows), surface 1.1k (uses surface-api, see 2c).

### 2b. Controls (base)
The merged tree also has `control_sheets` (compiled styles and token lookup)
and `control_token_settings` (typed settings rows and overrides). Cambium
uses [control-tokens](control-tokens.md) at build time and at runtime.

controls 2.2k (uses genet-text), radio, select, slider, range_scrubber, styled_field (tinct), text, menu, disclosure 1.1k, summary_body, overlay, overlay_surface, popover, detail_popover, detail_panel, action_list, optional_action, command_surface (hest), command_menu_bar, selection_bar, reorderable_list, sectioned_list, paged_list, grid 1.1k, tabs (workbench), split, resize_handle, status_bar, status_note, title_bar, shell, tags, validation_finding, scope_field, focus_card, editor, block_editor, arrangement, fold_projection, reading_find, reading_toolbar, frisket 1.4k + frisket_presentation + forme_swatch + workspace 1.0k + workspace_chrome (all workbench).

### 2c. Domain-bound modules
| Module | Lines | Binds to | Gate today |
|---|---|---|---|
| projection_table | 2.3k | sceno, scenograph, scenomise; graphshell-client for the frozen form | `frozen-table` gates only the graphshell-client part |
| opened_link | 0.7k | sceno, scenograph, scenomise | none |
| graph_canvas | 3.7k | sceno (via sprigging canvas) | none |
| atlas | 0.6k | sceno | none |
| backdrop_scene | 0.3k | sceno-backdrops | none |
| setting_row, setting_row_managed*, setting_row_session | ~2.3k with tests | surface-api | none |
| surface | 1.1k | surface-api (type-erased product runners) | none |
| persona_picker | 0.3k | dramatis, identity | `persona-picker` |
| highlight | 0.4k | illume, tinct | `highlight` |
| scope_navigation | 1.5k | hodograph | none |

After the rulings in section 3, every row here except projection_table's frozen form, persona_picker and highlight counts as base; the table records what each binds to. About 13k of cambium's 54.7k lines bind to a domain crate. Of the domain deps, only graphshell-client, dramatis and illume are gated.

## 3. Rulings and research (2026-12-07)
1. **sceno and scenograph are shared vocabulary (markik).** They count as base. graph_canvas, atlas, opened_link, backdrop_scene and projection_table's scene parts stay in `cambium`; only projection_table's frozen form (graphshell-client, behind `frozen-table`) is domain. Treat the `scenes/` crates as base too.
2. **surface-api (was mere-surface-api) is product-neutral.** Renamed 2026-12-07. It lives at `host/crates/system/surface-api`, and its only dependency is workbench (for `SettingsRef`). It holds two contracts and does not let an app present a mere or reach a reservoir:
   - `settings`: a settings projection (`SettingSpec`, `SettingControl`, `SettingsProvider`) plus an opt-in compare-and-commit form (`RevisionedSettingsProvider`). The product owns values and storage; a host renders the projection.
   - `surface`: a data-only descriptor for discovering and admitting a product surface (`SurfaceDescriptor`, `SurfaceSourceShape`, `SurfaceAvailability`), frozen as v1 on 2026-08-26.
   Users in the host tree: cambium, cambium-a11y, system/settings-wit, pelt desktop.
   Class: base contract. The setting_row group and `surface` stay in `cambium`.
3. Still open: hodograph (scope_navigation) and hest (command_surface) are small shared crates. Proposal: base, the same reasoning as sceno.
4. Importers: section 4.

## 3a. What the split shrinks to, if the proposals hold
Inside `cambium`, the only domain code left is projection_table's frozen form (already gated), persona_picker (gated) and highlight (gated). The folder move is done (`host/crates/views/`).

## 4. Importers (2026-12-07, from sibling Cargo.toml files at HEAD)

| Crate | turnstone | woodshed | knot-editor | cleromancy | isocosm | distillery | merelyllc.com |
|---|---|---|---|---|---|---|---|
| cambium | x | x | x | x | x | x | x |
| cambium-desktop | x | x | x | x | x | x | |
| cambium-rootstock | x | x | x | | x | | |
| cambium-web | x | x | | | | | |
| cambium-a11y, cambium-winit | x | | | | | | |
| meristem (direct) | | | | x | | | |
| sprigging | x | x | x | x | x | | x |
| backstep | x | | x | | | | x |
| workbench | x | x | x | x | x | | x |
| mandrake | x | x | x | x | x | | |
| scenograph | x | x | x | x | | x | x |
| scenomise | x | x | x | x | x | x | x |
| surface-api (as mere-surface-api) | x | x | x | x | | x | x |
| mere-view | x | | x | x | | | |
| mere-overmap | x | | x | x | | | |
| sheet-leaf | x | | | | | | |
| graphshell-dramatis-pane | x | | | | | | |

In the host tree: mere-panel and mere-resident use mere-view and mere-overmap; cambium, cambium-a11y, settings-wit and pelt desktop use surface-api.

Domain-bound cambium items used outside graphshell (from `cambium::<name>` paths; braced `use` lists not counted): persona_picker (woodshed), scope_navigation (woodshed, knot), opened_link_swatch (woodshed, knot), graph_canvas (woodshed), graph_atlas_swatch (isocosm). Modules are private and re-exported at the crate root, so a per-module importer list would mean mapping each symbol to its module; not done.

Siblings that name `mere-surface-api` by git (turnstone, woodshed, knot-editor, cleromancy, distillery, merelyllc.com) keep building unchanged: `host/crates/system/mere-surface-api` is a re-export of `surface-api` under the old name, and both patch tables point the old name at it. Each can move to `surface-api` at its own pace; delete the re-export once none names the old one. Registry users are a separate question: `mere-surface-api` 0.2.0 is on crates.io and `surface-api` is not published. The folder move breaks nothing for git dependents, since Cargo finds git crates by name.

## 5. Done-condition for the catalog
Every crate and module above has a class, each crate's importers are listed (section 4), and the proposals in section 3 are accepted or overruled. Importers are kept per crate, not per module: cambium's modules are private and reach users through crate-root re-exports, so a per-module list would track symbols rather than modules.
