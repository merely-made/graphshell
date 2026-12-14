# Commands, readings and customizable surfaces across the stack

**Status: plan, 2026-12-14.** Design in discussion. This document describes
work to build, not functionality shipped. Decisions distinguish rulings from
design readings. The same operation should be usable from a button, menu,
shortcut, omnibar or mod without reimplementing it for each. The composition
proposal adds the other direction: independent readings, subjects and links
between the parts of an interface. See [readings](#c1a-readings-and-context-bindings)
and [in-place composition](#c6a-compose-and-inspect-in-place).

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

- **D4. Bindable interaction (Mark, 2026-12-14).** New.
  “Make operations and interaction steps (focus, caret, drag, press, release) bindable. Keep raw samples recordable and replayable through input drivers. (Recommended)”
  Mark's rationale: “i guess, i'd say think about playwright, diagnostics,
  tracing, accessibility, ux... 2 makes sense to me, but being consistent
  about how we do this has benefits in all these areas. what references
  might we standardize our approach via?” See the reference model and C4.

  Links: area The stack · summary Bind interaction steps as well as operations and leave raw replay to input drivers

- **D5. Everyday diagnostics (Mark, 2026-12-14).** New.
  “Keep a bounded local history of redacted steps and outcomes; explicitly arm detailed recording, snapshots and replay. (Recommended)”

  Links: area The stack · summary Keep bounded redacted history locally and arm detailed capture and replay explicitly

- **D6. Editable graph ownership (Mark, 2026-12-14).** Refines D3.
  “1 my thought was that we could do something like, scripts, command
  chains, functional command dag graphs/circuits, and make that a nested
  graph within a sort of sandboxed wit/wasm/wasi thing, i think we talked
  about this about servitor or something. hell, you could even do something
  like spatial programming, using feeds, fields, and portals... but i think
  it will require a better and more intuitive way to cultivate an understanding
  of these interrelated and nested spaces with the additional runtimes of,
  uh, physics and projections, i guess. there was also the presto reference!”
  Option 1: Mere owns editable relationships and projections. Hosts own
  live commands and grants. Separate personal, app, view and device layers.
  The nested runtime and spatial design are questions, not implied by 1.

  Links: area The stack · amends command-surfaces D3 · summary Use Mere for editable relationships while retaining host authority and separate settings layers

- **D7. Optional steps (Mark, 2026-12-14).** Refines D2.
  “if 3 is necessary, hmm, maybe. 2 sounds about right”
  Option 2: authors can mark steps optional and supply fallback values.
  Option 3, requiring every visual sequence to be atomic, is unnecessary.
  A fallback handles a known missing result; it does not undo an effect.

  Links: area The stack · amends command-surfaces D2 · summary Support optional steps and typed fallback values without assuming universal atomicity

- **D8. Browser action reference (Mark, 2026-12-14).** Refines D6.
  “oh lolll i meant like opera! opera presto, the browser action commands!”
  The reference is Opera's Presto-era desktop action system. It informs
  how a person assembles and binds actions, not how nested circuits execute.
  This does not prescribe an INI parser or legacy syntax compatibility.

  Links: area The stack · amends command-surfaces D6 · summary Use Opera Presto browser actions as the composition and binding reference

## Open design questions

- **Composition review.** Do readings get independent identities and each
  subject role its own context rule? Which channels coordinate by default?
  Is customization an explicit in-place mode, and how much local interaction
  can an instrument supply? C1a and C6a are proposals, not user decisions.
- **Nested spaces.** Where should a circuit
  execute, when should space participate in computation, and how should
  the editor expose nesting and multiple runtimes?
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

- `eidetic/crates/servitor/src/run.rs` reduces recorded events. Its five
  RunPhase variants are Ready, Awaiting, Paused, Reconciling and Terminal.
  The older [graph behaviors plan](2026-10-28_graph_behaviors_plan.md)
  describes deciding separately. Display the reducer's actual state.
  `turnstone/src/resident_runs.rs` and its tests exercise the adapter.
  GB1 identifies outstanding durable acknowledgement work; GB4 describes
  advisory ProcedureGraphV1, not an implemented functional evaluator.
- `crates/graphshell-endpoint/wit/world.wit` has parser and viewer guests,
  not a command-circuit world. In `host/crates/script/mod-host/src/lib.rs`
  the linker supplies WASI Preview 2, with a fresh context, memory limit and
  epoch deadline per store. Admission, guest execution and host authority
  are separate. These are reusable parts, not evidence that circuits run.
- The [dynamics grammar plan](2026-10-28_dynamics_grammar_plan.md) leaves
  spatial membership, overlap, nesting and boundary jitter open. Curation's
  `crates/curation/src/fold.rs` describes presentation folds. Folding a view
  cannot establish a sandbox or make an edge executable.

**2026-12-14, Inspector and composition review.** Cambium paths in this
review refer to the standalone checkout. These are observed seams, not
claims that the four design studies ship.

- `turnstone/src/panes/blueprint.rs` distinguishes Fixed from FromContext;
  Own, Follow, FocusedInOwnSpace and Application choose where context comes
  from. Graph, Forme, Member and Session choose what to take from it. In
  `turnstone/src/panes/blueprint/context.rs`, ContextIndex follows records
  and actions and renews follower admission when the binding or source changes.
  Extend this path per Turnstone synthesis D1, D4 and D7.
- `cambium/crates/cambium/cambium/src/surface.rs` publishes an optional
  record ID, title and detail sections. Its `cambium/crates/cambium/cambium/src/surface/actions.rs` offers
  choices, fields, explanations and an opaque owner target. In
  `turnstone/src/shell/shell_surface_plan.rs` the Inspector verifies the
  current publisher, follower admission and target. The resident offer ID
  is the enumerated index in `turnstone/src/resident_graph/actions.rs`.
  That index only means something inside its offer. The static dispatch
  path in `turnstone/src/app/command_invocation.rs` checks a session, pane,
  graph and member observation but excludes contextual actions.
- `turnstone/src/shell/research_notes.rs` also requires the original visible
  Inspector and its current DOM admission before clipping. Copying a button's
  callback to a margin would break this test. The offer is process-local.
  `turnstone/src/app/node_arms/app_browser_command_target.rs` retains requested
  scale separately because the engine can bound or quantize the applied value.
- `cambium/crates/cambium/scenes/scenograph/src/lib.rs` already separates
  SourceBinding from Reading (kind, key, value, sort, filter and group).
  A projection query is one source for a live reading, not a generic
  subscription or authorization protocol. In
  `cambium/crates/cambium/sprigging/src/lib.rs`, Leaf has paint and semantic
  hooks but LeafEvent and LeafAction are placeholders. Interactive custom
  geometry needs input and semantic action routing as well as drawing.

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

Related work: desktop title bars (`cambium/design_docs/cambium_docs/implementation_strategy/2026-12-05_mere_title_bar_plan.md`)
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

### Opera Presto: one action vocabulary, several ways to compose it

**Finding, 2026-12-14.** The [Opera 12.16 Linux distribution](https://get.opera.com/pub/opera/linux/1216/)
ships four relevant files under `share/opera/ui/`: `standard_keyboard.ini`,
`standard_mouse.ini`, `standard_menu.ini` and `standard_toolbar.ini`.
Reload occurs across all four. The Windows/Unix keyboard entries distinguish
F12 opening Quick Preferences by name from Shift+F10 requesting the context
menu. The menu and keyboard files both compose marking a message read with
selecting the previous unread message. The toolbar combines Back with a
history menu. These are shipped configuration examples, not runtime tests.

**Reading for C1, C2, C3 and C6.** Offer small editable combinations without
requiring a script or opening a circuit editor. Operators below identify
the historical examples; the proposed semantics are ours.

| Opera pattern | Proposed representation |
| --- | --- |
| `A & B` | Sequence. Wait for the required outcome of A before B; use C2 for typed values and D7 for optional failures. |
| `Stop \| Reload` | Ordered alternatives. Pick the applicable offer before dispatch. Label, icon, accessible name and activation must agree. |
| `A > B > C` | Cycle. Derive the next choice from the current reading so changes made elsewhere remain visible. |
| `Back + menu` | Primary action with an independently accessible secondary menu. Opening history must not also navigate. |

Reuse one saved definition across placements. A direct binding can name a
specific menu or request a context slot whose provider the person selects.
Keep placement-specific gestures separate from the underlying command.
Test a load ending between press and release: a stale Stop must not become
Reload. Refusal or uncertain completion must never trigger the next
alternative. Check the same composition from a key, gesture, menu and
button wherever applicable.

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

### C1a. Readings and context bindings

**Design proposal from the four Turnstone studies.** Compose eight things:
reading, command, context binding, preset, input binding, widget, surface and
provider. A reading describes what can be observed. A context binding
selects what it is about. An input binding maps an event to a request.
An input device need not exist for a meter to follow its subject.

| Lifetime | Reading | Command |
| --- | --- | --- |
| Declaration, durable | Qualified identity, subject type and cardinality, value schema, units or frame, update contract | Semantic ID, subject roles, arguments, result and effect from C1 |
| Offer, live | Admitted publisher, subject, revision, supported cadence and disclosure | Current owner, subject, offer-local action, fields, eligibility and opaque target |
| Use, transient | A snapshot or subscription yielding observations with revision, freshness and provenance | An invocation against witnessed subjects, validated by the owner |

Share identity, schema references and resolution conventions with Hest.
Keep observation separate from invoking a getter. Adapt Cambium's record
and action publications at the host boundary. A record can group multiple
readings and commands; a surface can also publish readings without any
record actions. Do not infer a stable field from translated section text.
An owner without stable declarations remains usable in the live Inspector;
it must not accidentally make an offer index pinnable. A replacement menu
changes presentation without rebinding the commands it presents.

Keep three graphs distinguishable. The domain graph supplies subjects.
The personal interface graph describes what follows, displays, offers,
occupies or responds to what. A C8 execution graph is a validated program.
Reusing Mere's editing and projection machinery does not merge their write
scopes. A recipe can reference a domain subject through a local binding;
it cannot make the subject part of an exported UI definition. Editing a
coordination link is not a domain assertion or a new resident watch.

Model each context binding as a named role, origin, selector, expected type,
cardinality and sampling rule. Resolve subject, source and destination
independently. Follow focus continuously for display, capture the subject
at interaction start and revalidate before commit. Latch the pointer hit
before a menu obscures it. Changing keyboard focus to the widget must not
make the widget its own subject. A closed fixed pane is unavailable, not
an instruction to use the nearest surviving pane.

For zoom, bind the same compatible presentation to the current page,
its graph camera, a fixed pane, the hit subject or a comparison group.
Require compatible scale semantics or an explicit conversion. Show mixed
values as mixed; freeze membership for a gesture and surface partial results
per camera. Never treat equal numeric types as proof that two units agree.
Show requested, pending and observed applied scale as distinct. An engine
clamp is an observation, not a second request. A group cannot claim atomic
success unless the owning host provides a transaction.

A clock, presence indicator, waveform and reference count have different
delivery needs. Distinguish snapshots, latest-value streams and ordered
events. Support bounded sample windows for instruments and explicit gaps
for missed events. Unsubscribe on rebind, disposal or revocation and discard
late values from prior generations. Clear inaccessible cached data. Keep
empty, loading, redacted, absent, failed, stale and zero distinguishable
without disclosing the existence of a protected subject.

**Done when:** one binding editor handles all five zoom contexts and
independent clipping roles. Switch focus away and back during a gesture,
replace the owner, reorder its action list, revoke a read, then deliver an
old sample. Neither a stale write nor a previous subject's value survives.
Display a read-only instrument without manufacturing a command.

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
successful, validated results or explicitly marked D7 substitutes, never
to admission, queuing or display text.
Values retain disclosure limits across host and script boundaries. Extending
a local result does not extend Chirograph's wire contract implicitly.

**Failure policy (D7).** Check required dependencies and typed fallbacks
before dispatch. A required failure stops dependent work and reports the
completed prefix. An optional step names the recoverable outcomes it handles.
Supply an explicit value of the output type or an absent value to an optional
port. Mark the value as substituted in the inspector and trace. The default
must itself be available and permitted. Never fabricate a host success,
proceed on lost authority or treat cancellation as a recoverable miss.

| Observation | What follows |
| --- | --- |
| Optional lookup has no match | Use the checked fallback, identify the source step and continue. |
| Lookup would need a forbidden read | Respect the refusal. An optional wire conveys no authority. |
| Confirmed edit, then a required step fails | Show what committed. Offer grouped undo or compensation only where the host declares support. |
| Host disconnects after consequential dispatch | Suspend that run for reconciliation. Neither a fallback nor a replay can determine whether the effect happened. |
| Host provides an atomic group | Confine commit or abort to that declared transaction. A group spanning independent hosts cannot claim this by composition. |

**Done when:** construct, name, reopen, edit and run a sequence from the UI
with a typed result consumed by another step. Reject invalid wiring before
side effects. Exercise delayed results, cancellation, refusal after a
successful step, permission loss and a provider replacement during execution.
Reject an incompatible fallback before starting. Kill the caller after
dispatch but before acknowledgement; reopening must not repeat the effect.

### C3. Library, settings and binding resolution

**D6.** Mere persists the editable definitions and relationships. A host
publishes a live projection of offers; joining by stable identity supplies
current availability without copying grants into the graph. An edit is
submitted to its owning layer and reprojected, never independently saved
by the list, visual editor and graph browser. Keep any settings-store
references to a graph revision distinct from the relationships it contains.

| Layer | Examples of what the editor addresses |
| --- | --- |
| Personal | Collections, saved commands, icon preferences and portable recipes |
| Application | Product-specific defaults, compatible providers and overrides |
| View | An intentional arrangement for one view, distinct from the active focus |
| Device | Hardware bindings, platform adaptations and device-local attention |

Display the source layer, effective value and effect of clearing an override.
Scope is not consent to sync. Replicate only what the existing movement
policy admits. Importing an arrangement on another device cannot install a
provider, acquire a grant or revive an armed recorder.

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

**D4.** Register interaction steps with target roles, permitted phases and
preconditions. A caret move takes a unit, direction and selection policy. A
drag session has an owner and begin, update, commit or cancel steps. Expose
these in the command library and binding editor. A release without a matching
press must not affect an unrelated capture. Drivers translate raw samples to
steps; during replay choose one entry level, then observe the lower levels
rather than injecting the same operation twice.

**D5.** Keep a bounded, device-local ring of redacted steps and outcomes.
Redact before insertion, including free text, composition, URLs, argument
values, secrets and private names. Show eviction and dropped events.
Detailed recording, snapshots and replay each require explicit arming;
display scope and an active indicator, offer stop and clear, and reopen
disarmed. Trace inspection does not dispatch. Explicit driver replay uses
a test context or fresh host checks for real actions. The local history
is distinct from a durable effect journal: clearing it cannot make a
previously dispatched request safe to send again.

In the appropriate capture tier record the route, window and mount, control occurrence, semantic operation,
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
values and a deferred operation that never completes. Overflow the ring,
clear it and restart. Check that no unarmed snapshots, raw samples or
replays occur and that paired steps retain their original control.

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

### C6a. Compose and inspect in place

**Design proposal.** Customize mode selects a UI object without activating
it. The same inspector can be opened from a keyboard, an accessibility
action or the library. Ask what it shows, what it follows, what it can do,
what other presentations fit and where else it is used. Show resolved
examples alongside editable rules. Distinguish changing this placement
from changing its reusable definition. A preview must be reversible and
must not issue domain commands.

**From Inspector to margin.** Take the declaration for clipping to Knot
and place it beside the reading. Choose a source rule (such as the active
selection) and a destination rule (the current research note, one pinned
destination or ask each time). Show the resolved destination or why it is
unavailable. Choose visibility, presentation, optional bookplate and chord
independently. A shortcut can address the same recipe without depending
on the original Inspector remaining open.

Extract the shared owner validation, not the old Inspector admission.
A new placement or chord must obtain a fresh offer for its own live
invocation context. Preserve the Inspector's visibility checks on its
path. Validate source selection, document session, source generation,
destination admission and current permission again after any prompt.
Refuse a stale offer instead of sending the clip elsewhere. The destination
remains the authority on insertion. Export only reviewed definitions and
parameter slots. Require the recipient to bind private destinations locally.
Inspect the serialized export for note addresses, passage content, owner
targets, session identifiers, recent activity, credentials and grants.

**Coordination.** Represent links between published channels and receiving
roles separately from layout. Give each link a source, destination,
compatible transformation, lifetime and clear behavior. Keep attention,
emphasis, filtering, selection, navigation and history distinct. Propagate
one origin and revision through a change; suppress echoes and reject
unresolved cycles. Withdraw only that link's contribution on disconnect.
Apply presentation-only changes as a layer over the current source, not a
saved copy to restore. If new work arrives while tuned, clearing the dial
must reveal that work rather than undo it. A change to a projected layout
must not become an input to an unrelated spatial circuit.
A persistent arrangement can remember the link without remembering the
person, selection or live signal last seen through it.

| Study supplied by the design review | Reusable part | Observable behavior in the composed environment |
| --- | --- | --- |
| Landfall | Neighborhood and activity landscape | Hosts the composition. Contributor emphasis changes the projection without changing membership or stored positions. |
| Concertina | Reading binding along the left edge | Keeps its reading position and history; marks relevant passages independently of navigation. |
| Shortwave | Contributor dial | Publishes the tuned contributor to chosen receivers, without moving focus to that person's work. |
| Loom | Relationship instrument | Opens between exactly two selected subjects. Uses the contributor signal to rank paths without asserting new relationships. |

**Expression.** Preserve the behavior of a dial, a directly manipulated
spatial object, an editorial reference, an ambient indicator and a checkbox.
Do not force all five into one geometry. Use Cambium for semantic targets,
focus, action routing and accessible names. Extend Sprigging's event and
action bridge for custom hit regions, local capture, cancellation and
semantic output. Keep animation, interpolation, raw motion and transient
composition inside the instrument. D4 makes meaningful steps addressable;
it does not turn every sample into a dispatch. An icon identity need not
be drawn inside a typographic reference. Preserve C5 and the title-bar
requirements on actual toolbar buttons.

**Done when:** independently place the four parts. Tune to Jo and back;
observe highlights, marks and path ranking change and clear. Compare the
page, visit history, selection, stored coordinates and domain revisions
before and after tuning. Disconnect one receiver and show the others
still follow. Reduce the pair to one selection and retire the pair offer.
Repeat from the keyboard with motion reduced. Move the clip action, close
the original Inspector, change the note during a prompt and verify refusal.
Import the recipe under another identity and verify that it cannot read
the original selection or write to the original destination.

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

### C8. Nested programs and their spaces

**Reading from D6, not a new language ruling.** A command can have a
program behind it. A chain is the linear case of a functional circuit.
A script has declared ports even when its internals are opaque to the editor.
A compound node exposes a small signature at its boundary. Opening it shows
the definition or a particular invocation; make the distinction conspicuous.

| Record | Identity and contents | What can change it |
| --- | --- | --- |
| Definition | Program ID, immutable revision, typed input and output ports, nodes, wires, fallback policy and referenced child revisions | An authored edit creates a new revision. |
| Execution plan | Definition revision, resolved schemas, explicit data dependencies, effect order, required capabilities and resource bounds | Validation and lowering, not camera position or display order |
| Instance | Parent run, call site, instance path, pinned revision, activation and step correlations, per-instance state | An admitted invocation, host results and cancellation |
| Spatial observation | Source, coordinate frame, field or feed revision, tick or cursor, value and validity | A declared source publishes a new sample. |
| Projection | View and instance path, visible members, folds, layout, selected time and overlays | Viewer edits; camera and focus remain local. |

A Mere relation does not execute merely by existing. Lower only declared
program nodes and typed wires. Resolve child signatures and expand their
dependencies before detecting cycles, including those hidden across a
boundary. Reject zero-delay cycles and recursive expansion without a bound.
An event arriving on a later tick is a new activation, not a back edge in
the current DAG. Give external effects an explicit ordering dependency.
Reuse pure results only with matching input revisions, scope and authority.
A redraw, a cache miss or an inspector request must never schedule a write.

For resident execution use Servitor's run identity and gate at the host,
rather than importing a scheduler into Hest. Keep the execution plan
distinct from GB4's advisory guidance. Correlate requests by the existing
(run ID, step, attempt, binding generation) tuple plus the instance path for
inspection. A late reply to a replaced child must not complete its successor.
Turnstone's existing resident log omits action payloads; do not treat it as
a value cache. A resumable circuit needs an admitted checkpoint or must
reacquire its inputs and revalidate before resuming. Local UI operations
need not start a resident. Hosts retain their own command handlers. A command submitted by
a guest is a request subject to live checks. Persist intent before a
consequential dispatch and reconcile uncertainty on recovery. Parent and
child receive only their own admitted scope. A circuit edit cannot change an
already running version. A fresh version needs fresh checks.

**Proposed spatial contracts, subject to the open questions.** A feed
publishes ordered records with a source revision, cursor and gap indication.
Declare whether the consumer needs every event or just the latest sample;
an overflow cannot silently turn one into the other. A field samples a
value or membership in a named frame at a particular simulation tick.
A portal connects named boundary ports across instance paths with a type,
direction and timing rule; navigation through a portal is a separate action.
A portal carries neither a global object pointer nor an inherited grant.

Treat the input event sequence, simulation tick, circuit activation and
presented frame as different clocks. The inspector should label which
sample an activation consumed and which frame first showed its result.
For any executable region declare overlap precedence or combination, entry
and exit policy, boundary tolerance and source of motion. Differentiate
a document-space move from a camera move. Record the resolved membership
transition, not a guess reconstructed later from screen coordinates.
Keep projection-only responses separate from petitions that change truth.
Use existing watch and cascade budgets for admitted resident watches;
physics updates must not recursively drain a new cascade during rendering.

**How to read a space.** Keep four questions answerable at any selection:
Which definition is this? Which invocation and tick am I seeing? Why did
this value change? What can it affect? Show the path from a source through
port, transform and nested boundary to the consumer and any host request.
A value can be pending, supplied, substituted, stale, redacted or absent;
an invisible value isn't necessarily zero. A projected copy navigates back
to the original identity. Distinguish editing, inspecting a live instance
and viewing a recorded moment in labels, keyboard navigation and the
accessibility tree, independently of color and motion.

**Done when:** instantiate the same child twice under different scopes;
observe independent runs and default substitutions. Edit the child while
one run awaits a result. Demonstrate a trace from an outer input to the
correct inner instance and back. Reject a hidden cycle, stale child schema
and attempted privilege increase. Fold, pan, relayout and reopen the editor
without an extra invocation. Repeat from a keyboard and a linear inspector
without requiring spatial vision. Exercise feed gaps, simultaneous field
membership, boundary jitter, cancellation and a portal to a closed instance.
A display refresh at another rate must not duplicate an effect.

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
- 2026-12-14: D4 to D7 recorded. Extended binding, diagnostic, Mere and
  failure contracts; distinguished executable circuits from advisory
  procedures and view folds. Runtime work remains planned.
- 2026-12-14: Compared the four-study proposal with the current Inspector,
  scene readings, clipping and custom paint paths. C1a and C6a describe
  the proposed composition contract and its acceptance checks.
- 2026-12-14: D8 identifies Opera Presto. Checked the shipped keyboard,
  gesture, menu and toolbar definitions and separated choice from recovery.
