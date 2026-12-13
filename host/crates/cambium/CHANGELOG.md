# Changelog

## Unreleased

- A surface can publish a search (Turnstone synthesis plan D56: a pane publishes
  a search and the Omnibar reads it). `RetainedSurfaceSession` gains
  `published_search`, `search` and `activate_search_row`, all with provided
  defaults (no search; both calls refused), so this is additive to v1. The owner
  stamps what it publishes with a `revision` (`SurfaceSearch`,
  `SurfaceSearchRows`), the follower echoes it (`SurfaceSearchQuery`,
  `SurfaceSearchActivation`), and `admit` refuses a stale one with
  `STALE_SEARCH`. `ContainedSession` forwards the three calls and retires the
  session on a panic. The `ContainedSession` trait impl moved to
  `surface/contained.rs` to keep `surface.rs` under the line limit; no public
  path changed.
- Pelt's appearance drawer has a Controls section over the control token
  rows: pick a sheet, search by label or id, show changed rows only, and type
  a value into a row. Enter applies and saves it; empty text clears the token
  so it follows the theme; text the row does not admit is refused and nothing
  changes. At most 40 rows of one sheet are shown at a time.
- Settings rows come from the control token tables
  (`cambium::control_token_settings`). `token_setting_specs` gives one row
  per token of a sheet: a colour control for a colour, a length control for
  a single length, a text field for the rest (numbers, font stacks, shadows,
  paddings of several lengths). `apply_token_setting` takes a row's write,
  and `ControlTokenOverrides` holds what was set, writes it as one CSS rule
  to append after the sheets, and round-trips as `property: value` lines. An
  unset row follows the theme. Any owner's sheets work, not only Cambium's.
- Sizes that were never on Tabard's spacing scale keep their written values.
  The control token tables had mapped every padding, gap, radius and control
  height to the nearest scale step, and 115 of 267 did not equal the value
  the sheet had before (the activity rail control went from 46 to 36 px, the
  title bar gap from 10 to 12). Those defaults are the written literal again
  and do not follow density; the 152 that sit on the scale still do.
- Settings rows edit colours and lengths. `setting_row` and
  `setting_row_managed` show a text field for `SettingControl::Color`
  (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`) and `SettingControl::Length` (a
  number and a unit; a bare number takes the control's first unit). Empty
  text is `SettingValue::Unset`, shown with the hint "Follows the theme".
  Text the control does not admit is never recorded or applied: the row
  keeps the value it had. Needs `mere-surface-api` 0.3.0.
- Add control tokens (`cambium::control_sheets`, over the new `control-tokens`
  crate, which holds the model, the rule and the build step so any crate can
  check its own sheets). `SHELL_CSS`, `TITLE_BAR_CSS`,
  `INSTRUMENT_CSS`, `COMMAND_MENU_BAR_CSS`, `STATUS_BAR_CSS`,
  `BACKDROP_SCENE_CSS`, `FRISKET_CSS`, `GRAPH_CANVAS_SWATCH_CSS` and
  `PROJECTION_TABLE_CSS` and `SYNTAX_HIGHLIGHT_CSS` now read one `--cambium-<control>-<part>` property for
  each colour, font and size they use (408 tokens, listed as data in
  `CONTROL_SHEETS`, one table per sheet). An unset token falls back to the older `--shell-*`,
  `--workspace-*`, `--titlebar-*`, `--scope-field-*`, `--menu-*` or `--syntax-*` variable where one
  existed, then to a Tabard theme value, then to the literal the sheet used
  before, so a host that sets nothing new looks the same. Two visible
  changes: shell, menu and frisket surfaces that used fixed colours now follow
  `--tabard-color-*` when a host publishes them, and sizes follow Tabard's
  measure scales (`--tabard-space-*`, `-radius-*`, `-control-*`) when a host
  publishes those. The build script refuses a raw colour, a raw length in a
  sized property, a theme value or a legacy variable in those sheets. `POPOVER_CSS`,
  `RESIZE_HANDLE_CSS`, `FOLD_ROWS_CSS` and `WORKSPACE_CSS` hold layout only
  and stay as they were.
  `control_token_overrides` writes the override rule for an app or a person.
- Add `CONTROLS_CSS`, a stylesheet for the base widgets (settings rows, text
  fields, lists, choices, sliders, overlays, data grids), promoted from the
  component catalog's private theme: 105 control tokens that default to Tabard
  roles with the catalog's colours as fallbacks. The catalog example loads it
  and keeps only page layout of its own; its `--catalog-*` palette is gone.
- `control-tokens`: `ControlSheet::measured_selectors` names selectors whose
  padding, gap and minimum height the owner's code computes with; those stay
  raw. mere-view, the Dramatis pane, the Mere panel and the Tabard workshop
  declare their own sheets under their own prefixes.
- Add `ReadIdentity` and `read_toolbar_with_identity`: a reading header led by
  the page's mark, title and host (`.read-identity`), ahead of Aa, Find and the
  host's trailing controls. The identity takes the header's free width and
  truncates first; `read_toolbar_with_trailing` is unchanged.
  Its sizes and colours are control tokens (`read-identity-*`).
- Add `InputVector::changed_since`, the dependencies new or changed against a
  previous vector (by source, owner incarnation and domain), and
  `CompositionInputQueue::has_gap`, true once mutation records were dropped or
  a generation was exhausted.
- Add placement queries in `composition`: `container_keys`, `keys_in_container`
  and `hidden_keys` (components under any collapsed container).
- Add `ComponentRouteSnapshot::node`, the component's current DOM node (`None`
  until its element is built), kept current through create, move, reveal and
  replace; `LifecycleEventSink::route(key)` is the lookup. Add
  `GenetAppRunner::prepare_components(sink, keys, purpose)` and
  `PreparationPurpose` (`Move`, `Hide`, `Retire`): for each key with a node it
  commits an active preedit as `prepare_subtree_move` does, returns
  `LifecycleRefusal::ActiveInteraction` if the subtree still has an active
  interaction, and for `Hide` and `Retire` clears focus inside the subtree.
- Narrow `reactive_diagnostics::MAX_CAUSE_EDGES` to crate visibility (no caller
  outside the crate). Add `SettingRowSnapshot::is_unsettled`, true while a row
  is dirty or has a request pending acknowledgement.
- Fix `OnClick` ignoring a change of `.capture()` on rebuild: the listener now
  re-registers in the new phase, as `OnKey` already did.
- Move click, key and focus listeners onto genet's event layer (native event
  dispatch plan, Phase 2). They register in a `genet_events::Registry` under
  `CAMBIUM_OWNER` (owner 1; the script runtime is 0), the runner's click, key
  and focus walks go through `genet_events::dispatch` with the runner as the
  `Invoker`, and the click, key and focus registries in `GenetCtx` are gone:
  `click_handlers_at`, `key_handlers_at`, `focus_handler` and the `Handler` type
  they returned are removed (nothing outside the crate called them). `OnClick`,
  `OnKey`, `.capture()`, `Propagation` and the `register_*` signatures are
  unchanged. One behaviour follows the DOM now: `stop_propagation` ends the walk
  after the current node, so that node's other listeners still run (it used to
  stop at the listener, as `stop_immediate_propagation` does). Added:
  `GenetCtx::with_events`, `events` and `native_owner`;
  `GenetAppRunner::with_events`, `set_foreign_invoker` and `native_owner`;
  `CAMBIUM_OWNER` and `NativeOwner`. A host that shares a registry with a script
  runtime gets both owners' listeners on a node in registration order in one
  walk; a native call that arrives while the runner is mid-walk is queued and
  runs when that walk unwinds. Pointer, hover, wheel, value and file listeners,
  focus traversal and activation stay in Cambium for now. Cambium now depends
  on `genet-events` (git, version 0.0.0, unpublished), so it cannot be
  published until that crate is.
- Remove `stylesheet_at_display_scale`. A native host composes at one layout
  scale, as the rootstock host does: sheets stay in layout pixels, layout runs
  at `physical / scale`, and the scene is rasterized at `scale`, so no host
  rewrites CSS lengths for a dense display.
- Draw the checkbox, toggle and radio indicators in the shell sheet, and give
  hosts what they were copying. Wrong before: the checkbox / toggle element held
  `[x]` / `[ ]` text and the radio put `(o) ` / `( ) ` inside its label's text
  node, so no stylesheet could replace them and hosts showed "( ) Genet" and
  "[ ]Hub room". Now the checkbox / toggle is an empty `control-mark` child inside
  the control, the radio row is a `radio-indicator` span beside a `radio-label`
  span, and `SHELL_CSS` draws all three from `currentColor`. `radio_options` takes
  `RadioOption`s (label, `disabled`, host attributes) with `aria-disabled`,
  arrow / Home / End movement over the enabled options, and a disabled saved
  selection that stays checked; `radio_group` is its label-only door.
  `checkbox_disabled` is an inert checkbox with `aria-disabled`. `status_note` /
  `status_note_labelled` give the `role="status"` note its base class and
  optional accessible name. `disclosure_trigger` is the disclosure button alone
  for hosts that keep the content elsewhere, and `RangeScrubber::with_value_text`
  names the value in words. Still open: the drawn radio dot and checkbox fill
  use `box-shadow` / `visibility`, so a renderer without them shows a solid
  indicator; a toggle has no disabled constructor yet.
- Publish the Cambium chain (Mark, 2026-10-19): `command-menu` 0.1.0 (the name
  is free on crates.io and stays; `alembic` is held by a third party), `mere-surface-api`
  0.1.0, `meristem` 0.2.0, `tinct` 0.2.0, `illume` 0.0.3, `sprigging` 0.2.2 and
  `cambium` 0.4.0. `cambium` takes a minor bump because the `nematic` feature
  removal below is breaking for the published 0.3.3. The published
  `netrender-vello` 0.11.0 sits on `netrender-vello-encoding` and
  `netrender-vello-shaders` 0.11.0, the vello fork's renamed `vello_encoding` and
  `vello_shaders` (library names unchanged), because upstream's 0.11.0 lacks the
  device-pixel curve quality bounds the fork's renderer uses.
- Rename the `edit-history` crate to `backstep` (`crates/cambium/backstep`, lib
  `backstep`; Mark, 2026-10-15). `cambium::History` is unchanged, re-exported
  from the renamed crate; only a direct `edit_history::` import changes, to
  `backstep::`. The crate stays standalone, has no dependencies, and Mark
  cleared it for publishing (`publish = false` is gone; `cargo publish
  --dry-run` passes). Cambium depends on it, so it has to be on crates.io
  before Cambium is.
- Let a graph canvas carry a consumer's node kinds, and split the detail
  popover's panel from its trigger, for widgets that live on graph nodes.
  `GraphCanvasSwatch::with_node_attr(id, name, value)` sets an attribute on
  one node's target (`aria-expanded`, `aria-haspopup`, a `data-*` kind); the
  canvas's own class, label, key and style are never overridden.
  `GraphCanvasSwatch::with_focus_request(id)` hands keyboard focus to one
  node's target when the request first appears, as a closed card or a
  dismissed popover returns it. `detail_popover_panel` renders a
  `detail_popover`'s peek or pinned panel for a trigger the caller already
  renders, such as a canvas node; `detail_popover` is built on it. mere-view's
  overmap tier is the first consumer. Additive.
- Remove the `nematic` feature and its `cambium::nematic` views
  (`gemtext_view`, `gopher_view`, `nex_view`, `feed_view`, `SmolwebTheme`,
  `stylesheet`), with the optional `errand` and `tabard` dependencies only it
  used. No consumer called them; smolweb renders through mere-document-lanes'
  EngineDocument lane (Mere stack seams plan, ruling S66; smolweb fidelity
  plan WS4, R0). Breaking for anyone who enabled the feature.
- Add `fold_projection`, a generic read-only source projection that validates a
  caller-held source-length witness, clips `StyleRange` highlights around
  collapsed regions, and renders `fold-marker` spans named "Folded content".
  It borrows caller-owned source and has no `TextInput` path; live editable
  folding still needs the coordinate map and hidden-input work.
- Freeze the retained surface contract at v1 with `genet-host-api`'s
  descriptor vocabulary. The descriptor keeps identity, label, and
  `accepted_source` (now the admission truth a host asserts against its
  provider registration); the speculative tail (roles, multiplicity,
  placement hint, potential capabilities) is removed and returns additively
  with a real consumer. `RetainedSurfaceSession` keeps all fourteen
  methods. Changes are additive until a v2.
- Add an application scroll request to `cambium-rootstock`:
  `AppCtx::scroll_into_view(node, ScrollAlign)` queues a request that the host
  resolves on its next layout against the node's painted rect. The nearest
  plane that can move (an ancestor that scrolls vertically and has room to,
  otherwise the window viewport) moves by the alignment. Each plane outside
  it, out to the window, then moves only as far as the element needs, so an
  element in a scroller that is itself out of sight comes into view. Every
  plane is clamped to its range. `ScrollAlign::Start` puts the element's top
  at the top of that nearest scrollport, inside the container's border;
  `Nearest` moves only as far as a partly hidden element needs. A moved
  caret is kept in view down the same planes. A node that is gone or does
  not paint is a no-op. Both event sources honour it through `Host::relayout`, and the
  windowless `Harness` in `cambium-genet-winit-host` gains `viewport_scroll`.
  Both crates are unpublished, so no version moves.

## 0.3.3 - 2026-08-09

- Publish the post-0.3.2 workspace state under its own number. The registry
  0.3.2 lacked the additions below, which made the local tree and the
  published crate diverge under one version and failed `cambium-winit`'s
  package verification against the registry.
- Add the shared text-editing primitive and the IME composition surface
  (`CompositionEvent`, `Key::Composition`) that `cambium-winit` 0.3.0
  translates into.
- Move radio-group behavior into Cambium and repair the component-catalog
  receipt gate.
- Canonicalize organization repository URLs.

## Unreleased

- Version `meristem` as 0.2.0 for the public scope cut: remove the unused
  worker, task, environment, and documentation-backend APIs, and keep the
  retained diff and message core.
- Split the Genet/AccessKit accessibility host out of `cambium-winit` into
  the deliberately unpublishable `cambium-winit-a11y` (2026-07-26), leaving
  `cambium-winit` at `cambium` + `winit` only and publishable again. The
  0.3.0 note below ("crates.io publication waits for the standalone
  `genet-layout` package boundary") is superseded by that split.
- Release-record reconciliation (2026-08-09): `cambium` 0.3.3 and
  `cambium-winit` 0.3.0 published the same day, closing the registry gap;
  `meristem` 0.1.1, `sprigging` 0.2.1, and `cambium-nematic` 0.3.1 were
  current at that reconciliation; `cambium-winit` 0.2.0 remains yanked.
  Authority:
  `graphshell/design_docs/cambium_docs/technical_architecture/genet-compatibility.md`.

## 0.3.0 - 2026-07-22

- Add `HoverEvent`, `HoverPhase`, `on_hover`, and runner dispatch seams for
  host-computed Enter, Leave, and Move transitions.
- Expand the component catalog into an executable acceptance surface covering
  controls, editors, action routing, overlays, grid virtualization, semantic
  attributes, keyboard behavior, and Sprigging leaf painting.
- Give data grids explicit grid, row, column-header, and cell semantics, with
  keyboard activation for sortable headers.
- Use the canonical `genet_scripted_dom` Rust crate name throughout Cambium,
  Cambium Nematic, tests, and examples.
- Replace stale Serval-era crate documentation with the current Cambium,
  Meristem, Sprigging, and Genet ownership boundary.
- Add the retained `GraphCanvas` leaf plus Cambium's interactive
  `graph_canvas_swatch`, including focus, data keys, optional expansion, and
  visible node labels.
- Add shared overlay, command-menu, disclosure, summary, detail, sectioned-list,
  split, tab, segmented-control, and reorderable-list surfaces.
- Add `caret_text_field` for DOM-painted carets and forest-DOM projections for
  multiple window roots over one application state.
- Add Cambium Winit scroll policy and the Genet/AccessKit accessibility host.
  The source release is versioned here; crates.io publication waits for the
  standalone `genet-layout` package boundary.

## 0.2.0 - 2026-07-14

- Make `GenetCtx`, `GenetElement`, `GenetAppRunner`, and related `Genet*`
  names canonical. Deprecated `Serval*` aliases remain for migration.
- Make buttons, checkboxes, switches, radio groups, selects, and sliders follow
  standard keyboard and accessibility interaction patterns.
- Add the searchable, keyboard-complete `action_list` component.
- Make normal manifests resolve Genet seams from crates.io so a standalone
  checkout does not require a sibling Genet repository.
- Add CI for formatting, focused Clippy, workspace tests, and package checks.
