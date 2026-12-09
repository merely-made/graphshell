# Architecture

**Revised 2026-12-08 against graphshell host code:** added where the family
lives and its package names, renamed Mesquite to Mandrake, rewrote surface and
fragment lifetime and DOM selector matching to match the code, repaired moved
file links and cross-repository paths, and moved run records to the
[receipts file](../../archive_docs/receipts/2026-09-03_cambium_architecture_receipts.md).

Cambium is an application toolkit over Genet. Meristem produces and reconciles
view structure. Cambium translates that structure into Genet's neutral DOM,
custom-leaf, presentation, and document-engine seams.

## Where the family lives (2026-12-08)

The Cambium family is part of Graphshell's `host/` workspace, under
`host/crates/cambium`. It moved from Mere on 2026-11-11 (engine split D107,
D110, D111). Directory and package names differ in four places:

| Directory | Package |
| --- | --- |
| `cambium-genet-winit-host` | `cambium-desktop` |
| `cambium-genet-web-host` | `cambium-web` |
| `cambium-winit-a11y` | `cambium-a11y` |
| `mandrake` | `mandrake`, named `mesquite` until 2026-11 |

Rootstock is `cambium-rootstock`, the shared host core the native and web
hosts stand on. Versions, the Genet source and registry state are in the
[Genet compatibility note](genet-compatibility.md#current-boundary-2026-12-08).
Sections below keep their original dates; test counts in them are as recorded
then.

**2026-10-09 product direction:** the cross-app design language record (`mere/design_docs/2026-08-23_projection_scenes_and_graph_native_platform.md#9-configurable-visual-and-interaction-language-2026-10-09`)
describes the forme as a field representing recursive workbench regions,
explicit layout editing with drop previews, and configurable HUD placement.
It records consumer intent; the ownership boundaries below stand.

The dependency direction is one-way:

```text
applications -> Cambium -> Genet seams -> rendering and platform

Genet engine crates -X-> Cambium
```

## Ownership

- Meristem owns reactive diffing, messages, view identity, and view sequences.
- Cambium owns application views, controls, composition, and Genet adapters.
- Sprigging owns retained custom-leaf state and arrangement helpers.
- Genet owns DOM, style, layout, paint, input, accessibility, and browser
  behavior.
- Nematic and other document engines own parsing and protocol-faithful lowering.

Genet remains independently usable without Cambium. Sprigging is an extension
of Genet's neutral custom-leaf seam, not a second layout or input engine.
Genet's supplied adapters and defaults still have explicit policies; independent
use does not mean every default is suitable for every host. The
[Genet compatibility note](genet-compatibility.md#engine-mechanisms-and-host-defaults-2026-10-20)
describes the configurable UA stylesheet and input/texture assumptions.

The published seam crates use Genet package names. Cambium's public backend
types use `Genet*` names; deprecated `Serval*` aliases are temporary source
compatibility shims.

## Shared GPU and event-loop ownership (2026-10-20)

The native desktop host supports both standalone operation and embedding in an
existing winit application:

- `run` creates and owns an event loop. Its host boots a render core on first
  use when none has been supplied.
- `run_windows` shares application state and its render core across window
  hosts; each window has its own surface.
- `WinitHost::with_shared_render_core` accepts an existing `Arc<RenderCore>` and
  wake callback. `open` takes the caller's `ActiveEventLoop`; the caller routes
  window events and lifecycle turns. This path reuses the supplied core without
  booting another device. Pelt's appearance editor is a product consumer.

These are supported ownership choices. Separately bootstrapped hosts can own
separate devices; embedding in a shared core is not automatic across an entire
application. Accepting that core and a winit event loop also does not establish
compatibility with every toolkit, render target or GPU context.

Source: [native host](../../../host/crates/cambium/cambium-genet-winit-host/src/lib.rs),
[multi-window host](../../../host/crates/cambium/cambium-genet-winit-host/src/windows.rs),
[shared window state](../../../host/crates/cambium/cambium-rootstock/src/multi_host.rs)
and [Pelt appearance editor](../../../host/ports/pelt/desktop/appearance_editor.rs).
Existing native/device-recovery evidence keeps its original bounds in the
[shared-device recovery record](2026-10-11_shared_device_recovery_owner.md).
This wording update adds no new native or physical-device qualification.

## Command menus (2026-09-30)

Cambium's [`CommandMenuBar`](../../../host/crates/cambium/cambium/src/command_menu_bar.rs)
supplies retained menu views, open/selection state and pointer/key delivery.
The product supplies its command catalog, enabled descriptions and dispatch
callback. Menu structure does not establish permission or application authority.
Native Cambium and Rootstock hosts preserve F10 and Alt through their key
vocabularies to reach the same runner. Menu role/name computation remains Genet's
semantic owner. The combined diagnostics/Commands gate passes seven menu tests,
five platform-key tests and the containing native host checks.

## Surface and fragment lifetime

Revised 2026-12-08. The 2026-09-08 text this replaces described clearing
`leaf_fragments` at suspend; it is in the receipts file.

Application leaf identity and renderer-issued fragment identity have different
lifetimes. Suspending a window drops its drawing surface and nothing else: the
native host's `suspend_surface` suspends the window's producers and clears the
surface, while the window handle, tree state, retained layout, accessibility
tree, leaf registry and render core survive. The renderer lives in the render
core, so its retained leaf fragments survive too, and `sync_leaf_fragments`
keeps the `leaf_fragments` map on a turn with no surface. `resume_surface`
makes a new surface from the same core; no device is created.

The map is cleared when the shared device is lost
([`recovery.rs`](../../../host/crates/cambium/cambium-rootstock/src/recovery.rs)) and handed
off when a host is disposed. Device loss is the subject of the
[shared-device recovery record](2026-10-11_shared_device_recovery_owner.md).

**Retained fragments are registered but not placed.** `sync_leaf_fragments`
([`frame/layout.rs`](../../../host/crates/cambium/cambium-rootstock/src/frame/layout.rs))
reconciles the renderer's fragment registry with the frame's leaves, but
`emit_paint_list` ([`frame.rs`](../../../host/crates/cambium/cambium-rootstock/src/frame.rs))
passes `|_| None` as the fragment lookup, so custom leaves are emitted as
ordinary commands in their Livery slot. The code comment gives the reason: a
retained fragment has no CSS clip or layer identity in the renderer yet, and
inline commands keep a leaf's stacking relation to DOM overlays. The gap was
first recorded by the 2026-09-16 Netrender T4 receipt (see the
[local Genet development receipts](../../archive_docs/receipts/local-genet-development_receipts.md)).

Native suspend and resume pixel acceptance was open on 2026-09-08 and is
unverified 2026-12-08.

## External viewport producers (2026-09-13)

Rootstock's `ProducerRegistry` binds an application renderer to an existing
`custom_leaf` key. The application owns scene data, depth, rendering and semantic
picking. Genet owns the content box, CSS composition, clipping and input geometry;
Rootstock owns registration, image staging and document lifetime. The specimen
bench consumer and its done-conditions live in
`isocosm/mesocosm/design_docs/archive_docs/2026-10-28/2026-09-11_orthographic_voxel_presentation_plan.md`,
Bench B. This seam does not introduce a second scene model or device.

The frame hook registers a `TextureProducer` through `AppCtx.producers`, declaring
the CSS properties its rendering depends on. After layout and before document
paint, `render` receives the host's device and queue, logical content extent,
physical extent including DPI and UI zoom, and a read-only `ResolvedAppearance`.
Declared `color` has a typed used value, including Genet's palette and color-scheme
resolution; RGB is encoded sRGB and alpha is straight. Other declared properties,
including custom properties, retain Genet's resolved CSS serialization. Border,
shadow and group opacity remain ordinary document composition unless explicitly
declared by the application.

A producer returns `None` when its inputs are unchanged, or a `ProducedTexture`
with view identity, generation, source alpha and source encoding. Rootstock stages
only changed output through Netrender's existing external-image route, then emits
`DrawExternalTexture` through the custom-leaf content slot. A changed view stages
even when the producer reuses its generation. The currently admitted encoding is
encoded sRGB sampled through an unorm view; linear-sRGB output is explicitly
refused because staging converts alpha but not color transfer functions.

Physical resize or device replacement sets `needs_frame`; an old-size image cannot remain
in the slot. A non-painted or zero-size leaf suspends its producer once and clears
the staged image. CSS visibility changes preserve registration. Removing a bound
DOM owner or the registration retires it; recreating an absent owner requires a
new registration. Native surface suspension suspends producers before dropping
the surface; the render core and its renderer survive. Invalid output and duplicate DOM keys produce an empty slot with a
queryable error, rather than presenting the previous frame. Leaf keys are local
within one host's Sprigging/producer registry. Independent host registries always
remap them to stable, nonreused physical renderer keys, including numerically
high local keys. `ProducerImageIdentity::renderer_key` is already the complete
renderer identity: use it directly for sampling and retirement. Independent
registry teardown retires only its own physical resources. Duplicate keys within
one shared forest/LeafRegistry remain a separate unsupported contract.
Retained GPU resources are bound to their device: after suspension, a producer
must compare the supplied device with its cached renderer or recreate that
renderer from retained application data.

Pointer delivery uses Genet's accumulated 2D paint transform and scroll mapping.
Custom-leaf events carry content-local coordinates; ordinary controls retain
border-local coordinates. Producer presses reject padding, clipping and singular
transforms, and overlaid DOM controls retain normal hit priority. Captured pointer
coordinates may leave the content box. The application maps admitted content
coordinates to its last rendered scene and owns any depth query or selection.

The API and lifecycle implementation are in
[`producer.rs`](../../../host/crates/cambium/cambium-rootstock/src/producer.rs) and
[`producer/registry.rs`](../../../host/crates/cambium/cambium-rootstock/src/producer/registry.rs).
`FrameProfile.producers` attributes producer rendering and image staging separately
from document raster and presentation. This is CPU attribution, not a GPU-time
measurement.

The 2026-09-13 validation run is in the receipts file.

## Scroll planes across a rebuild (2026-09-15)

Rootstock's retained layout owns two scroll planes: the document's viewport offset
and a per-node map of offsets for nested `overflow: auto` containers. Both are carried
across a layout rebuild, and both are now clamped against the layout that rebuild
produced. Nested entries are additionally pruned: a node that no longer resolves a
scrolling overflow — because its style changed, or because it left the DOM — drops its
offset instead of holding a position no box can occupy. Previously only the viewport
plane was re-clamped, so an application whose nested box shrank kept a stale offset.

The clamp runs at the end of `layout_resolved` for an in-place rebuild, and again inside
`set_element_scroll` for the branch that constructs a fresh session and carries the plane
onto it — that plane arrives after the new session has already laid out, so a clamp in
`layout_resolved` alone would never see it. The shape mirrors genet-livery's
`clamp_nested_scroll` (`genet/components/genet-livery/src/document/scrolling.rs`), but
rootstock reuses its own `element_scroll_range` and its own overflow test rather than
copying code across repositories. Implementation in
[`owned_layout/scrolling.rs`](../../../host/crates/cambium/cambium-rootstock/src/owned_layout/scrolling.rs)
(`clamp_viewport_scroll`, `clamp_element_scroll`), called from `layout_resolved` in
[`owned_layout/construction.rs`](../../../host/crates/cambium/cambium-rootstock/src/owned_layout/construction.rs), with
four cases in
[`owned_layout/tests.rs`](../../../host/crates/cambium/cambium-rootstock/src/owned_layout/tests.rs):
a shrinking container, a box that stops scrolling or leaves the DOM, an untouched
sibling, and a plane carried onto a fresh session. Three of the four fail with the clamp
calls removed. Validated on Rust 1.97.1, `--offline --locked`: rootstock's 40 tests and
the native host's 80 across nine suites.

## Scroll requests (2026-09-16)

An application can ask the host to bring one of its own elements into view. The two
scroll planes above stay host-owned and their setters stay crate-private; what an
application gets is a request. Decision 18 of the Micron navigation plan
(`mere/design_docs/archive_docs/2026-10-28/2026-09-15_micron_navigation_plan.md`) settled
that the request belongs to Cambium, for every Cambium application, rather than Knot's
preview becoming a scroll container of its own.

```rust
// Illustrative: an `after_dispatch` hook revealing a node it found in the DOM.
ctx.scroll_into_view(node, ScrollAlign::Start);
```

**Where the request is made.** Cambium's view handlers see only application state; an
application reaches the host through its hooks, and `AppCtx` already carries requests
the host applies once a hook returns: `set_sheet`, `set_ui_zoom`, `pointer`, `capture`.
`AppCtx::scroll_into_view(node, align)` joins them, available from every hook. It
queues a `ScrollIntoView` (as a `ScrollRequest`) for `HostState::pending_scroll`. It is not resolved when the
hook returns, because the dispatch that asked may have created the node and the next
layout has not seen it yet, and a `frame` hook runs before the first layout exists.
`Host::relayout` resolves the queue in order once its layout is current, whichever
branch brought it there (tick, in-place rebuild, or a fresh session carrying both
planes). Each request resolves on its own, so one that finds nothing drops only itself.
A hook running after the frame (`after_frame`) would otherwise wait for an unrelated
redraw, so applying a hook's requests also asks the window for one. A plane that moves
notes the overlay-scrollbar fade, as the wheel default does.

**How the element is named.** By `NodeId`, the identity `AppCtx::painted_rect` already
takes, and the one `runner.set_focus`, `runner.focusables()`, `FocusedTextSlot` and
`A11yRequest` use; the harness's `taproot` selectors resolve to it too. An application
that can ask where an element paints can ask for the same element to be shown. Genet's
node ids are monotonic and never reused, so a request that outlives its element misses
rather than landing on another one. Three alternatives were weighed. A `taproot`
selector would make rootstock depend on the probe crate, and a role or label is not
identity. A DOM `id` string would require authored ids and a document walk per request.
A view wrapper in the shape of `request_focus` would name the element structurally, but
would put a layout-dependent request into `GenetAppRunner`, which stays free of layout
and presentation. Such a wrapper could later be sugar over this request.

**Scenario clicks (2026-09-27).** `AppCtx::visible_rect` exposes the same clipped
geometry the harness reads. Taproot's optional `Automatable::click_target` hook
lets a host accept selector delivery without changing the grammar or its default
pointer path (a Genet-side hook, unverified 2026-12-08). Mandrake's `Clicks` supplies its `Lane` implementation: a fully
visible target clicks immediately;
a clipped target queues `scroll_into_view(Nearest)` and retains its `NodeId`.
The next frame clicks the visible portion, then holds scenario ticks until that
pointer dispatch has completed. A target still invisible after the scroll frame
fails the receipt, including when the click was the scenario's last step.
Mandrake continues to apply the product's `target_point` transform. Rootstock
owns clipping and scrolling; it does not depend on Taproot or scenario state.

The 2026-09-27 regression and consumer run records are in the receipts file.

**Runner unification (2026-09-27).** Taproot owns the grammar, selectors and
assertions. Mandrake owns the single `Lane::after_frame` loop, deferred clicks,
readback collection, completion, checks and receipts. The winit host supplies
native input, frame capture and `read_file`; its duplicate `scenario.rs` is
removed. Knot, the host smoke example and the Mere View harness implement
`mandrake::Product` directly, including dynamically owned stylesheets.

`Lane::from_config(config, product, host_read_file)` keeps the existing
`PREFIX_SCENARIO`, `PREFIX_CAPTURE_DIR`, `PREFIX_RECEIPT`, relative `file` and
`file cancel` commands, sanitized named PNGs, optional capture persistence and
`RESULT ok`/`RESULT fail` text sentinel. It preserves the 120-frame capture
patience and nonblank-frame check. `Lane::new` retains JSON receipts, eight-frame
capture patience and strict detail checks. These are compatibility policies
inside one lifecycle, not two execution loops. Both routes now share checkpoint,
resize and capture-comparison commands. Pixel comparisons explain when a capture
was not saved instead of trying to read a fabricated path.

`Product::inspect`, `receipt_checks` and `receipt_lines` preserve native alpha
inspection, product acceptance and diagnostics; JSON includes diagnostics in
`product_log`. `busy_mut` defaults to the existing read-only `busy` hook, so
current Mandrake products need no migration. `sheet` borrows from the product
rather than requiring a static string. Native smoke and theme receipts verify
these hooks; the native Knot site scenario verifies the below-fold closure.
The validation runs are in the receipts file.

**Paint capture (2026-09-27).** Rootstock's one-shot `AppCtx::capture_paint`
returns the final pre-translation `PaintEnvelope` after that frame is presented.
It includes caret/selection and scrollbar overlays, positioned glyphs and full
font/image payloads. Failed presentation retains the request for the next frame;
an unarmed hook does not clone the paint list. Paired pixel and paint callbacks
receive the same frame. The paint viewport is in layout coordinates; the PNG is
in physical pixels. External GPU texture commands retain references only.

Mandrake enables paired `.paintlist` sidecars with `MANDRAKE_CAPTURE_PAINT=1`
or `Lane::set_paint_capture(true)`. Each saved PNG receives a postcard-encoded
`PaintEnvelope` beside it and a `paint_path` in its JSON capture record. Fonts
are never elided. Missing paired output, serialization/write errors, or an
existing sidecar fail the receipt; a prior resource packet is never overwritten.
This opt-in serializes large resources and is excluded from timing acceptance.
The consumer's scenario and capture provenance establish which real document
was captured. Rasterizing a packet with external GPU references still needs
the separate producer import/capture contract.

**Consumer completion policy (2026-09-27).** `Product::complete` receives the
aggregate scenario and lane outcome after capture collection and acceptance
checks. Products can retain typed durable receipts without owning a second
frame pump. A completion error fails the shared receipt and exit code.
`close_on_completion` defaults to closing; interactive trials can keep the
finished window open without restarting the scenario. Explicit host close
requests remain respected. The focused gate passes 49 tests (17 Mandrake,
16 host, 16 scenario), including missing readback propagation, failing product
completion, and exactly-once completion while the window remains open.

**Which plane moves.** Exactly one: the nearest ancestor whose computed `overflow-y`
scrolls *and* whose vertical range is positive, otherwise the window viewport. The range
condition is load-bearing. Knot's `.knot-scroll-preview` and `.knot-workspace` are both
`overflow: auto` but grow to their content, so the window carries the offset; a rule
that stopped at the first scrolling overflow would pick a box with no room and move
nothing. The wheel default passes over such a box for the same reason. Unlike the DOM's
`scrollIntoView`, outer planes are not chained: a container that is itself off screen is
scrolled but not brought into the window. The request is vertical only and leaves
horizontal offsets alone. There is no animation.

**Alignment.** `ScrollAlign::Start` puts the element's top edge at the top of the scroll
area: the viewport's top, or the container's box as `element_scroll_range` measures it.
`ScrollAlign::Nearest` does nothing for a fully visible element; otherwise it moves the
top edge to the area's top when the element sits above, and the bottom edge to the
area's bottom when below, with an element taller than the area aligning its top. It was
a few lines once `Start` existed. Both clamp to the plane's range, and the existing
rebuild clamp keeps a carried offset inside shorter content later.

**Hosts.** Both event sources honour it with no code of their own. The winit source
derefs to rootstock's `Host`, and the browser source calls the same `Host::redraw` and,
on resize, `Host::relayout`. `cambium-genet-web-host` was checked for
`wasm32-unknown-unknown` against this change. The windowless `Harness` gained
`viewport_scroll()` so a test can tell the window's offset from a container's.

Implementation (locations checked 2026-12-08): `AppCtx::scroll_into_view` in
[`host/context.rs`](../../../host/crates/cambium/cambium-rootstock/src/host/context.rs),
`ScrollIntoView` and `ScrollRequest` in
[`host/events.rs`](../../../host/crates/cambium/cambium-rootstock/src/host/events.rs), resolution in
`Host::relayout` in [`frame/layout.rs`](../../../host/crates/cambium/cambium-rootstock/src/frame/layout.rs),
`ScrollAlign` in [`owned_layout.rs`](../../../host/crates/cambium/cambium-rootstock/src/owned_layout.rs) and
`OwnedLayout::scroll_into_view` in
[`owned_layout/scrolling.rs`](../../../host/crates/cambium/cambium-rootstock/src/owned_layout/scrolling.rs).
`AppCtx::scroll_text_position`, added since, queues a text byte position the same way.
Eight harness cases in
[`tests/scroll_request.rs`](../../../host/crates/cambium/cambium-genet-winit-host/tests/scroll_request.rs)
drive the request from an `after_dispatch` hook: an element far below the fold reaches
the viewport top (and an element above the new offset comes back up); a nested
container scrolls and the window does not; a grow-to-content `overflow: auto` box is
passed over for the window; a stale node is a no-op and does not stop the requests
queued with it; a request made before the first layout resolves after it; both planes
survive an in-place rebuild and a fresh session; an offset past the content's end
clamps at the request and again when the content shrinks; and `Nearest` moves only as
far as needed. Eleven positive controls each broke one rule and watched the named test
fail. Validated on Rust 1.97.1, `--offline --locked`: rootstock's 40 tests, the native
host's 88 across ten suites, cambium's 216, mere-document-lanes with `smolweb` 33, the
web host checked natively and for wasm32, the format check on the three host crates,
and the workspace check.


## Retained resources and qualification boundaries (2026-10-13)

The resource owner retains the admitted ledger through appearance and viewport
reconstruction. Rootstock's outer text system, a Reader `SmolwebDocument`, and
an isolated Stylesheet `LiveryDocument` are three separate owners; registering
outer faces alone does not provision the producer documents. Host-selected CSS
generic mappings preserve authored family requests and quoted aliases. See the
[Workshop host resource seam](../../../host/ports/tabard/workshop/README.md#retained-host-font-resources)
and `genet/components/genet-livery/README.md` for the owned APIs. Invalid resource
replacement is typed and batch-atomic; it must not advance accepted source
revision or image authority. GPU/session execution refusals have their own
boundary and must not be relabeled as successful resource admission.

Qualify complete actual registered producer images as well as the composed
workspace. A nonblank graph or neutral control frame can mask a text producer
containing only its surface color. Read the full image through its copied
physical identity, retain exact dimensions/generation/stamp, and require source
font/glyph observations plus the original nonblank and full-pixel thresholds.
Do not crop, matte, strip external/shadow commands, rebuild preview DOM, or lower
thresholds to turn a missing resource into a pass. Application sources, draft,
applied appearance, persisted library and session selection remain with their
existing owners.

Keep these proof classes separate:

- Resource admission and font delivery: complete ledgers, typed refusals and
  actual shaped face bytes surviving source reconstruction.
- Input: actual press/release routing, focus and application state/pixel change.
  Logical Host input and synthetic DOM controls do not establish OS keyboard or
  assistive-technology acceptance.
- Recovery and presentation: actual loss notice, all-host detachment barrier,
  fresh shared generation, same-host/canvas presentation and complete producer
  rehydration under unchanged pixel limits.
- Capture/device closure: each pending capture/readback resolves once, owned
  mount bindings and listeners retire, and an exclusively owned test device is
  explicitly destroyed and its matching notice observed. Disposing one mount
  does not destroy another subscriber's shared device or arbitrary app GPU data.
- Outer resource closure: independently verify owned process birth/parent/group
  identities, finite cleanup, locks and artifacts. Fixture success alone is not
  a passing browser harness or process-closure receipt.

Controlled `Device::destroy` is not a physical driver reset. Native completion
or copied browser pixels do not qualify browser current-frame asynchronous GPU
error scopes or shader counters. Keep `physical_driver_reset`,
`os_accessibility_actions`, `current_frame_async_quality_qualified`, and
`current_frame_async_error_scopes_qualified` false unless their separate gates
have accepted source-bound evidence. Preserve negative attempts and original
source/package/driver hashes while repairing the next bounded lane.

## Consumer automation and semantic parity follow-up (2026-09-27)

Order accepted on 2026-09-27 (consumer status unverified 2026-12-08): repin existing Mandrake consumers (Mesocosm native bench,
Eponym and their Isomere host), migrate Woodshed/Redshank/Cleromancy lifecycle
code, then reconcile automation selectors with Genet's computed accessible
names. Isometry's domain self-tests remain product-owned. Turnstone's multiple
surfaces and Graphshell's browser DOM require separate host adapters.

The shared completion hook is published at Mere `55f5ac62`; the custom-command
held-click adapter passes the focused 50-test gate (17 Mandrake, 16 host,
17 scenario integration). `Product::app_step_with_clicks` shares
the lane queue with product-specific selector verbs, preserving the scroll /
layout / pointer-dispatch ordering. Existing products default through
`app_step` and need no method change.

The semantic parity gate must compare names and roles from the same
owner-computed projection, including referenced labels, without turning a
passing scenario into a claim of physical screen-reader acceptance. Genet's
accessible-name work was published at `c858738c`; the projection matcher is
published at `19c20687` (25 Taproot tests passed). Diagnostics should correlate product state and semantic action
results with the existing UX event sinks and scenario receipts; avoid inventing
a second application state model. Consumer acceptance and physical AT receipts
must remain separately recorded.

The Woodshed and Cleromancy migration receipts are in the receipts file.

### DOM selector parity (2026-09-29, implemented and verified)

`AppCtx::a11y_projection` exposes the host's retained Genet document semantics,
and `AppCtx::semantic_projection` exposes the host's composed semantics.
Mandrake's `Clicks` matches role/name targets against the semantic projection
through Taproot's lookup matchers (`matching_prefer_exact_with_lookup`) and
retains explicit class/text/attribute matching. A contributed target with no
pointer geometry is activated through its produced accessibility action.
(Revised 2026-12-08 from `mandrake/src/clicks.rs`; the 2026-09-29 text named
`taproot::matching_with_projection` over the document projection.) A role target absent from the
projection is an authoritative miss. A held scrolling click revalidates the
same DOM identity before delivery; a changed or hidden semantic target fails
instead of activating or selecting a replacement. Pointer coordinates still
come from host geometry and product coordinate transforms.

The shared-host fixture names a below-fold button through `aria-labelledby`,
overriding conflicting raw text and `aria-label`, then routes an accessibility
focus and click through the same DOM target. The native smoke's Restore defaults
button is named Reset all controls through the same referenced-label rule.
Manual acceptance must verify that spoken name, focus without activation, and
activation's visible state change; automated and native receipts alone cannot
establish this.

The 2026-09-29 gate and integration records are in the receipts file.

The 2026-09-29 work was DOM semantic parity. Since then the semantic projection
also composes Sprigging and producer semantics (checked 2026-12-08 in
[`semantics.rs`](../../../host/crates/cambium/cambium-rootstock/src/semantics.rs)). Complete
HTML/CSS visibility/role conformance remains outside it. The projection is a
copied read, not a presentation revision, target lease or operation-outcome
authority. The diagnostics design
(`mere/design_docs/archive_docs/2026-10-28/2026-06-08_system_diagnostics_and_accessibility_plan.md`,
continued in the [diagnostics and accessibility plan](../../graphshell_docs/implementation_strategy/2026-10-28_diagnostics_and_accessibility_plan.md))
requires producer-supplied identity/revision references rather than inventing
correlation from this limitation. No shared diagnostics store is implemented by
the selector work.

### Generated accessible names (2026-09-29, implemented and verified)

Rootstock's `OwnedLayout` now exposes rendered generated text through Genet's
shared style-owned helper. Its document projection and native AccessKit tree
both pass that callback to Genet's accessible-name computation. Mandrake keeps
consuming the resulting document projection, so selector matching and the native
adapter share names containing admitted `::before`/`::after` text and counters.
No DOM text nodes or source selection offsets are synthesized by this adapter.

The fixture and source-gate records are in the receipts file. Headed
screen-reader behavior remains a separate claim. Product state and custom-leaf
authority stay on the Cambium side, not in Genet.
