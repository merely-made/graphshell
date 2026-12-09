# Genet compatibility

**Revised 2026-12-08 against graphshell host code:** added the current boundary
(branch-tracked Genet, untracked lock, current package names and versions),
kept the standing contracts, and moved the dated qualification records and the
two historical tables to the
[receipts file](../../archive_docs/receipts/genet-compatibility_receipts.md).

Cambium consumes Genet through published DOM, style, layout, paint, input and
accessibility interfaces. Genet's engine-side Livery and Scripted document
runtime remains in `genet-documents`. The application-facing reader and smolweb
lanes left for Inker on 2026-11-07 (engine split plan, P1) and reach this
workspace as `mere-lanes` from `inker.git` (`host/Cargo.toml`).

**Corrected 2026-10-06:** `cambium-nematic` folded into `cambium` as feature
`nematic` on 2026-09-25, and that feature and its views were removed on
2026-10-06 under ruling S66 of the Mere stack seams plan (the
smolweb fidelity plan (`mere/design_docs/archive_docs/2026-10-28/2026-07-01_smolweb_fidelity_plan.md`)
WS4, R0): smolweb renders through `mere-document-lanes` only (now `mere-lanes`, in
Inker). The published
`cambium-nematic` 0.3.1 stays on crates.io; its row is in the historical table
in the receipts file.

## Current boundary (2026-12-08)

Read from `host/Cargo.toml` and the member manifests on this date.

- **Home.** The Cambium family is a set of members of Graphshell's `host/`
  workspace, under `host/crates/cambium`. It moved here from Mere on 2026-11-11
  (engine split D107, D110, D111) and had been in Mere since 2026-09-03.
- **Genet source.** Every Genet row in `[workspace.dependencies]` is
  `{ git = "https://github.com/merely-made/genet.git", branch = "main" }`,
  with a lower-bound version where the crate has one. No manifest names a Genet
  revision. `Cargo.lock` is untracked across the family (D139, 2026-11-12,
  `Code/AGENTS.md`), so a build resolves Genet's pushed `main`. What a commit
  resolved is in its git note (`house resolved show <commit>`).
- **One source per family.** The dated records enforce this by revision. It
  now holds by source: every Genet row names the same repository and branch,
  and so does every Netrender row. Two sources for one crate split its types.
- **Parley.** The `parley` key is package `genet-parley`, taken from
  `genet.git`. There is no `[patch.crates-io]` row for parley or fontique; the
  manifest notes that such a row would match no package and fail resolution.
- **Netrender.** `netrender`, `paint_list_api` and `paint_list_render` come
  from `netrender.git` `main`. `[patch.crates-io]` points `netrender` and
  `netrender_device` at the same source so `cue-netrender` shares their types.
  `vello` is `netrender-vello` `>=0.11.1` from crates.io. `wgpu` is `30.0.2`.
- **Errand.** `errand` is `0.4.0` from `errand.git`. It is not a workspace
  member here.
- **Turnstone's web host.** `turnstone/ports/graphshell/web/Cargo.toml` is a
  separate workspace that names Genet and Netrender on its own rows, also at
  `branch = "main"`.

The Cambium stack as the manifests state it:

| Directory under `host/crates/cambium` | Package | Version | Publishable |
| --- | --- | --- | --- |
| `meristem` | `meristem` | 0.3.0 | yes |
| `sprigging` | `sprigging` | 0.4.0 | yes |
| `cambium` | `cambium` | 0.7.0 | yes |
| `cambium-winit` | `cambium-winit` | 0.4.0 | yes |
| `cambium-winit-a11y` | `cambium-a11y` | 0.3.0 | yes |
| `cambium-rootstock` | `cambium-rootstock` | 0.1.0 | yes |
| `cambium-genet-winit-host` | `cambium-desktop` | 0.1.0 | yes |
| `cambium-genet-web-host` | `cambium-web` | 0.1.0 | no |
| `mandrake` (was `mesquite` until 2026-11) | `mandrake` | 0.1.0 | yes |
| `workbench` | `workbench` | 0.2.0 | yes |

Registry state is owned by the
[Cambium publish plan](../../graphshell_docs/implementation_strategy/2026-11-05_cambium_publish_plan.md),
which records the desktop chain as published on 2026-11-20 and 2026-11-21. The
older claim that the accessibility host can never publish is superseded:
`cambium-a11y` is publishable and that plan records it at 0.3.0.

Genet packages each crate names in its own manifest:

| Crate | Genet packages |
| --- | --- |
| `cambium` | `genet-scripted-dom`, `genet-events`, `genet-text`, `layout-dom-api` |
| `cambium-rootstock` | `genet-scripted-dom`, `genet-livery`, `genet-render`, `genet-presenter`, `genet-document-resources`, `document-session-api`, `layout-dom-api` |
| `cambium-desktop` | `genet-scripted-dom`, `genet-presenter`, `genet-winit`, `genet-parley`, `taproot`, `layout-dom-api` |
| `cambium-web` | `genet-scripted-dom`, `genet-presenter`, `document-session-api`, `layout-dom-api` |
| `cambium-a11y` | `genet-scripted-dom`, `genet-documents`, `genet-render`, `genet-winit`, `document-session-api`, `layout-dom-api` |
| `mandrake` | `genet-scripted-dom`, `taproot` |
| `meristem`, `sprigging`, `workbench`, `cambium-winit` | none |

`cambium` depends on `genet-events` by git only (the changelog records it as
unpublished at 0.0.0), so the changelog's note that `cambium` cannot publish
again until that crate does is the open registry constraint on this boundary.

## Engine mechanisms and host defaults (2026-10-20)

Genet is independently usable, with explicit host presets and adapters.
`genet-livery::StyleSet::cambium` selects the built-in `CAMBIUM_UA_DEFAULTS`
stylesheet for Cambium's bounded structural lane. `StyleSet::parse` and
`parse_resolved` accept a caller-supplied UA stylesheet. A Cambium preset inside
the integration layer does not make that preset mandatory for all embedders.

The winit wheel helpers declare their line/pixel units, direction and display
scale handling. External texture intake maps generic DOM node identities to
opaque renderer keys. These interfaces can be reused by other hosts, which
must still honor those contracts. Their availability does not establish an
adapter for every host policy or rendering backend.

Source homes in Genet are
`genet/components/genet-livery/src/style.rs`,
`genet/components/genet-livery/src/lib.rs`,
`genet/components/genet-livery/src/paint.rs` and
`genet/components/genet-winit-host/src/lib.rs`. Cambium's actual native
device/event-loop choices are documented in
[the architecture note](2026-09-03_cambium_architecture.md#shared-gpu-and-event-loop-ownership-2026-10-20).

## Text fields (Forms ownership, 2026-10-07)

Native HTML inputs and textareas now keep live values in Genet's form-control
arena. Cambium's `TextInput` owns app editing and paints highlighted committed
runs, IME preedit, ghosts and carets as children. Those fields therefore use
ordinary `div` elements with `role=textbox`, rather than native HTML form tags.
Multiline fields carry `aria-multiline=true`; public field view APIs stay the
same. Existing field CSS, caret lookup and semantic tests follow the app marker.
Known visible labels are attached explicitly to the textbox, since a `div`
cannot inherit a native input's wrapping-label association.

`data-cambium-text-value` carries only `TextInput::text()`. Rootstock's existing
neutral `document_projection` and the native AccessKit adapter read that
Cambium-owned marker on explicit textboxes. They preserve node identity, labels,
geometry, focus and actions while exposing committed value and multiline/editable
state. Preedit, ghost and caret children remain in drawing and are excluded from
the accessible value. Genet receives no Cambium marker contract. Text-valued
accessibility SetValue routing remains a separate existing gap.

Checked 2026-12-08: the `role="textbox"` `div`, `aria-multiline` and the
`data-cambium-text-value` marker are in `cambium/src/controls/field.rs`, and
Rootstock reads the marker in `cambium-rootstock/src/document_projection.rs`.
A single-line field without a CSS width takes a substitute intrinsic width,
`contain-intrinsic-size: var(--cambium-field-intrinsic-width, 10em) 1.2em`
(`SINGLE_LINE_FIELD_STYLE`); a host overrides the variable or sets a width.
The SetValue gap is unverified 2026-12-08.

Ruling F6 of Genet's Forms plan
(`genet/design_docs/2026-10-07_forms_value_validation_submission_plan.md`)
makes an app textbox an accessible leaf: the neutral and native projections
prune its decorative descendants and the browser mirror takes the neutral
topology, while the drawing DOM keeps them. Qualified 2026-10-08; the run
records are in the receipts file.

## Accessible names and selectors

Rootstock supplies rendered `::before` and `::after` text to Genet's
accessible-name computation for both the document projection and the native
AccessKit tree (`generated_text` in
`cambium-rootstock/src/document_projection.rs`). Genet owns generated text and
counter evaluation; Cambium consumes the result.

Mandrake's click lane matches roles and names against the host's semantic
projection (`AppCtx::semantic_projection`, matched with Taproot's lookup
functions in `mandrake/src/clicks.rs`). Class, text and attribute selectors
keep their DOM meaning. Human assistive-technology acceptance is a separate
claim from any of these automated checks.

## Inline scroll bounds

Rootstock consumes `LiveryLayout::inline_scroll_bounds`: the container's
own line bounds, every retained fragment for a descendant, and line bounds
owned by unclipped descendants all contribute in layout coordinates. The
existing end padding/border arithmetic is preserved. A descendant's border
fragments contribute before its clipping boundary; its lines and deeper
descendants do not escape that boundary. The existing non-visible overflow
predicate is shared with `content_clip`, without mixing its painted rectangle
coordinates into this layout-space calculation.

The consumer is `element_scroll_range` in
`cambium-rootstock/src/owned_layout/scrolling.rs`. Adopted 2026-09-28 with Genet
`7a60ad79`; the controls are in the receipts file.

## Custom-leaf protocol

Cambium emits Genet's neutral `<custom-leaf>` element and related attribute
vocabulary. `<chisel-leaf>` is still read as an alias: Rootstock's layout owner
treats both local names as leaves (`cambium-rootstock/src/owned_layout.rs`), and
`cambium` keeps a `chisel_leaf` tag function (`cambium/src/tags.rs`). Genet's
own acceptance of the alias is unverified 2026-12-08.

## Direction rule

Cambium may depend on Genet seam crates. Genet engine crates must remain free
of Cambium, Meristem, and Sprigging dependencies. Reference applications such as
Pelt may depend on all three.

## History

The 2026-07-22 seam table, the 2026-08-20 source-versus-registry table and the
dated adoption and qualification records from 2026-09-13 to 2026-10-08 are in
the [receipts file](../../archive_docs/receipts/genet-compatibility_receipts.md).
They describe revision-pinned, locked builds in Mere and are kept as recorded.
