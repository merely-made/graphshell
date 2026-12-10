# Cambium

Cambium is a Genet-native reactive GUI toolkit. It combines Meristem's
reactive view core with a Genet DOM backend and Sprigging custom leaves.

This repository was extracted from Genet's former Serval tree. Its public
backend vocabulary is now the `Genet*` family. Deprecated `Serval*` aliases
remain for source compatibility during consumer migration.

## Crates

- `meristem`: renderer-independent reactive diff and message core
- `cambium`: Genet backend, application runner, controls, and composition
- `cambium-desktop`: native lifecycle, reusable scene producers,
  caption controls and a windowless acceptance harness
- `cambium-winit`: winit keyboard translation for Cambium applications
- `sprigging`: engine-neutral custom leaves and arrangement geometry
- `mandrake`: the scenario lane over a document host — scenario ticking,
  captures, pixel checks, cost accounting and one JSON receipt

Every crate is MPL-2.0 (see the repository `LICENSE`). Meristem (from
`xilem_core`) and the Cambium files ported or adapted from `xilem_web` keep the
Xilem Authors' Apache-2.0 notice in each derived file.

See the architecture doc (`graphshell/design_docs/cambium_docs/technical_architecture/2026-09-03_cambium_architecture.md`)
for the ownership rule and
the Xilem provenance ledger (`graphshell/design_docs/cambium_docs/technical_architecture/upstream-xilem.md`)
for provenance. Licenses are recorded in the repository
[LICENSES.md](../../LICENSES.md), and the claimed package names in
the namespace-claims doc (`graphshell/design_docs/cambium_docs/technical_architecture/namespace-claims.md`).
Standalone and sibling-checkout development are described in
the local Genet development doc (`graphshell/design_docs/cambium_docs/testing/local-genet-development.md`).

## Shared appearance and title bars

`tabard` owns theme definitions, modes, derivation and interchange;
[`tabard-workshop`](../../ports/tabard/workshop) provides their retained
authoring surface, beside its desktop host since 2026-10-26 because its
specimens render real documents through the document stack. Tinct supplies
color math and Illume supplies syntax roles. Hosts keep application appearance
selection, document appearance precedence and authored-file destinations.

Cambium's `title_bar(ornament, title, actions, captions)` supplies four view
slots and `TITLE_BAR_CSS`. Mount that sheet, then override its CSS variables
or slot styles for the application's ornament. The title and ornament reserve
the native title-bar inset and form a drag region; interactive content belongs
in actions or captions, which exclude dragging. There is no second theme model.

Every colour, font and size in the shell, title bar, workspace, menu bar,
status bar, backdrop scene, frisket, graph swatch and projection table sheets
is a control token, `--cambium-<control>-<part>`, listed as
data in `cambium::CONTROL_SHEETS`. Set a token on any ancestor to override it
(`control_token_overrides` writes the rule). Unset, it follows the older
`--shell-*`, `--workspace-*`, `--titlebar-*` or `--scope-field-*` variable if a
host sets one, then the Tabard theme value, then the literal used before
tokens. The build refuses raw colours and sizes in those sheets. See the
control tokens doc (`graphshell/design_docs/cambium_docs/technical_architecture/control-tokens.md`).

Desktop products use `platform_window_frame()` for a themed row on Windows, Linux
and macOS. An independent event loop can use `frame_window_attributes(frame)`
to open a matching native window. For a native app frame, pass `platform_caption_controls(&commands, &labels)`
from `cambium-desktop` as the caption slot. macOS keeps its native
traffic lights; other platforms receive Minimize, Maximize and Close buttons.
Use `WindowFrame::App`, and set `HostOptions.maximize_control_label` to
`labels.maximize` so Windows Snap can find a localized Maximize control. Hosts
using `WindowFrame::Host` or embedding a panel should supply an empty caption
slot. Existing host behavior owns dragging, resize, double-click, the system
menu and close policy. The component composes their view; it does not implement
a second native window controller.

`SceneProducer<T>` adapts application scene/revision/accessibility callbacks to
the existing renderer and device. A view closure can capture native commands
without adding them to portable app state. `Harness::with_command_init` tests
that initialization against the host's actual command queue.

## Component acceptance surface

The executable component catalog covers Cambium's controls, hover routing,
editors, action list, overlay menu, virtualized grid, and Sprigging glyph
leaves. Run it with:

```sh
cargo run -p cambium --example component_catalog --all-features
```

The same assertions run in CI as an example test. See
the component-catalog doc (`graphshell/design_docs/cambium_docs/technical_architecture/component-catalog.md`)
for the coverage rule.

## License

MPL-2.0 (see the repository `LICENSE`). `meristem` and the `xilem_web`-derived
files of `cambium` (listed in the
Xilem ledger (`graphshell/design_docs/cambium_docs/technical_architecture/upstream-xilem.md`))
retain the Xilem Authors' Apache-2.0 notice as derivatives; see the repository
[`LICENSES.md`](../../LICENSES.md).
