# Control tokens and theme measures

**Written 2026-12-10** with the first slice (graphshell `21f7f83f`). Covers the
shell, title bar and workspace stylesheets. Other sheets are listed under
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
   `--titlebar-*` or `--scope-field-*`, that variable still sets the token.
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

`cambium::CONTROL_TOKENS` holds every token: name, sheet, kind (colour,
length, number, font family), old variables, and default. The source is
`host/crates/cambium/cambium/src/control_tokens/table.rs`, one line per token:

```text
Shell Length "shell-control-min-height" ["--shell-control-size"] => "var(--tabard-control-2, 28px)";
```

`ControlToken::property()` gives the custom property name, `unset_value()` the
old-variable and theme chain, `reference()` the full `var(...)`. Settings rows
and a DTCG export are meant to be generated from this list; neither exists yet.

## The rule, and where it is enforced

A control stylesheet names control tokens only. `cambium`'s build script
(`build.rs`, sharing `src/control_tokens/model.rs` with the crate) fails the
build when one of the three sheets holds:

- a raw colour (`#rrggbb`, `rgb()`, `hsl()`, `oklch()` and the like);
- a raw length in `font-size`, `padding`, `gap`, `min-height` or
  `border-radius`;
- a `--tabard-*` value or a read of an old variable;
- a `--cambium-*` reference that is not in the table, that carries its own
  fallback, or a table entry no sheet uses;
- a declaration that sets a `--cambium-*` token (controls never set their own
  tokens).

Allowed on purpose: declaring an old variable as an alias other sheets still
read (the `--workspace-*` block in `instrument.css`); corner radii of drawn
marks (icon parts, checkbox, toggle, radio); and `width`, `height`, `margin`
and positions, which are not checked yet.

The script then writes the expanded sheets to `OUT_DIR`, and `SHELL_CSS`,
`TITLE_BAR_CSS` and `INSTRUMENT_CSS` include those.

## Adding or changing a token

1. Use `var(--cambium-<control>-<part>)` in the sheet, with no fallback.
2. Add its line to `table.rs`, in stylesheet order. Give a theme value with a
   literal fallback as the default, and list an old variable only if hosts
   already set one.
3. Build. The check reports anything that breaks the rule.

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

- `cambium` unit tests in `control_tokens.rs`: the published sheets equal the
  expanded sources, the rule refuses each thing it names, overrides refuse
  injection.
- `cambium-desktop` `tests/control_tokens.rs`, through real layout: the
  density seed changes the title bar, shell control and workspace button
  heights; with no theme sheet they keep 36 px and 28 px; an old variable
  beats the theme and an override beats both.
- `tabard` `measures` tests: old theme files read as regular, each seed moves
  only its own scales.

## Not covered yet

- Measures are not stored in `Theme` or `ThemeChoice` and no host publishes
  them.
- No settings rows are generated from the token list. `surface-api` setting
  values have no colour or length kind.
- Control tokens are not in the DTCG export.
- Controls whose styles live in Rust strings, `component_catalog.css`
  (`--catalog-*`), `mere-panel`'s `panel.css`, and Turnstone's `--gs-*`
  variables.
- The motion scale has no reader in the three sheets.
- `table.rs` and the rewritten sheets were produced once by a script that is
  not in the repository; from here they are edited by hand.
