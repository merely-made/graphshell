# Commands, widgets and customizable surfaces across the stack

**Status: plan, 2026-12-14.** Design in discussion. This document describes
work to build, not functionality shipped. Decisions distinguish rulings from
design readings. The same operation should be usable from a button, menu,
shortcut, omnibar or mod without reimplementing it for each.

## Decisions

- **D1. Meaning and implementation (Mark, 2026-12-14).** New.
  “A shared meaning by default, with the option to pin a specific provider. Private commands keep qualified IDs. (Recommended)”
  A reference can follow the current provider of a compatible operation or
  require one implementation. A missing pin cannot fall through to a namesake.

  Links: area The stack · summary Separate command meaning from the provider selected for a particular use

- **D2. Authoring commands (Mark, 2026-12-14).** New.
  “Named presets and visual command sequences with typed inputs and outputs, plus scripts for custom logic. (Recommended)”
  A preset binds arguments. A sequence wires values between steps. Both
  have identities of their own and can be placed like built-ins.

  Links: area The stack · summary Author typed presets and sequences visually and use scripts for custom logic

- **D3. Library and graph (Mark, 2026-12-14).** New. “1 = 2”
  The offered searchable library with facets, collections and “used by”
  and the editable graph with search, collections and list projections are
  the same interface to the same relationships.

  Links: area The stack · summary Browse and edit one command graph through search lists collections and relationships

## Open design questions

- **Interaction granularity.** Mark, 2026-12-14: “i guess, i'd say think about playwright, diagnostics, tracing, accessibility, ux... 2 makes sense to me, but being consistent about how we do this has benefits in all these areas. what references might we standardize our approach via?”
  Reading: make operations and interaction steps bindable, with raw samples
  at the driver level for recording and replay. Decide whether raw events
  should also be commands, or interaction steps restricted to tooling.
- **Trace retention.** Decide between a bounded local redacted history with
  separately armed captures, counters until armed, or persistent redacted
  history. Recording a driver stream is distinct from replay permission.
- **Graph authority.** D3 settles the experience. Decide whether editable
  edges live in Mere with overlays, project existing stores with write-back,
  or are portable graph documents. Preserve existing view intent and separate
  device attention, application preferences and sharing policy.
- **Sequence failure.** Decide whether to stop at first failure with partial
  results, support explicit optional steps and defaults, or require an atomic
  host. A script cannot make an external effect reversible.
- **Authoring and replacement.** Decide the relationship between visual
  authoring and source files, how far a mod may replace built-in surfaces,
  which icon tools ship, and whether a toolbar is unique or one of many.
  The C5 to C7 designs are proposals pending those choices.

## Findings

**2026-12-14.** Source paths below are relative to Graphshell unless prefixed
by another repository. Cambium paths describe the integrated tree before
extraction. Follow the packages across the split.

- `crates/hest/src/catalogue.rs` declares 44 shared ID constants. Its promotion
  rule is a second host or a need in ux-events. Open host IDs already exist.
  `crates/hest/src/menu/mod.rs` gives a command a category, one display shortcut and a
  disabled reason. Registration replaces by ID. Choices keep additions,
  removals and recents; this is neither provider arbitration nor layout.
- `turnstone/src/chrome_view/toolbar.rs` uses `nav:reload` with ChromeIntent.
  `turnstone/src/shell_services/browser_chords.rs` names the same operation
  `browser.reload` in a table of 13. In `turnstone/src/app/palette/app_lower_denizen_actions.rs`
  the catalog drops duplicate labels before looking up pack IDs, sometimes
  uses a label as the ID, and joins Keep and recent use by label. Changing
  only the renderer would still lose commands. The pointer palette in
  `turnstone/src/app/palette/context_palette.rs` already retains focus and link.
- `crates/hest/src/invocation.rs` has schema-tagged argument bytes and three
  terminal outcomes, without a return value. `batch.rs` voids an inadmissible
  collection; this does not roll back earlier effects during execution.
  `inker/crates/script/didge/src/command.rs` produces requests, not authority.
  `turnstone/src/app/command_pack_arms.rs` rechecks offers and excludes both
  context rows and recursive pack calls. An action lookup by ID alone cannot
  implement parameterized execution.
- `crates/chirograph/src/lib.rs` advertises session-scoped intents with optional
  string forms and named icons. `host/crates/graphshell/graphshell-host/src/view/actions.rs`
  restricts symbols and preserves labels. Emblem is the vector codec;
  `emblem/crates/pictograph/src/{grammar,symbols}.rs` supplies contextual
  keys, separate grammar versions and eight authored symbols.
- `host/crates/cambium/cambium/src/{command_surface,command_menu_bar,controls}.rs`
  already share menu data and provide reusable controls. Sprigging supplies
  custom paint leaves. The five contribution kinds in
  `host/crates/script/document-host/src/mod_loader/loader/contributes.rs`
  include commands and panes, but neither a widget definition nor a slot
  provider. A retained guest pane is not an editable control tree.
- `host/crates/system/surface-api/settings.rs` separates scope from movement.
  `mere/crates/system/pandect/src/application_settings_store.rs` distinguishes
  a missing chord override from an explicitly empty one. Preserve both.

- `host/crates/forme/uxtree/src/lib.rs` projects deterministic path-based
  AccessKit nodes. A path identifies a UI occurrence, not an operation.
  `host/crates/cambium/cambium-winit-a11y/src/lib.rs` maps action requests.
  `host/crates/cambium/cambium/src/controls/text_input/command.rs` already
  distinguishes grapheme moves, selection, preedit, commit and cancellation.
- `genet/components/taproot/lib.rs` supports selectors and host-resolved
  geometry, including text drag endpoints. A surface family is not a pane ID.
  `host/crates/cambium/mandrake/src/lib.rs` advances scenarios on presented
  frames with product-specific snapshots and actions. In
  `host/crates/system/ux-events/src/ux_observability.rs`, counts and bounded
  recording exist but ActionDispatched takes a closed ActionId and is not a
  completion event. `host/crates/incipit/src/view.rs` already carries command
  choices in replicating view intent; attention remains local.

## Boundaries

The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
governs nested sessions, disclosure and authority. The
[command packs plan](2026-11-24_command_packs_plan.md) governs manifests,
grants by ID or class, pack admission and palette targets. A manifest target
says where a pack can appear. It does not identify the link or document an
invocation will affect. An admitted class remains open to later commands in
that class. Verify classifications when expanding the catalog.

Follow the [Cambium split](../../cambium_docs/implementation_strategy/2026-12-13_cambium_split_plan.md):
Hest and Chirograph are contracts below the hosts. Cambium may consume those
contracts, never the Graphshell host implementation. Apps can supply local
catalogs without embedding the resident or a script runtime. Keep UI drawing,
settings stores, script execution and domain reducers outside Hest.

Related work: [desktop title bars](../../cambium_docs/implementation_strategy/2026-12-05_mere_title_bar_plan.md)
D1 to D4, `turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md` D34,
`mere/design_docs/mere_docs/implementation_strategy/2026-11-09_iconography_plan.md`
and `mere/design_docs/archive_docs/2026-10-28/2026-10-20_hest_command_architecture_plan.md`.

## Reference model for interaction

**Design reading, 2026-12-14.** Borrow the following contracts, not their
implementation dependencies. These are design references, not claims of
protocol compatibility. Pin the edition and tested subset in each adapter's
tests; distinguish drafts, guidance and toolkit precedents from standards.

| Concern | Reference and local application |
| --- | --- |
| Device input | [WebDriver Actions](https://www.w3.org/TR/webdriver2/#actions) for ordered input sources, synchronized ticks and release; [Pointer Events](https://www.w3.org/TR/pointerevents3/) for capture and cancellation. Extend the vocabulary for controllers without turning a MIDI value into a key. |
| Editing | [Input Events Level 2](https://www.w3.org/TR/input-events-2/) for editing intent and composition boundaries. Retain Cambium's precise selection units. One composed insertion need not correspond to one physical key. |
| Interaction tests | [Playwright locators](https://playwright.dev/docs/locators) and [actionability](https://playwright.dev/docs/actionability): re-resolve a unique, scoped role and accessible name or explicit stable control key; test the requested action's visibility, hit routing, readiness and editability requirements. |
| Accessibility | [WCAG 2.2](https://www.w3.org/TR/WCAG22/) for outcomes including keyboard access, visible focus, alternatives to dragging, name, role and value. [ARIA toolbar](https://www.w3.org/WAI/ARIA/apg/patterns/toolbar/) and [menu patterns](https://www.w3.org/WAI/ARIA/apg/patterns/menubar/) guide orientation, navigation, dismissal and focus return. Map equivalent semantics to AccessKit on native hosts. |
| Operations | [Gio.Action](https://docs.gtk.org/gio/iface.Action.html) and [ActionGroup](https://docs.gtk.org/gio/iface.ActionGroup.html) as precedents for parameters, observable state and enabled changes. Preserve Hest's independent effect and destructive metadata. |
| Diagnosis | [OpenTelemetry traces](https://opentelemetry.io/docs/specs/otel/trace/api/) for correlated spans, events and causal links; [Playwright Trace Viewer](https://playwright.dev/docs/trace-viewer) for action snapshots. The local evidence format does not require a network exporter. |

## Contracts and phases

**Reading, not ruled except where a decision above settles it.** These are
data contracts, not existing APIs. Phase labels identify dependencies and
acceptance targets. A presentation change cannot substitute for a host test.

### C1. Definitions, providers and live offers

Hest describes a versioned operation: stable semantic ID, input and result
schema IDs, target contract, effect class, destructive flag, state shape,
label, aliases and subjects. Separate provider identity (admitted owner and
local key) from the implementation version. Allow several compatible
providers, reject ownership collisions before inserting into CommandSet and
preserve private IDs. A stronger effect is not a compatible replacement.
Keep ActionId as a useful typed subset, not an exhaustive registration gate.

Persist a reference with operation ID, provider policy (follow or pinned),
argument sources and target rule. A live offer adds resolved provider, target
and revision, current state, availability or reason, and effective shortcuts.
Resolve dynamic references against the invoking scope, not the last window
that registered a handler. Pin a menu's subject when it opens; never silently
retarget a stale hit. A normal toolbar action can follow current focus.
Resolve guest intents afresh per admitted mount and session. Persist a
semantic reference only when the endpoint publishes a durable identity.

Make the host boundary explicit: a reference is resolved against the live
catalog, a target and an argument source to form a request. A request carries
the host-issued target token, offer revision and run ID beside the Hest
invocation; it is neither a grant nor a permanent handle.

The host checks identity, schema, target, revision, current grants, effect
and confirmation at dispatch; it translates into existing typed actions.
Recheck after a prompt. Return terminal status only when established.
Read-only queries supply state; refreshing a widget never invokes its command.

**Done when:** two providers can share an operation, two commands can share
a translated name, and two controls can show one operation. Switching the
default changes only followers. Test a missing pin, duplicate registration,
schema drift, stronger effect, revoked grant and closed guest. Neither a
placement nor a shortcut conveys permission.

### C2. Presets, composition and completion

A named preset binds constants, explicit prompts or typed context fields to
C1 inputs. Show the form for unbound required arguments before dispatch.
A sequence has stable step IDs, ordered references, named inputs and output
ports. Connect compatible types visually. Support the same reference from
a key, button, search result or another permitted composition. Validate cycles,
unknown ports, stale schemas, bounded expansion and execution budgets.
Keep script-specific authority and existing restrictions on pack recursion.

Add an optional, versioned result schema and value alongside completion;
preserve unit results for existing commands. Bind downstream values only to
successful, validated results, never to admission, queuing or display text.
Values retain disclosure limits across host and script boundaries. Extending
a local result does not extend Chirograph's wire contract implicitly.

**Done when:** construct, name, reopen, edit and run a sequence from the UI
with a typed result consumed by another step. Reject invalid wiring before
side effects. Exercise delayed results, cancellation, refusal after a
successful step, permission loss and a provider replacement during execution.

### C3. Library, settings and binding resolution

Give each operation, provider, preset, sequence, widget, placement, surface,
slot, binding and collection a stable key. Type the edges: implements, invokes,
reads, displays, contains (ordered), bound to, selected for and member of.
A placement is a particular occurrence; moving or deleting it must not edit
the command or another placement. Derive reverse edges. Tag facets by
subject, verb, provider, product, input kind, context, effect and availability.
Keep user groups distinct from publisher metadata. “Used by” traverses
nested recipes and widgets with cycle detection. Selecting a key shows its
winner and shadowed candidates; selecting a button reveals its operation,
arguments, publisher, scope, alternative widgets and every other use.

Resolve focus and modal ownership before scoped bindings. Preserve IME,
text editing and platform-reserved gestures. Show conflicts in the editor;
never break ties by installation order. Resolve the current binding to
display in help, menus, tooltips and accessibility hints. Distinguish
press, hold, release, repeat and cancel. Capture the initiating target for
paired events; if it vanishes, cancel the interaction and clear held state.

Migrate persisted IDs, including `browser.reload` to `nav:reload`. Translate
legacy labels only when uniquely identifiable. Preserve ambiguous and
unavailable entries for repair. Keep explicit unbind, inherited, reset
and overridden states different. Load twice without duplicating edits.
Use versioned data, TOML for hand-authored definitions and JSON for program
storage where the existing owner uses it. Never serialize live target handles,
active grants or raw user input into the library.

**Done when:** customizing a key, preset, collection or placement in any view
updates all the others and survives restart. Test duplicate labels, renaming,
an empty chord override, a conflicting import and an absent package. Undo,
reset and export operate on the selected scope. A missing mod cannot claim
another publisher's orphaned references.

### C4. Routing, accessibility, automation and diagnosis

Join three observations by an interaction ID: physical input, interaction
with a particular control, and operation at the owning host. A control may
handle a step locally; a script may start at an operation. Do not fabricate
the skipped observations. Distinguish origin (person, assistive technology,
test, script) from route (driver, control action, direct request).
One drag may have many updates but only one committed edit.

Record the route, window and mount, control occurrence, semantic operation,
resolved provider, binding decision, target revision, outcome and timings
under a common trace. Use child spans for sequence steps and causal links
for deferred effects. Explain where dispatch stopped, including ambiguous,
occluded, disabled, unbound, denied, stale and cancelled. Correlate the
first presented result separately from dispatch and domain completion.
Keep observational events out of the execution queue.

Build on Taproot selectors, Mandrake frame checkpoints, UxTree, AccessKit,
the web accessibility mirror and ux-events. Test by role and name as well
as by stable control key. Never count a direct invocation as a pointer,
keyboard, screen-reader or rendering test. A locator may re-resolve a
redrawn button, but a committed gesture cannot jump to a different subject.

**Done when:** operate the same control with a real pointer route, keyboard,
accessibility action and direct request. Assert the common effect and
different paths. Cover drag and its non-drag alternative, grapheme selection,
IME cancel and commit, stale focus, split panes and capture loss. Cover a
button with an overlay: pointer testing must fail even when direct invocation
succeeds. Break the accessible name and ensure the semantic test fails even
when coordinates still work. Verify trace redaction with seeded sensitive
values and a deferred operation that never completes.

### C5. Icons and recognizable custom commands

Keep the icon reference distinct from identity. Resolve a personal override,
then an admitted authored mark, then a deterministic Pictograph. Support
explicit automatic, library, generated and custom choices. Derive generated
faces from a versioned command key domain and stable identity (a preset's
own ID for a preset), not its label, arguments, target or transient provider.
Separate identity changes from drawing updates. Use a local context key for
private identities. Icons can collide; retain visible issuer or scope beside
ambiguous names. Show the actual shortcut, accessible name, checked and
disabled state independently of the drawing.

Use Emblem's codec and Pictograph's size arms and palette roles. Distinguish
an asset selected by the person from bytes supplied by a guest. Keep the
guest allowlist and the iconography plan's W2 limits; a mod cannot make
a guest icon trusted by pinning it to chrome. Preserve host-owned trust,
permission, identity and caption indicators. A missing or invalid asset
must leave a usable control.

**Done when:** two same-named presets can be recognized independently in
the omnibar, menu, toolbar and settings, survive a rename and theme change,
and can be reset. Check small sizes, high contrast, a forced icon collision,
a malformed asset and an attempted host-seal substitution on native and web.

### C6. Widgets, placement and replacement surfaces

A widget definition declares typed readings, accepted command inputs,
event bindings, local state, focus and accessibility behavior, size variants
and a tree of keyed primitives. Compose rows, columns, grids, text, icons,
buttons, fields, toggles, choices, sliders, lists, menus and popovers.
Validate ranges, units, required inputs, unique local keys, finite nesting
and compatible event types. Separate draft, preview, commit and cancellation.
A read-only meter can have zero commands. A zoom control can read one value
and offer several commands. A single command can appear in several widgets.

Treat the toolbar as an ordered surface of stable placements with edge,
orientation, overflow policy and compact alternatives. Reordering, resizing
and docking must not mutate the binding. Keep traffic lights, caption
buttons, drag regions and trust indication with the host. Preserve the
existing default order and one-row pressure behavior. Side docking needs
vertical focus travel and a usable full-width address editor. Move an
active editor without losing draft, caret, selection or composition.
Expose keyboard and non-drag alternatives to dragging items and changing edges.

Distinguish **invoke this named surface** from **request the context menu**.
The latter asks a slot for a compatible provider. Derive pointer context
from the hit; derive keyboard context from focus, selection and caret bounds.
Capture origin and subject before focus enters the menu. Give the provider
only admitted readings and actions. Bind a key to a named menu independently
of choosing the normal link-menu provider. Dismissal returns focus to a
surviving origin. The host owns fallback and a reachable customization reset.

**Done when:** construct and reuse a compound control, edit its bindings,
move and duplicate it at each edge, and reopen the saved arrangement. Check
wide, narrow (including 320 logical pixels), zoomed and touch layouts,
overflow, high contrast and directional focus. Install a replacement link
menu, exercise direct and contextual opening, and confirm that ordinary
page and selection menus still work. Break its schema, revoke its access,
reload it while open and remove it. The built-in contextual route recovers;
an explicitly pinned provider remains visibly unavailable.

### C7. Package admission and lifecycle

Extend the existing mod manifest with typed references between contributions.
Use the [mod project](2026-11-25_mod_projects_plan.md) authoring loop for
custom code: explicit checks and builds, reviewable differences and rollback.
Keep declarative edits available without a compiler.
Validate the dependency graph and each versioned definition before publishing
offers. A provider declares supported slots, context schema, reading needs,
output widget and compatibility requirements. Select by the user's assignment,
not by which mod loaded last. A presentation grant is not permission to read
the underlying document or execute arbitrary commands. Preserve the real
principal for scripted requests and the distinction between an explicitly
invoked host action and a script asking to do the same thing.

Stage changes on reload, then exchange generations or retain the last working
one with a visible reason. Retire callbacks, subscriptions and captures from
the replaced generation. Revalidate saved placements on restart. Keep a
host-owned route to disable a broken customization before loading it again.

**Done when:** an untrusted contribution cannot replace a host ID, claim
a reserved surface, request undisclosed state, smuggle a second action into
one authorized click or retain access after unload. Verify a failed reload,
an unsupported host, rollback and recovery without losing personal edits.

## Adoption and acceptance by owner

The shared contract has to survive these different use cases. A row is a
qualification obligation, not a claim that every target embeds a mod loader.
Use each product's real catalog. For each shipped surface, enumerate reachable
operations and record how they resolve, which are local interaction mechanics
and which are unavailable on that target, with reasons. Reconcile counts at
the source as commands are added.

| Owner and seam | Done when |
| --- | --- |
| Graphshell contracts, Incipit, mounted views and the graph owner | Two nested guests can offer the same verb without a route collision. Closing or replacing one invalidates only its live offers. The owner's graph row stays scoped to that graph. Exercise local and carried sessions. |
| Turnstone desktop, web and retained viewer | The toolbar, overflow, pointer menu, omnibar, shortcut, scenario runner and applicable pack reach the same command and target. A link under the pointer can differ from the focused page. Test Reload/Stop during a load, Keep/Drop, both histories, a locked graph selection and missing web runtime capabilities. Compare `turnstone/ports/graphshell/src/viewer_commands.rs`. |
| Knot | In `knot-editor/apps/desktop/src/workspace_commands.rs`, keep nested File, Edit, View, Document, Site and Packs groups. Menu, flattened search, toolbar and shortcuts agree about document, editability, disabled reason and actual binding. Reordering cannot turn a saved tree index into another operation. |
| Woodshed, Hocket, Redshank and Ringdown | Exercise panels and transport in `woodshed/crates/woodshed-views/src/stage.rs` and each port's independent host. Ringdown's `crates/ringdown-model/src/{input,command}.rs` has Note and CC, Trigger and Release. Preserve arming, source, learn mode and momentary release through focus loss, disconnect and rebinding. Keep UI work out of audio callbacks. |
| Cleromancy and Retinue's Signalman | The existing `appearance_view.rs` icon actions share actual state with settings and keyboard activation. Verify per-window targeting and that an unavailable service cannot become enabled by placing its action. |
| Isocosm, including Mesocosm and Eponym | `isocosm/shared/isomere/src/status.rs` derives help and dispatch from a Keymap. Rebind a command and check both change together. Distinguish a discrete order from held input and simulation ticks. Verify mode changes release captured input. |
| Inker and Graphshell pack hosts | Compare the same request from Didge, an admitted pack and a visible control under their respective authority. Exercise denial, stale selection and deferred completion. A display choice does not widen a grant. |
| Other Cambium consumers | Check standalone tools and embedded surfaces, including Tabard Workshop, Pelt, Distillery's optional Athanor workshop and the site repo-graph host, against their actual features. A contract-only dependency does not require a desktop settings page. Verify builds without desktop or scripting where supported. |

## Cross-stack completion

For each target, verify supported feature combinations from a fresh resolve,
one Hest type and one Cambium tree. Use contract fixtures for schema and
migration, native Mandrake scenarios on Windows, macOS and Linux for frame
and input behavior, browser automation on web targets and platform assistive
technology checks for actual focus and announcements. Report those results
separately. Include screenshots of the user-visible layouts and a failing
control per route. Keep captures and diagnostic output outside source.

Publish a user guide covering search, “used by”, editing a shortcut,
authoring a preset and typed sequence, creating a widget, changing an icon,
docking, assigning a menu provider, tracing a failed activation and restoring
defaults. Publish the extension contracts with compatibility and refusal
examples. Update each adopting app's own settings and help at adoption.

## Progress

- 2026-12-14: Cross-stack design opened. Surveyed contracts, product
  dispatch paths, pack restrictions, UI and diagnostic seams. No
  implementation or runtime acceptance claimed.
