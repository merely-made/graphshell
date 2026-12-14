# Control tokens and theme measures

**Written 2026-12-10** with the first slice (graphshell `21f7f83f`); revised the
same day when the model moved to the `control-tokens` crate. Covers the shell,
title bar and workspace stylesheets. Other sheets are listed under
"Not covered yet".

A control token is one named value for one thing a control paints or measures:
`--cambium-<control>-<part>`, for example `--cambium-shell-popup-background` or
`--cambium-title-bar-min-height`. The goal is that every such value can be set
by a person, and that a theme moves all of them at once.

## Three layers

A value is taken from the first layer that sets it.

1. **Override.** An app or a person sets the control token on any ancestor of
   the control. `cambium::control_token_overrides(selector, pairs)` writes the
   rule and refuses names outside the table and values that are not a single
   CSS value.
2. **Old variable.** Where a sheet already read `--shell-*`, `--workspace-*`,
   `--titlebar-*`, `--scope-field-*`, `--menu-*` or `--syntax-*`, that variable still sets the token.
   Hosts written before control tokens keep working unchanged.
3. **Theme value.** The token's default is a Tabard value: a colour
   (`--tabard-color-*`), a font (`--tabard-font-*`) or a measure
   (`--tabard-space-*`, `--tabard-radius-*`, `--tabard-control-*`). If the host
   publishes no theme sheet, the literal the sheet used before 2026-12-10
   applies, so an unthemed host looks as it did.

In CSS terms a stylesheet line such as

```css
.shell-control { min-height: var(--cambium-shell-control-min-height); }
```

is published as

```css
.shell-control { min-height: var(--cambium-shell-control-min-height,
    var(--shell-control-size, var(--tabard-control-2, 28px))); }
```

## The token list is data

The `control-tokens` crate (`host/crates/cambium/control-tokens`, `std` only)
holds the model: `ControlToken` (name, kind, old variables, default) and
`ControlSheet` (a stylesheet file, the prefix its tokens carry, its tokens).
Any crate that owns stylesheets can declare sheets and use it.

Cambium's sheets are `cambium::CONTROL_SHEETS`, declared under
`host/crates/cambium/cambium/src/control_sheets/`: `sheets.rs` lists them, and
each sheet has its own table file (`shell.rs`, `title_bar.rs`, `workspace.rs`, `command_menu_bar.rs`,
`status_bar.rs`, `backdrop_scene.rs`, `frisket.rs`, `graph_canvas.rs`,
`projection_table.rs`, `highlight.rs`, `controls.rs`),
one line per token:

```text
Length "shell-control-min-height" ["--shell-control-size"] => "var(--tabard-control-2, 28px)";
```

`ControlSheet::property(token)` gives the custom property name,
`ControlToken::unset_value()` the old-variable and theme chain,
`ControlSheet::reference(token)` the full `var(...)`. `cambium::control_token`
finds a token across sheets. Settings rows and a DTCG export are meant to be
generated from these tables; neither exists yet.

## Prefixes

A token carries its owner's prefix. Cambium's controls use `--cambium-`. A
sheet owned by an app or a port uses that owner's name, for example
`--turnstone-<control>-<part>`. The prefix is a field of the sheet.

Owners so far: `--cambium-` (Cambium, eleven sheets), `--mere-view-` (mere-view),
`--dramatis-pane-` (the Dramatis pane), `--mere-panel-` (the Mere panel port)
and `--workshop-` (the Tabard workshop port; a prefix may not begin with
`--tabard-`, which is reserved for theme values). Each owner has its own
`src/control_sheets/sheets.rs`, a `build.rs` that calls
`control_tokens::build_sheets`, and, for libraries, a public `control_sheets`
module with `CONTROL_SHEETS`.

## Measured selectors

Some spacing is arithmetic, not style: mere-view's Rust code computes card,
container and popover heights from the same paddings and gaps its sheet
declares. A token there would let an override break the layout. A sheet lists
such selectors in `measured_selectors`; padding, gap and minimum height stay
raw under them. Font sizes and corner radii are still tokens.

## The rule, and where it is enforced

A control stylesheet names its own control tokens only. A crate's build script
calls `control_tokens::build_sheets(src, out, sheets)`, which fails the build
when a sheet holds:

- a raw colour (`#rrggbb`, `rgb()`, `hsl()`, `oklch()` and the like);
- a raw length in `font-size`, `padding`, `gap`, `min-height` or
  `border-radius`;
- a `--tabard-*` value or a read of one of the sheet's old variable families;
- a token reference that is not in the sheet's table, that carries its own
  fallback, or a table entry the sheet does not use;
- a declaration that sets one of the sheet's tokens (controls never set their
  own tokens).

Allowed on purpose: declaring an old variable as an alias other sheets still
read (the `--workspace-*` block in `instrument.css`); corner radii under the
sheet's drawn-mark selectors (icon parts, checkbox, toggle, radio); and
`width`, `height`, `margin` and positions, which are not checked yet.

`build_sheets` then writes the expanded sheets to `OUT_DIR`, and `SHELL_CSS`,
`TITLE_BAR_CSS` and `INSTRUMENT_CSS` include those.

## Adding or changing a token

1. Use `var(--cambium-<control>-<part>)` in the sheet, with no fallback.
2. Add its line to the sheet's table file, in stylesheet order. Give a theme value with a
   literal fallback as the default, and list an old variable only if hosts
   already set one.
3. Build, then run Cambium's `control_sheets::tests`. The tests check names
   across tables and compare each declared sheet with its expanded CSS.
   The tables define the inventory; there is no separate token count to update.

To bring a new stylesheet under the rule: move its CSS into a `.css` file under
the crate's `src/`, add a table file and a `ControlSheet` constant, list it in
the crate's sheet list, and include the expanded file from `OUT_DIR`. In Cambium,
pair the source and its published CSS in `published_sheets_are_the_expanded_sources`.
Other crates also need `control-tokens` as a dependency and build
dependency, and a `build.rs` that calls `build_sheets`.

Names are plain: the control as its users call it, then the part (`text`,
`background`, `border`, `radius`, `padding`, `gap`, `font-size`, `min-height`).
A state goes before the part (`shell-control-pressed-background`).

## Theme measures

`tabard::measures::Measures` holds three seeds and derives four scales:

| Seed | Values | Publishes |
| --- | --- | --- |
| `density` | compact, regular, roomy | `--tabard-space-1` to `-7`, `--tabard-control-1` to `-3` |
| `roundness` | square, regular, round | `--tabard-radius-1` to `-4` |
| `motion` | full, reduced, none | `--tabard-motion-1`, `-2` |

Regular density is space 2, 4, 6, 8, 12, 16, 24 px and control heights 20, 28,
36 px. Regular roundness is 2, 4, 6, 8 px. `Measures::css_custom_properties()`
emits a `:root` sheet; a host appends it to its theme sheet. Font sizes stay
with `Typography`.

A token's default names the nearest step to the old literal, so a host that
starts publishing measures sees small shifts (3 px padding becomes 4 px at
regular density). A host that does not publish them sees none.

## Evidence

- `control-tokens` unit tests: the rule refuses each thing it names, overrides
  refuse injection, the build step writes the expanded sheet.
- `cambium` unit tests in `control_sheets.rs`: the published sheets equal the
  expanded sources and token names are unique across sheets.
- `cambium-desktop` `tests/control_tokens.rs`, through real layout: the
  density seed changes the title bar, shell control and workspace button
  heights; with no theme sheet they keep 36 px and 28 px; an old variable
  beats the theme and an override beats both.
- `tabard` `measures` tests: old theme files read as regular, each seed moves
  only its own scales.

## Not covered yet

- No settings page sets a person's measures yet. `Theme::measures` and
  `ThemeChoice::measures` store them and every theme stylesheet publishes
  them; the workshop preview's token set does not carry them.
- No settings rows are generated from the token list. `surface-api` setting
  values have no colour or length kind.
- Control tokens are not in the DTCG export.
- Turnstone's own sheets. Buttons have no Cambium class yet, so
  `CONTROLS_CSS` has no button tokens; the catalog styles its own.
- The motion scale has no reader in any sheet.
- `highlighted_code` still sets `--syntax-<role>` inline from the palette it
  derives, so its colours do not follow the theme sheet. Other users of
  `SYNTAX_HIGHLIGHT_CSS` follow `--tabard-syntax-<role>` when they set nothing.
- Layout-only sheets (`POPOVER_CSS`, `RESIZE_HANDLE_CSS`, `FOLD_ROWS_CSS`,
  `WORKSPACE_CSS`) hold no colour, font or spacing and are not control sheets.
- The graph swatch's translucent greys and the menu shadow default to their
  old literals; no Tabard value fits them yet.
- The table files and the rewritten sheets were produced once by a script that is
  not in the repository; from here they are edited by hand.

## Setting kinds for tokens

The settings contract (`mere-surface-api` 0.3.0, mirrored in the `settings`
interface of `mere:script`) carries what a token row needs:

- `SettingValue::Color` is an sRGB colour, eight bits a channel with alpha.
  Its text form is `#rrggbb` or `#rrggbbaa`.
- `SettingValue::Length` is a finite number with a unit: `px`, `rem`, `em`
  or `%`.
- `SettingValue::Unset` means the setting holds no value of its own and
  follows what sits beneath it. Written, it clears the setting. A provider
  that cannot clear a setting refuses it as an invalid value.
- `SettingControl::Color` and `SettingControl::Length { min, max, step,
  units }` edit those values. `SettingControl::admits` says whether a value
  fits a control.

Cambium's rows edit both as text. Empty text is `Unset`. Not done yet: rows
built from the token tables, and a wide-gamut colour form (Tinct works in
OKLCH; the contract carries sRGB).

## Sizes and the scale

A token default may name a scale step (`--tabard-space-N`, `-radius-N`,
`-control-N`) only when that step, at regular density, equals the value the
sheet had written. Otherwise the default is the written literal, and the
size does not follow density. Converting a sheet must not move the default
look; changing a size is its own decision, made where someone can see it.

On 2026-12-12 the tables broke this: 115 of 267 size defaults had been
mapped to the nearest step and differed from the written value by 1 to 10
px. They were restored. Font-size defaults that name a Tabard font role
have not been checked the same way.

## Settings rows from the tables

`cambium::control_token_settings` turns a token table into settings rows, so
what a person can change is listed once.

- One row per token. Its id is `token.` plus the custom property without the
  leading dashes (`token.cambium-shell-popup-radius`). Rows for one sheet sit
  under one settings reference, `<base>/tokens/<owner>/<sheet>`.
- The control follows the token: a colour control for a colour, a length
  control for a token whose default ends in a single length, a text field for
  everything else. A stored value the typed control cannot show (a colour
  written as `oklch(...)`) is shown as text; a row never reads as unset when
  it is set.
- Unset, or empty text, clears the token, and the theme applies again.
- `ControlTokenOverrides` is the override layer as data: custom property to
  CSS value. The owner stores it as `property: value` lines and appends
  `css(":root")` after its sheets. Tokens of owners that are not loaded
  survive a load and save.

Pelt is the first owner to use it (`ports/pelt/desktop/appearance_tokens.rs`).
Each Cambium sheet is a settings reference under `pelt/appearance/tokens/`,
served by `AppearanceSettingsProvider`. What is set is kept beside the
appearance choice as `control-tokens.txt` and appended to the chrome
stylesheet after the theme. A file with a line that is not an override is
refused and left untouched, and Pelt runs with no overrides.

Pelt now has a surface for these rows: the appearance drawer has a Controls
button that opens a section with the control sheets (one selected at a time),
a search box (label or id, any case), a Changed only switch, and the rows of
the selected sheet as text fields. An empty field clears the token so it
follows the theme; text the row does not admit is refused with a message in
the status line and the old value stays. At most 40 rows are built, with a
line saying how many matched. A write goes through the provider, is saved to
`control-tokens.txt`, and is in the chrome stylesheet at once, with or
without a theme library. The fields are drawn the way the address bar is
(the drawer has no native text input), not with Cambium's row widgets, so
they share the rows and the typed-text rules but not the widget code.

Not done: the fields apply on Enter only (no blur-apply, no colour or
length pickers, no caret movement); other owners' sheets (mere-view, the
Dramatis pane, the Mere panel) are not offered; rows are a flat list per
sheet, so grouping by control would still help.
