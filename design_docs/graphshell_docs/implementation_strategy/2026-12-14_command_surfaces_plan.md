# Commands, readings and customizable surfaces across the stack

**Status: in progress, 2027-01-01.** D1 to D48 record the rulings.
[Making commands from History](#c8a-make-a-command-from-history) is a design.
[Owner declarations](#c1b-publish-meaning-once) are in use for Graphshell address actions and Turnstone controls.
Turnstone ships [button authoring](#c6c-author-buttons-and-groups) and
[block-based panes](#c6d-block-based-panes-and-saved-queries) on native
and web. The Turnstone plans in `design_docs/` cover the retained editors
(`2026-12-30_personal_controls_plan.md`) and the independent panes,
target choices and local workflow editor
(`2026-12-31_command_workspaces_plan.md`). These product changes do not complete
[composable interfaces](#c6e-composable-interfaces).
Incipit runs linear entries. The local workflow evaluator in Turnstone
does not extend Incipit's execution contract. C2, C7 and C8 also cover
other hosts, mod installation, spatial observations and resident runs.
The checks below are acceptance criteria, not a report of passing tests. A button, menu, shortcut, omnibar
or mod should be able to invoke the same operation. A person can also
choose [what an instrument shows and follows](#c1a-readings-and-context-bindings)
and [how it connects to other surfaces](#c6a-compose-and-inspect-in-place).
The [zoom dial](#c6b-zoom-dial-acceptance) tests these contracts alongside
the four-study composition and the [product checks](#adoption-and-acceptance-by-owner).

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
  D15 to D17 below settle the nested runtime, spatial triggers and editor.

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

- **D9. Scope and acceptance (Mark, 2026-12-14).** Applies D4.
  “keep the full scope, use the zoom dial as an acceptance test.”
  The dial exercises the shared interaction contract. It does not replace
  the other instruments, authoring tools, coordination or program design.

  Links: area The stack · draws on command-surfaces D4 · summary Keep the full command surfaces scope and use the Turnstone zoom dial as an acceptance test

- **D10. Reading and context identity (Mark, 2026-12-14).** Refines D1.
  “Give published readings stable keys. Allow inline context rules and let people name and reuse them when useful. Keep undeclared values live-only. (Recommended)”

  Links: area The stack · amends command-surfaces D1 · summary Give published readings stable keys and support inline and named reusable context rules

- **D11. Competing inputs (Mark, 2026-12-14).** Refines D6.
  “Connect explicitly. Allow multiple inputs only when the receiver declares how to combine them; otherwise show a conflict. (Recommended)”

  Links: area The stack · amends command-surfaces D6 · summary Require explicit links and a receiver-defined rule for combining inputs

- **D12. Customize and undo (Mark, 2026-12-14).** Refines D3 and D6.
  “Inspect without activating. Enter Customize explicitly, preview in place or in the full editor, and undo one applied edit in its selected scope. (Recommended)”

  Links: area The stack · amends command-surfaces D3, command-surfaces D6 · summary Separate inspection from activation and undo one applied customization in its selected scope

- **D13. Instrument behavior (Mark, 2026-12-14).** Refines D4.
  “Hosts and admitted extensions can own drawing, hit regions and local motion. Require accessible equivalents and host-validated actions; keep raw input local. (Recommended)”

  Links: area The stack · amends command-surfaces D4 · summary Let admitted instruments own drawing and local interaction while hosts validate actions and require accessible equivalents

- **D14. Page zoom gesture (Mark, 2026-12-14).** Refines D9.
  “Snap to the 17 steps, preview on the dial, and apply once on release. (Recommended)”

  Links: area The stack · amends command-surfaces D9 · summary Preview the existing Turnstone page zoom steps on the dial and apply once on release

- **D15. Execution owner (Mark, 2026-12-15).** Refines D6.
  “The host runs typed wiring. Use admitted Lua or Wasm for custom nodes and Servitor for resident runs. Local controls work without a resident. (Recommended)”

  Links: area The stack · draws on graph-behaviors D2, mod-projects D2 · amends command-surfaces D6 · summary Evaluate typed circuits in the host with admitted script nodes and Servitor for resident runs

- **D16. Spatial triggers (Mark, 2026-12-15).** Refines D15.
  “An authored rule names which causes count, including a drag, physics or a query change. Only matching transitions may request a host action. (Recommended)”

  Links: area The stack · amends command-surfaces D15 · summary Require an explicit transition and cause match before a spatial rule may request an action

- **D17. Nested editor (Mark, 2026-12-15).** Refines D3 and D6.
  “Open children in place or in a linked pane. Show the instance path and distinguish Edit definition, Inspect run and Replay, with a matching list view. (Recommended)”

  Links: area The stack · amends command-surfaces D3, command-surfaces D6 · summary Navigate nested programs in place or in linked panes with distinct edit inspection and replay modes

- **D18. Visual edit ownership (Mark, 2026-12-16).** Refines D6 and D12.
  “One owner per definition: personal edits save to Mere; project edits write TOML under a tracked project folder (extending authoring.rs beyond src/ and fixtures/) with an open-time file hash guard and explicit Promote or Fork between scopes (Recommended)”
  Personal overrides never rewrite a package. Opening a project file records
  its base digest and surfaces a conflict if disk edits occurred meanwhile,
  independent of `last-good/`. Moving a definition between personal Mere
  storage and a mod project requires an explicit Promote or Fork.

  Links: area The stack · draws on mod-projects D9, mod-projects D29 · amends command-surfaces D6, command-surfaces D12 · summary Save personal edits to Mere and project TOML under tracked mod folders with open-time file guards and explicit Promote or Fork

- **D19. Surface slots and isolation (Mark, 2026-12-16).** Refines D1 and D13.
  “Both additive region slots (so multiple mods stack) and whole-surface replacement slots for menus, palettes, inspectors, and secondary toolbars, run as pure declarative providers (log + caps only, host-clipped below trust sheets), keeping primary nav, trust, permissions, caption controls, and reset host-owned (Recommended)”
  A person assigns whole-surface providers and orders or disables stacked
  region contributions. Slot providers run without network or ambient I/O
  and cannot occlude Surface-Anchored trust or permission sheets.

  Links: area The stack · amends command-surfaces D1, command-surfaces D13 · summary Support pure declarative region and whole-surface slots clipped below trust sheets while keeping primary chrome and recovery host-owned

- **D20. Toolbar multiplicity and subject binding (Mark, 2026-12-16).** Refines D10 and D12.
  “Protect one non-replaceable primary navigation row under Turnstone D34 (top or bottom) and allow additional named toolbars to dock at any window or pane edge with explicit C1a subject bindings and a visible target label whenever bound away from active focus (Recommended)”
  The primary row keeps its D34 responsive order and location and trust
  budget. Secondary bars carry an explicit C1a context rule and identify
  pinned targets visibly so actions are never misread as acting on the
  active address.

  Links: area The stack · amends command-surfaces D10, command-surfaces D12 · summary Keep one protected primary navigation row and let named secondary toolbars dock with explicit C1a subject bindings and pinned-target labels

- **D21. Icon tools and decode bounds (Mark, 2026-12-16).** Refines D2 and D9.
  “Full scope: selection, deterministic generation, parametric shape-and-layer composition stored upstream over palette slots 0 to 10 (reserving slot 11 HOST_SEAL_ENTRY for host seals) with <14px / 14..32px / >=32px previews, external editor handoff for freehand paths, and W2-bounded import compiled to slot parameters (Recommended)”
  Stored customizations retain structured parameters rather than decoded
  RGBA bytes (Iconography G5), keep slot 11 (`HOST_SEAL_ENTRY`) unreachable
  to non-host marks, enforce W2 op, segment and `Call` caps on IconVG
  decode, and leave Chirograph's wire contract unchanged.

  Links: area The stack · amends command-surfaces D2, command-surfaces D9 · summary Author and import icons as slot-bound parameters over slots 0 to 10 with three-arm previews external freehand handoff and W2 decode limits

- **D22. Extension instrument sandbox (Mark, 2026-12-16).** Refines D13.
  “Keep in-process Leaf for host Rust code (with a host-enforced outer clip and balanced clip-stack check on Path-A splices), and run extension instruments via a host GuestLeaf backed by a pure WIT world returning 1 MiB-capped Scene hit/a11y regions plus VectorSheet or validated PaintCmd batches budgeted off the synchronous paint pass (Recommended)”
  Host Path-A splices cannot escape their layout box or underflow the clip
  stack. Extension instruments never run native callbacks on the UI thread;
  `GuestLeaf` caches the last admitted output and routes hit and AccessKit
  actions under guest budgets off the synchronous paint and accessibility
  passes.

  Links: area The stack · amends command-surfaces D13 · summary Isolate extension instruments behind a pure WIT GuestLeaf and enforce outer clipping on Sprigging Path-A splices

- **D23. Pure guest determinism, fuel metering and web execution (Mark, 2026-12-16).** Refines D15.
  “Keep wasm32-wasip2 compatibility by virtualizing wasi:clocks to the circuit or frame tick and deterministically seeding wasi:random per activation on pure UI and C8 worlds, meter by deterministic fuel plus table/instance caps (watchdog as outer guard), and run admitted Wasm mods on web via guest_runtime_plan D1/D4/D5 Web Workers where supported (reporting D46 target reasons where unavailable) (Recommended)”
  Compatible `wasm32-wasip2` crates instantiate without leaking wall-clock
  timing or nondeterministic randomness, keeping C8 memoization and replay
  sound and avoiding Pulley or frame-load deadline flakes. For the WASI
  distinction between secure and seeded draws see
  [W7](2026-12-17_wasm_components_plan.md#w7-host-the-released-wasi-interfaces).
  Web builds use
  terminable workers with load-time memory maximums where supported and
  report `mod-projects` D46 target reasons otherwise.

  Links: area The stack · draws on guest-runtime D1, guest-runtime D4, guest-runtime D5, mod-projects D46 · amends command-surfaces D15 · summary Virtualize clocks and randomness for wasm32-wasip2 pure worlds meter with deterministic fuel and use Web Worker guests on web

- **D24. WIT command contract and reading taint (Mark, 2026-12-16).** Refines D1, D10 and D15.
  “Add a Hest-aligned WIT command and reading interface (namespace:name, versioned CBOR payloads, offer/target token, typed result, and host-bound reading slots or taint checks that refuse passing private readings to ungranted external origins), retiring kebab-case action-envelope once app-core migrates (Recommended)”
  [Wasm components D6](2026-12-17_wasm_components_plan.md#decisions)
  changes the payload choice to typed WIT. Wasm participants, UI slot
  providers and C8 custom nodes share Hest's operation naming, target
  revision checks and optional typed results. Private readings stay bound in host display slots
  or taint-checked tokens so a guest cannot exfiltrate them through
  external-effect URLs or arguments.

  Links: area The stack · amends command-surfaces D1, command-surfaces D10, command-surfaces D15 · summary Replace kebab-case JSON action-envelope with a Hest-aligned WIT command and taint-checked reading contract

- **D25. Settings scopes and wgpu-free input contract (Mark, 2026-12-16).** Refines D4 and D6.
  “Map C3's four editor layers directly onto surface-api SettingScope (Persona, Application, SessionDataspace for live view or ArtifactEntity for portable arrangement, Device) with SettingMovement rules, and put one canonical wgpu-free KeyChord and interaction-step vocabulary in hest (serde-only) below cambium (Recommended)”
  C3 reuses `surface-api` and `world.wit` scopes and movement rules rather
  than introducing a parallel layer enum, and `hest` supplies one
  `serde`-only chord and interaction-step representation shared by Cambium,
  Turnstone, Knot, Woodshed and Isocosm without pulling in `wgpu` or
  `winit`.

  Links: area The stack · amends command-surfaces D4, command-surfaces D6 · summary Align C3 layers with SettingScope and house canonical wgpu-free KeyChord and interaction steps in hest

- **D26. One workflow, multiple editors (Mark, 2026-12-21).** Refines
  D2, D3 and D17. “yeah, i agree with the recommendations on all four.”
  On authoring: “One workflow, multiple editors (Recommended). Use a list
  for simple chains, a wiring view for branching, joins and reusable
  children, and TOML for either. Expose the same run in all three.”

  Links: area The stack · draws on command-surfaces D2, command-surfaces D3, command-surfaces D17 · plans command-surfaces C2, command-surfaces C8 · summary List, wiring view and TOML edit one program and inspect the same run.

- **D27. A running invocation keeps its program revision (Mark, 2026-12-21).**
  Refines C8 and pane-workspace D10. Second of the four accepted
  recommendations: “Pin each run to its original definition (Recommended).
  New calls use the new version. Let old work finish only while its
  original providers, targets and permissions remain valid.”

  Links: area The stack · draws on command-surfaces D15, pane-workspace D10 · plans command-surfaces C8 · summary Keep program and child revisions fixed for a run while rechecking the original live bindings and permissions.

- **D28. Install or copy a shared definition (Mark, 2026-12-21).**
  Refines D18 and C7 for workflows and pane recipes that need no new
  code. “Install or copy (Recommended). Install a declarative mod through
  the existing loader, or copy the editable definition under a new local
  identity. Preserve required provider references either way.”

  Links: area The stack · draws on command-packs D1, command-surfaces D1, command-surfaces D18, command-surfaces D26, pane-workspace D5 · plans command-surfaces C7 · summary Install a declarative mod or own a local copy while preserving provider requirements.

- **D29. Author a button or group in place (Mark, 2026-12-30).**
  Refines D2, D12 and D13. Mark asked about “their contour, their shape,
  scripting them, and even making new buttons by pairing them with scripts
  and commands and things.” On separating the command from the button,
  duplicating and editing it in Customize and shaping a group as a unit:
  “Yeah, I like that. Let's fold that into the command surfaces plan.”

  Links: area The stack · amends command-surfaces D2, command-surfaces D12, command-surfaces D13 · plans command-surfaces C6c · summary Author reusable buttons and groups independently of the commands they present.

- **D30. Adjustable shapes for ordinary buttons (Mark, 2026-12-30).**
  Refines D29 and applies D13. “Stick to adjustable shapes for ordinary
  buttons. Leave freeform outlines to custom controls.”

  Links: area The stack · draws on command-surfaces D13, command-surfaces D21 · amends command-surfaces D29 · plans command-surfaces C6c · summary Adjust a standard button shape with parameters and reserve freeform outlines for custom controls.

- **D31. One group with independently operable regions (Mark, 2026-12-30).**
  Refines D29 and applies D13. “Draw one outer shape and divide it into
  independently clickable regions, with simple rows and columns as presets.
  Each region stays keyboard accessible. (Recommended)”

  Links: area The stack · draws on command-surfaces D13, command-surfaces D30 · amends command-surfaces D29 · plans command-surfaces C6c · summary Divide one outline into regions with independent pointer, keyboard and assistive actions.

- **D32. Rebind secondary gestures on the primary row (Mark, 2026-12-30).**
  Refines D20 and D29. On Turnstone's protected row, Mark chose option
  3, “Also let me reassign secondary gestures on the built-ins, keeping
  their original menus accessible another way.” Mark: “3, they are still
  available through commands/palettes.”

  Links: area The stack · draws on command-surfaces D4, command-surfaces D19 · amends command-surfaces D20, command-surfaces D29 · plans command-surfaces C6, command-surfaces C6c · summary Keep primary navigation and state cues while allowing secondary gestures to change and retaining the original menus as palette commands.

- **D33. Write a named command in the button editor (Mark, 2026-12-30).**
  Refines D2, D12 and D29. “Let me write or edit a script right there.
  Save it as a named command that other controls can use. (Recommended)”

  Links: area The stack · draws on command-surfaces D18, command-surfaces D27, command-packs D10 · amends command-surfaces D2, command-surfaces D12, command-surfaces D29 · plans command-surfaces C6c, command-surfaces C7 · summary Author a script in Customize and reference its named command from buttons, menus and shortcuts.

- **D34. Compose panes from indexed blocks and saved queries (Mark, 2026-12-30).**
  Refines D3, D12 and D29. Mark: “settings should be searchable” and
  “Let's fold the block-based panes and saved queries into the command
  surfaces plan too.” Settings is the default arrangement of live blocks.
  A saved query can fill a whole pane or sit among hand-placed blocks.

  Links: area The stack · draws on command-surfaces D10, command-surfaces D18, pane-workspace D3, pane-workspace D5 · amends command-surfaces D3, command-surfaces D12, command-surfaces D29 · plans command-surfaces C3, command-surfaces C6d · summary Compose searchable panes from reusable blocks and live queries over the same catalog.

- **D35. Settings search scope (Mark, 2026-12-30).** Refines D34.
  Mark: "Search all available settings, including hidden ones. Offer
  “This pane” and a wider search across commands and blocks. (Recommended)"

  Links: area The stack · draws on command-surfaces D3, pane-workspace D3 · amends command-surfaces D34 · plans command-surfaces C6d · summary Search all available settings by default with narrower pane and wider library scopes.

- **D36. Use controls in search results (Mark, 2026-12-30).** Refines D34.
  “Show matching controls you can use right there, under their section
  headings. Let me expand the surrounding block or jump to its original
  location. (Recommended)”

  Links: area The stack · draws on command-surfaces D35 · amends command-surfaces D34 · plans command-surfaces C6d · summary Group usable matches under headings with expansion and navigation back to the source block.

- **D37. Hold the active result steady (Mark, 2026-12-30).** Refines D36.
  “Keep the active row in place until I leave it and any edit is settled.
  Update the rest live. (Recommended)”

  Links: area The stack · draws on command-surfaces D10 · amends command-surfaces D36 · plans command-surfaces C6d · summary Defer moving or removing the active result until both focus has left and its edit has settled.

- **D38. Personalize a saved query (Mark, 2026-12-30).** Refines D34.
  “Allow pins and exclusions within that query. Dragging out creates a
  separate placement of the same control; the query still follows its
  rules. (Recommended)”

  Links: area The stack · draws on command-surfaces D18, command-surfaces D29 · amends command-surfaces D34 · plans command-surfaces C6d · summary Keep pins and exclusions local to the query and give a dragged-out result a separate placement.

- **D39. Composable interfaces (Mark, 2026-12-28).** Refines D12.
  “i like the inspect → customize idea. let's flesh out composable interfaces more generally.”
  “Named properties plus scoped CSS for published parts, with structured layout and behavior editing (Recommended)”

  Offer the same customization model across applications. Owners publish
  the parts a person can style. Editing an arrangement or changing what
  a control follows or does uses structured operations. The field names,
  syntax and examples in C6e are proposals.

  Links: area The stack · draws on command-surfaces D12, command-surfaces D18, command-surfaces D19, command-surfaces D25, pane-workspace D5 · plans command-surfaces C6e · summary Customize published parts with named properties and scoped CSS and edit layout and behavior through structured operations

- **D40. Personal panes in the picker (Mark, 2026-12-31).** Refines D34.
  “List all of them in the pane picker and let me pin individual panes to the rail. (Recommended)”

  Links: area The stack · amends command-surfaces D34 · plans command-surfaces C6d · summary List personal panes independently of rail pins

- **D41. Follow or pin (Mark, 2026-12-31).** Applies D10 and refines D20.
  “Offer both Follow this pane and Pin this subject, with the target shown. Refuse if that target goes away. (Recommended)”

  Links: area The stack · draws on command-surfaces D10 · amends command-surfaces D20 · plans command-surfaces C1a · summary Distinguish a following pane from its pinned subject

- **D42. Workflow pane (Mark, 2026-12-31).** Refines D26.
  “Open a dedicated workflow pane from Customize or the palette, with the same placement options as other panes. (Recommended)”

  Links: area The stack · amends command-surfaces D26 · plans command-surfaces C2, command-surfaces C8 · summary Edit workflows in an independently placeable pane

- **D43. Publish meaning (Mark, 2027-01-01).** Refines D1 and D24.
  “persistent owner-published semantic definitions across the stack.”
  “(Recommended) Publish versioned, inspectable declaration data alongside the owner’s package or app. Use Hest’s shared types for commands and readings, reference WIT types, and let hosts inspect the data without starting a provider.”

  Links: area The stack · draws on stack-components D10, stack-components D12, wasm-components D6 · amends command-surfaces D1, command-surfaces D24 · plans command-surfaces C1b · stack · summary Publish versioned owner declarations for commands and readings as inspectable data, separately from live providers.

- **D44. Following an operation (Mark, 2027-01-01).** Refines D43.
  “(Recommended) Follow owner-declared compatible revisions within a semantic major version, checked against the saved subject, arguments, result and effect. Require an explicit migration for changed meaning or incompatible contracts.”

  Links: area The stack · draws on command-surfaces D1 · amends command-surfaces D43 · plans command-surfaces C1b, command-surfaces C2 · stack · summary Follow compatible meaning within one major after checking the saved contract; migrate incompatible changes explicitly.

- **D45. Sharing an operation (Mark, 2027-01-01).** Applies D1.
  “(Recommended) Let owners explicitly implement a common qualified operation when the full meaning matches. Keep specialized operations distinct, even if their labels or schemas coincide.”

  Links: area The stack · draws on command-surfaces D1, command-surfaces D43 · plans command-surfaces C1b · stack · summary Owners can implement one qualified operation by explicit agreement on meaning, never by matching labels or schemas.

- **D46. Offline explanation (Mark, 2027-01-01).** Refines D43.
  “(Recommended) Keep allowed, non-sensitive definition metadata with the saved reference for offline inspection and repair. Re-resolve availability, target and authority on every use. Respect removal and disclosure rules.”

  Links: area The stack · draws on command-surfaces D41 · amends command-surfaces D43 · plans command-surfaces C1b, command-surfaces C3 · stack · summary Retain only permitted explanatory metadata when a provider goes away; a saved binding cannot grant access.

- **D47. Select from History or record an example (Mark, 2027-01-01).**
  Refines D5 and D42. “Use permitted history when available and offer an explicit “Record example” for the next sequence, scoped to the panes and apps I choose. (Recommended)”

  Links: area The stack · draws on command-surfaces D5, command-surfaces D42, pane-workspace D18 · plans command-surfaces C8a · summary Build a draft from permitted history or explicitly record an example in chosen panes and apps.

- **D48. Keep the selection and offer its inputs (Mark, 2027-01-01).**
  Refines D47. “Show the steps I picked, suggest proven dependencies, and let me include them or supply an input instead. (Recommended)”

  Links: area The stack · draws on command-surfaces D47, command-surfaces D43, pane-workspace D14 · plans command-surfaces C8a · summary Preserve the selected operations and let the author include proven producers or replace them with typed inputs.

- **D49. A direct clip to a pinned note (Mark, 2027-01-02).** Refines D33 and applies D41.
  “Save once when I invoke the command directly with an exact selection and a pinned note. Review scripts, one-offs and ambiguous selections. (Recommended)”
  A workflow is a program, not a direct gesture. Clip and link still reviews both changes. The owner must recheck the source, pin, permission and revision even without a prompt.

  Links: area The stack · draws on command-surfaces D33, command-surfaces D41, turnstone:authoring-commands D3 · plans command-surfaces C6c · summary Only a direct invocation with an exact selection and a pinned destination can skip notebook review.

- **D50. Desktop settings in web search (Mark, 2027-01-02).** Refines D35 and D36.
  “Show usable controls plus searchable explanations for desktop-only settings. (Recommended)”
  A search hit can explain who owns a setting. That hit is not a disabled copy of the setting and cannot grant its authority to a saved query.

  Links: area The stack · draws on command-surfaces D35, command-surfaces D36 · plans command-surfaces C6d · summary Distinguish usable settings from explanations of settings owned elsewhere.

- **D51. Script arguments (Mark, 2027-01-02).** Refines D24 and D33.
  “Accept typed values where the command defines them. Reject unknown or unused arguments. (Recommended)”
  Check every call against its declared input before the first effect. At dispatch recheck the current offer and permission. An invalid percentage must not become a relative zoom or reset.

  Links: area The stack · draws on command-surfaces D24, command-surfaces D33, command-surfaces D43 · plans command-surfaces C6c · summary Validate typed command inputs and reject unused data before running a script batch.

- **D52. Browser file exchange (Mark, 2027-01-02).** Refines D33 and applies Turnstone authoring D3.
  “Also let me save back to the chosen file when the browser allows it, after checking for conflicting changes.”
  Open a note or script as a local draft. Let the user export a copy and, with a writable handle, explicitly save back. External files convey neither script grants nor authority to write a notebook. Keep desktop pairing separate.

  Links: area The stack · draws on command-surfaces D33, turnstone:authoring-commands D3 · plans command-surfaces C6c · summary Keep browser storage local and make external writes explicit, permission-bound and conflict checked.

## Findings

**2027-01-01, C1b.** [Hest](../../../crates/hest/src/declarations.rs)
admits packages and provider claims separately. The host supplies
the authenticated publisher, namespace and type check. A saved contract
keeps the qualified revision, provider rule, signature and a fingerprint
of publisher and meaning. A replacement catalog is checked even after
restart. A matching signature alone cannot establish compatibility.
The implemented compatibility test is deliberately exact for types,
effects, subject rules and reading units. It also requires an explicit
predecessor for a newer revision. A different contract needs review,
not silent adaptation. A missing provider and a withdrawn definition
have different disclosure consequences.

The [address package](../../../crates/graphshell-endpoint/wit/declarations.json)
travels beside its versioned WIT. A checked
[handler](../../../host/crates/graphshell/graphshell-host/src/handlers.rs)
can attach an operation to a 1.4 offer. Turnstone's
`src/controls/operations.toml` maps fixed keys on native and web.
Settings keep the saved contracts separately from targets and gestures.
The two clip choices name different operations even with identical
typed inputs. Portable workflow copies omit local provider pins and
cached explanations. Parameterized pane, script and pack identifiers
still need their own live owner. An unknown name never inherits a
declaration by label. Neither the private draft mailbox nor the
common-authoring ticket is part of a definition.

**2027-01-01, C8a.** In `turnstone/src/controls/workflows.rs` a trace
keeps program copies, step text and status. The session retains up to
twelve completed traces. A successful command request reports dispatch.
In `turnstone/src/app/notebook.rs` a clip starts a redacted transcript
entry and completes the pending entry. These are different sources.
The [authoring bridge](../../../host/crates/script/authoring-host/src/command.rs)
checks the original ticket and provider generation. The
[Knot receipt](../../../crates/chirograph/src/text_payloads.rs)
carries the call, revision and evidence flags. It contains no reusable
destination address. The [local draft channel](../../../host/ports/mere-resident/src/resident_reservoir/live.rs)
exposes revocable offers. None of these alone supplies the complete
history-to-workflow editor described below.

**2027-01-01.** [Hest registration](../../../crates/hest/src/menu/mod.rs)
replaces by ID. [Invocation](../../../crates/hest/src/invocation.rs)
carries ID, input schema, arguments and effect. These do not establish
semantic compatibility. In `turnstone/src/app/notebook.rs`,
`knot:clip-to-notebook` and `knot:choose-clip-destination` have the same
role, input, effect and receipt kind but different destination behavior.
[Handler offers](../../../host/crates/graphshell/graphshell-host/src/handlers.rs)
likewise share an address schema across distinct intents.

**2026-12-31.** The 2026-12-30 findings below predate Turnstone
`6cec8360` and `da440fd5`. Its retained editors share the control
geometry, keyed queries, inline Lua editor, pins and exclusions. Both
compass history menus have independent command IDs. The native authoring
feature dispatches the Knot operations with owner receipts. The browser
uses its own available commands, bounded scripts and IndexedDB. Its
private quotation is not a notebook write. The authoring-host bridge
uses a Hest offer and an Incipit ticket; its browser proposal workers
are not the generic C7 mod host.

Turnstone uses `controls::places` for the admitted picker, top-level
queries, opt-in pins and the dedicated workflow activity. A placed group
uses its original hit regions and member actions. For D41 the profile
stores rules and the rendered occurrence carries a target witness. Hosts
resolve it again before dispatch. Native zoom is per live Read session.
The browser has a retained reader and a local Knot owner of its own.
Its dial reflows one showing at the same 17 stops. A browser-local
clip returns a revision and citation receipt. Pairing for desktop review
and keeping a private quotation on the Map are separate choices.
See `turnstone/design_docs/2026-12-31_command_workspaces_plan.md` and
`turnstone/design_docs/2026-12-30_authoring_commands_plan.md`.

The local graph in `controls::workflows` is shared. D26's three views
edit stable sites, explicit wait edges, Boolean gates, selected inputs
and nested commands. Activation captures the complete reachable set.
Inspection distinguishes a dispatched request from the owner's result.
D28 copies are TOML definitions with a checked list of external commands.
A receiving host remaps internal references and supplies its own offers
and grants. This path does not install the external providers.

**2026-12-30.** In `turnstone/src/settings_pane/`, `arrangement.rs`
already moves, groups, hides and duplicates managed rows. The validator
in `arrangement/validation.rs` accepts only `turnstone.setting` for new
components. `view.rs` places eight other sections ahead of the managed
rows, from pack controls through site controls. `composition.rs` appends
scope, movement and mutability to each row label. Those are structured
fields in `cambium/crates/system/surface-api/settings.rs`, not search
terms to recover by parsing the rendered label. Its `SettingSpec` carries
a value but lacks a default for comparison. A “changed” filter needs
information from the owner, not a guess based on an empty field.

`knot-editor/crates/knot-document/src/readout.rs` uses Illume for outlines
and folds and Nematic for Djot rendering into Inker blocks. Turnstone
already depends on those tools. Cambium's `BlockEditor` accepts text
commands; its `composition::Composition` separates keyed components from
placement. A live settings block needs the latter even when its help
text uses the former.

[LiveViewRecord](../../../host/crates/graphshell/graphshell-host/src/live_view.rs)
binds a provider, scope and cursor to a
[ViewIntent](../../../host/crates/incipit/src/view.rs). Neither defines
the block catalog query in C6d. Keep the named query in the C3 library
and reference it from the pane rather than copying resolved rows into
view state.

**2026-12-30.** Turnstone builds its toolbar separately from its catalog.
`turnstone/src/app/command_pack_arms.rs` lists pack commands by ID and
runs them through the [pack host](../../../host/crates/script/command-packs/src/host.rs).
`turnstone/src/chrome_view/toolbar.rs` constructs items in Rust.
In `turnstone/src/chrome_view/history_button.rs`, `history_at` tests the
placed rectangle of each direction. Painting a curved seam alone would
leave the old rectangles deciding which history opens. The same file's
`open_history_menu` takes a direction and looks up a control. It does
not supply the independent palette entry required by D32.

**2026-12-28.** [Hest commands](../../../crates/hest/src/menu/mod.rs)
and [invocations](../../../crates/hest/src/invocation.rs) describe actions.
[Incipit](../../../host/crates/incipit/src/application.rs) checks versioned
roles, workspaces and live offers. Its current definition rejects unknown
fields. [Arrangement](../../../host/crates/incipit/src/forme/arrangement.rs)
has stable nodes and typed edges, and
[Platen](../../../host/crates/platen/platen/src/lib.rs) projects tiles.
C6e needs a part declaration and a way to trace a rendered occurrence
back to its definition. A command ID cannot identify which copy a
person picked. The C6e sample is outside today's application schema.

**2026-12-28.** Cambium's
`cambium/crates/cambium/control-tokens/src/lib.rs` describes typed tokens.
`cambium/crates/cambium/cambium/src/control_token_settings.rs` generates
`Application`, `LocalOnly` settings. Pelt's
`cambium/ports/pelt/desktop/appearance_tokens.rs` emits overrides on
`:root`. A narrower edit needs an explicit placement owner and a scoped
renderer. `cambium/crates/system/surface-api/settings/revisioned.rs`
guards a write to one setting by owner, domain and revision. That guard
alone cannot make a group of writes atomic. See
`cambium/design_docs/cambium_docs/technical_architecture/control-tokens.md`.

**2026-12-21.** The loader's [implementation types](../../../host/crates/script/document-host/src/mod_loader/loader/types.rs)
are Native, Wasm and Lua. Its [contribution list](../../../host/crates/script/document-host/src/mod_loader/loader/contributes.rs)
already distinguishes commands from panes. Neither declaration alone
activates a code-free recipe. D28 is a loader and editor target.

**2026-12-21.** [Incipit's application tests](../../../host/crates/incipit/src/application/tests.rs)
exercise entry requirements, type and ticket checks, provider replacement
and stopping on failure. The current `Entry.steps` and single pending
ticket do not yet implement a conditional join or nested invocation.
Turnstone's synthesis P7 and P12 test the difference between an admitted
request, a displayed kept version and an acknowledged evidence binding.

**2026-12-14.** Source paths below are relative to Graphshell unless prefixed
by another repository. Toolkit paths start with `cambium/`.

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
  restricts symbols and preserves labels. The root `emblem` crate is the
  IconVG codec. In `emblem/crates/pictograph/src/`, `grammar.rs` and
  `symbols.rs` supply contextual keys and symbols, `lib.rs` describes palette
  slots and size-dependent detail, and the optional `vello.rs` and
  `flat_icon.rs` paths produce Vello scenes and paint-list primitives.
- `cambium/crates/cambium/cambium/src/{command_surface,command_menu_bar,controls}.rs`
  already share menu data and provide reusable controls. Sprigging supplies
  custom paint leaves. The five contribution kinds in
  `host/crates/script/document-host/src/mod_loader/loader/contributes.rs`
  include commands and panes, but neither a widget definition nor a slot
  provider. A retained guest pane is not an editable control tree.
- `cambium/crates/system/surface-api/settings.rs` separates scope from movement.
  `mere/crates/system/pandect/src/application_settings_store.rs` distinguishes
  a missing chord override from an explicitly empty one. Preserve both.

- `cambium/crates/forme/uxtree/src/lib.rs` uses `DefaultHasher` in
  `node_id_for_path`. A path identifies a UI occurrence. Its hash is not
  a versioned identifier for an operation, reading or saved environment.
  `cambium/crates/cambium/cambium-winit-a11y/src/lib.rs` maps action requests.
  `cambium/crates/cambium/cambium/src/controls/text_input/command.rs` already
  distinguishes grapheme moves, selection, preedit, commit and cancellation.
- `genet/components/taproot/lib.rs` supports selectors and host-resolved
  geometry, including text drag endpoints. A surface family is not a pane ID.
  `cambium/crates/cambium/mandrake/src/lib.rs` advances scenarios on presented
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
- Curation's `scenograph/crates/curation/src/fold.rs` describes presentation folds.
  Folding a view cannot establish a sandbox or make an edge executable.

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
  record ID, title and detail sections. Its action module
  `cambium/crates/cambium/cambium/src/surface/actions.rs` offers choices,
  fields, explanations and an opaque owner target. In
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
- `scenograph/crates/scenograph/src/lib.rs` already separates
  SourceBinding from Reading (kind, key, value, sort, filter and group).
  A projection query is one source for a live reading, not a generic
  subscription or authorization protocol. In
  `cambium/crates/cambium/sprigging/src/lib.rs`, Leaf has paint and semantic
  hooks but LeafEvent and LeafAction are placeholders. Interactive custom
  geometry needs input and semantic action routing as well as drawing.

**2026-12-14, instrument review.**

- `ContextBinding::Follow` looks up another pane's published context in
  one hop. It does not resolve a network of links.
  `turnstone/src/app/page_zoom_display.rs` already shows the requested
  percentage alone when the engine cannot report the applied value.
  `turnstone/src/inspector_controls.rs` reads the request from the member
  and the applied value from the engine report.
- Sprigging's `Leaf::paint` can emit paint commands. Its `accessibility`
  hook contributes to a host-seeded node. A retained scene still needs a
  host to rasterize it. Neither a drawing nor an accessible node implements
  the gesture lifecycle.
- In `cambium/crates/cambium/cambium-winit-a11y/src/lib.rs` the control
  adapter accepts the root tree and maps Click, Focus and SetValue.
  `forest_publisher.rs` separately forwards tree and node targets.
  `cambium/crates/cambium/cambium-rootstock/src/frame/accessibility.rs`
  admits those same three actions. Increment and Decrement need both
  translation and admission on the control path. Turnstone already handles
  them separately for frames and documents in `turnstone/src/frame_a11y.rs`
  and `turnstone/src/shell/document_a11y.rs`.
- `turnstone/src/shell/appearance_receipt.rs` implements Mandrake's
  `Product` for Workshop. This is not a driver for a page control. A Click
  queued for a virtual button in `cambium/crates/cambium/mandrake/src/clicks.rs`
  exercises neither a captured drag nor an accessibility adjustment.
- Turnstone's `PAGE_ZOOM_LADDER` in `turnstone/src/app/node_arms.rs` has
  17 steps from 25% to 500%. Its in/out commands step from the **request**,
  refuse beyond the ends and schedule a session save on change. Livery's
  bounds in `genet/components/genet-documents/src/engines/livery.rs` are
  identical. Reaching the last step cannot demonstrate an engine clamp.
- `turnstone/src/session/web_facets.rs` restores finite `web.page_scale`
  requests. In `turnstone/src/shell/effects/`, `seed_page_scale.rs` and
  `replay_retained_page_scale.rs` pass a non-default request to the retained
  session via `apply_retained_page_scale.rs`. The engine test
  `livery_page_zoom_reports_requested_and_clamped_applied` in
  `genet/components/genet-documents/src/engines/tests.rs` checks 12.0
  requested and 5.0 applied. C6b requires this distinction in Turnstone.

**2026-12-15, execution and editing review.**

- Correction to the earlier reading: [dynamics grammar](2026-10-28_dynamics_grammar_plan.md)
  F203 to F205 settle the clock and point membership. In
  `host/crates/canvas/cartography/src/canvas/`, `coupling_trace.rs` exposes
  the field clock, membership and entry handler. `field_runtime_tests.rs`
  checks an inclusive boundary, pan and zoom, pause and reseed, graph swap
  and query-driven re-entry. The initial report does not call the handler.
  In the linked Seiche model, `CouplingMembershipCause` in
  `seiche/crates/conatus/seiche-model/src/coupling.rs` distinguishes
  field edit, query change, source change, movement and reset. Movement
  alone cannot distinguish a drag from solver motion. Dynamics C2 still
  owns general jitter, attached extents, footprint and swept-crossing policy.
- `crates/graphshell-endpoint/wit/world.wit` has eleven worlds, including
  `projection-relay`. Relaying a session does not evaluate a circuit.
  `eidetic/crates/servitor/src/run/tests.rs` exercises correlation and
  reconciliation. `turnstone/src/resident_runs.rs` stores bounded operation
  identifiers, not effect payloads. Those records cannot reconstruct the
  values on a wire for replay.
- `crates/graphshell-endpoint/src/relay.rs` keeps a failure's kind and
  whether it came from beyond the relay. The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
  R3 and R5 limit what an inspector can disclose about a mounted program.
- The [mod projects plan](2026-11-25_mod_projects_plan.md) D9 and D29 to
  D32 treat the project folder as the editing interface. In
  `turnstone/src/mod_projects/authoring.rs` a text diff and a last-good
  component serve different purposes. `turnstone/src/mod_projects/authoring_tests.rs`
  checks that rollback leaves source edits in place. Cambium's
  `cambium/crates/cambium/backstep/src/lib.rs` distinguishes undo of an
  in-memory draft from Mere's durable journal.
- `turnstone/src/chrome_view/navigation_menu.rs` offers top and bottom via
  `toolbar_bottom`. `turnstone/src/chrome_view/toolbar.rs` computes one
  row's native insets, address pressure and overflow. Tab edge selection
  is independent. `emblem/crates/pictograph/src/symbols.rs` lists eight
  authored symbols; `crates/chirograph/src/lib.rs` has only `ActionIcon::Named`.

**2026-12-16, sandboxing and contract audit.**

- `cambium/crates/cambium/sprigging/src/lib.rs` runs `Leaf` synchronously
  in process and lowers Path-A `PaintCmd` splices outside the page's
  overflow clip stack, expecting each leaf to clip itself without validating
  balanced `PushClip` and `PopClip` pairs. In
  `crates/graphshell-endpoint/wit/world.wit`, `block-guest` and
  `viewer-guest` now return typed scene and sheet values from pure Wasm
  components (Wasm components W3). The earlier CBOR observation predates W3.
- `host/crates/script/document-host/src/mod_loader/loader/contributes.rs`
  waves `ModExtensionRecord::{Action, IndexProvider, Lens, Theme, WasmRuntime}`
  through `undeclared_record` (`=> true`), allowing undeclared runtime
  records past manifest checks.
- `host/crates/script/mod-host/src/lib.rs` calls
  `wasmtime_wasi::p2::add_to_linker_async` on `base_linker` (exposing wall
  and monotonic clocks and OS randomness to `wasm32-wasip2` components) and
  arms `memory_size` plus 5 ms wall-clock `epoch_deadline_ticks` without
  deterministic instruction fuel or table and instance limits. (Closed
  2026-12-17 by `guest-sandbox`.) Under
  [guest runtime](2026-11-21_guest_runtime_plan.md) Findings 17 to 20,
  Pulley runs 8 to 32 times slower than native compilation, making
  wall-clock budgets host-dependent.
- `emblem/src/vm.rs` omits an operation or segment budget because forward
  jumps and depth-one `Call` always terminate, yet `L/9` top-level `Call`
  instructions can re-execute an `O(L)` segment (`O(L^2)` path segments).
  `emblem/crates/pictograph/src/symbols.rs` places `HOST_SEAL_ENTRY` at slot
  11 of `symbol_palette`, which decoded IconVG bytecode can reach via
  `adjust_sel` (`0x36`) or imitate via literal RGBA register ops
  (`0x40..=0x7F`).
- `turnstone/src/mod_projects/authoring.rs` scans only `mod.toml`,
  `Cargo.toml`, the fixture document, `src/` and `fixtures/` against
  `last-good/`, returning `None` before the first passing build and
  truncating diff previews at 10 lines.
- `crates/graphshell-endpoint/wit/world.wit` `actions::action-envelope`
  carries kebab-case names, JSON strings and a unit result, diverging from
  `crates/hest/src/{catalogue,invocation}.rs` (`namespace:name`,
  `schema_id`, byte payloads and `EffectClass`). `crates/hest/Cargo.toml`
  depends only on `serde`, while `isocosm/shared/isomere/src/status.rs`
  notes that `cambium` and `cambium-rootstock` use distinct `Key` types
  (`rootstock` pulling `wgpu`), splitting chord tables across Turnstone,
  Knot, Woodshed and Isocosm.

## Boundaries

The [pane workspace](2026-12-19_pane_workspace_plan.md) W0–W3 supplies
the host context in which panes publish and resolve these offers. C1a
and C6a here define the binding and coordination semantics, including
subjects outside panes. An application can use the command contracts
without taking the workspace runtime.

The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
governs nested sessions, disclosure and authority. The
[command packs plan](2026-11-24_command_packs_plan.md) governs manifests,
grants by ID or class, pack admission and palette targets. A manifest target
says where a pack can appear. It does not identify the link or document an
invocation will affect. An admitted class remains open to later commands in
that class. Verify classifications when expanding the catalog.

Follow the [Cambium split](../../archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md):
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
invocation; it is neither a grant nor a permanent handle. Under **D24** as
amended by [Wasm components D6](2026-12-17_wasm_components_plan.md#w8-carry-the-component-contract-through-the-stack),
Wasm participants, UI slot providers and C8 custom nodes use a Hest-aligned
WIT interface. Keep `namespace:name`, the versioned schema, offer or target
token and optional typed result. Generate bindings for known schemas and
validate dynamic WIT values against the current schema. Retire
`actions::action-envelope` when `app-core` migrates. An ordinary WASI command
exposes a program entry, not a Hest operation catalogue: the host binds
its arguments, streams, exit and effects to declared workflow ports.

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

Compose eight things: reading, command, context binding, preset, input
binding, widget, surface and provider. A reading describes what can be
observed. A context binding selects what it is about. An input binding
maps an event to a request.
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

**D41.** A pane rule changes subjects as the pane changes. A pin
names the subject rather than the publishing pane. A stale or missing
target cannot be substituted by the current selection. Show the resolved
target and retain the unavailable rule until the user changes it.

**What gets saved (D10).** A published reading has a qualified key independent
of the command that may affect it. Version its schema and units. An
undeclared live field may be inspected but cannot become a durable link
by hashing its label, position, pane handle or AccessKit node ID.

Resolve subject, source and destination independently. Each role holds
either an inline rule or a reference to a named rule. A rule specifies
origin, selector, expected type, cardinality and sampling. Naming an inline
rule preserves the current behavior; editing a shared rule shows its uses
and affects its followers. Detaching copies the rule into this placement,
never its current value or grant. A missing reference stays unresolved.

**What focus permits.** Focus chooses a candidate, not a permission.
The host resolves the reading for the receiving principal, placement,
subject and owner generation. Check the publisher's disclosure policy
and current read grant before subscribing and delivering. A grant to see
page scale does not include the URL, selection or permission to set scale.
Apply the same limits to previews, transformed values and the Inspector.
Under **D24**, bind private readings into host-resolved display slots or
taint-checked tokens so a UI provider or circuit guest cannot interpolate
private reading bytes into an `ExternalEffect` URL or payload targeting an
ungranted external origin. Keep write eligibility independent. Follow focus continuously for display.
Capture the subject at interaction start and revalidate before commit.
Latch the pointer hit before a menu obscures it. Moving keyboard focus
to the widget must not make the widget its own subject. A closed fixed
pane is unavailable, not an instruction to use the nearest surviving pane.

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
Display a read-only instrument without manufacturing a command. Name a
rule, use it twice, detach one placement and change the rule. Only the
follower changes. Reopen with different runtime node IDs and check that
bindings still resolve and an undeclared field cannot be pinned.

### C1b. Publish meaning once

**In progress under D43–D46.** An owner can publish “Clip to notebook” for a
button, a gesture and a workflow. Each use can choose a different source
rule. Each activation is a fresh offer. A projected action can also be
useful only here and now. Preserve that distinction through
[Chirograph](2026-12-29_stack_components_plan.md#p6a-self-contained-projection-vocabulary).

| Record | Owner and lifetime | Contents |
| --- | --- | --- |
| Declaration | Semantic owner, published with app or package | Qualified ID and kind, semantic revision and compatible predecessors, meaning, subject roles and cardinality, argument and result types, effect and destructive status, or reading schema, units, frame and update contract. Reference applicable versioned WIT roles and types. Keep display metadata separately identifiable. |
| Implementation | Admitted provider | Explicit claim to implement that declaration, provider key and implementation version, role binding and any narrower availability. Several providers may implement the same meaning. |
| Saved reference | Person or program | ID, semantic major and last accepted contract revision, provider rule, independent source and destination rules, argument sources and allowed offline explanation. Store enough to check the old contract even after replacement. |
| Live offer | Host at resolution | Selected provider and generation, scoped target, showing and revision, eligible fields, current state or refusal. Valid only within that admission. |
| Use | Invoking host and owner | One witnessed request or observation. For a command, correlate the pending call, status and typed result as in C2. Reading refresh cannot invoke a command. |

**Publication.** Define the shared record types in Hest. Publish inspectable
data with the owner distribution, including native apps and the offline
[WIT bundle](2026-12-29_stack_components_plan.md#p1-publish-the-owners-contract)
where applicable. Check publication provenance and namespace ownership
through package admission. Validate versioned type references against the
owner's contract. Do not copy WIT shapes into a second schema language
or require a resident, GUI or guest execution to inspect declarations.
App and domain owners supply meanings. Hest supplies contracts; the host
joins admitted declarations to current providers. Reject conflicting
claims to the same definition before menu registration. Private names
stay qualified. A pack implementing an existing operation does not acquire
the defining namespace or the owner's grants.

**Resolve and repair.** Check the saved meaning before choosing a live
implementation. Follow only declared compatibility within the same major:
every saved subject and argument must still be accepted, results must
still satisfy downstream consumers, and effects and confirmation must
remain compatible. Check units, frame and disclosure for readings. A
new required field without a source, a different target, a stronger
effect or a changed meaning blocks the binding even with the same ID.
If the prior contract can no longer be checked, report it as unresolved.
Show what changed; allow explicit migration with review of affected uses.
Do not rewrite a workflow already running. Resolve a provider pin exactly,
even when another implementation is compatible. A followed provider can
change; a missing pin remains unavailable.

Run these checks on restored settings, imports, updates and activation.
Keep permitted explanatory metadata, marked unavailable, when a provider
is missing. Purge forbidden metadata on withdrawal. Cache neither
current choices nor private subjects in a declaration. A saved local pin
uses an owner-approved stable identity under C1a, never an occurrence,
transient projection instance, offer number, access token or table index.
Strip private bindings on export. Re-resolve after a prompt and refuse a
stale showing, session or generation rather than following new focus.

**Done when:**

- Inspect an owner package offline without running its provider. Bind
  two compatible implementations and a private namesake. Refuse an
  incompatible claimant, conflicting redeclaration and undeclared alias.
  Change the default: followers move, pins do not. Uninstall, inspect
  safely, repair, and test a withdrawal that removes cached metadata.
- Restore existing Turnstone native and packaged-web buttons, command
  groups, gestures, query panes and workflows through explicit owner
  mappings. Preserve IDs and policies. Keep an unmapped reference
  unresolved rather than guessing from captions. Test compatible and
  breaking updates, including an output connected to a later input.
- Show one document twice. Change the showing and session during a
  gesture, then change focus during a still-valid prompt. Only the stale
  operation fails. Reorder offers and renumber local tables without
  retargeting a button. Exercise both notebook commands through
  [common authoring](2026-12-29_common_authoring_plan.md#from-a-command-to-an-owner-result).
  Verify keyboard, palette, accessibility and scripted dispatch agree.
- Retire parallel hand-entered copies of the same declaration, selection
  by display string or array position, and replacement-by-ID as a test
  of provider compatibility. Retain typed local handlers, legacy ID
  mappings needed by saved work, and independent provider and target rules.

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

#### From an application binding to a result

[Incipit](../../../host/crates/incipit/src/application.rs) currently reads
a schema-1 entry as a list of role names, checks adjacent input and output
kinds, then hands a step to its owner and waits for a matching ticket.
Keep that source readable. Lower the list to one ordered path, with a
distinct call site for each occurrence of a repeated role. An application
entry binds an input and workspace to a program; menus, shortcuts and
other permitted callers reference the same program with their own context.
Keep the C8 definition separate from the instance and the compiled plan.

**Proposed program vocabulary.** A program revision declares its input
and result ports. Each call site has a stable ID, an operation or child
reference, and versioned ports. A binding names its source (literal,
prompt, context slot, program input or earlier output) and destination.
Keep result wires distinct from ordering constraints on effects. A
command's input type must match even on an alternate path. Resolve
references and validate scope, bounds and all reachable paths before any
effect. Report the exact call site and port when the connection fails.

At invocation capture the chosen target, source revision and admission,
not just the current focus. A prompt can outlive its context: recheck
at dispatch. Send effects through their owners. Show ready, awaiting
input, pending provider, succeeded, failed, refused, cancelled, stale or
indeterminate per call site. An owner confirms its own result; show
committed work even when a later call fails. Retry rechecks inputs and
authority and creates a new attempt. Reconcile a possibly completed write
before offering another. C4's bounded redacted history does not become
a durable result cache or part of an application export.

**Done when:** construct, name, reopen, edit and run a sequence from the UI
with a typed result consumed by another step. Reject invalid wiring before
side effects. Exercise delayed results, cancellation, refusal after a
successful step, permission loss and a provider replacement during execution.
Reject an incompatible fallback before starting. Kill the caller after
dispatch but before acknowledgement; reopening must not repeat the effect.

### C3. Library, settings and binding resolution

**D6, D18 and D25.** Mere persists the editable personal definitions and
relationships, while mod project definitions live as TOML under tracked
project folders (`D18`), never duplicating ownership across both. Opening a
project declaration records its base file digest to catch concurrent disk
edits independently of `last-good/`, and moving a definition between Mere
and a mod project requires an explicit Promote or Fork. A host publishes a
live projection of offers; joining by stable identity supplies current
availability without copying grants into the graph. An edit is submitted to
its owning layer and reprojected, never independently saved by the list,
visual editor and graph browser. Keep any settings-store references to a
graph revision distinct from the relationships it contains.

| Layer | `surface-api::SettingScope` and `SettingMovement` (`D25`) | Examples of what the editor addresses |
| --- | --- | --- |
| Personal | `Persona` (`PersonaSynced` or `LocalOnly` per spec) | Collections, saved commands, icon preferences and personal recipes |
| Application | `Application` (`LocalOnly` or `PersonaSynced` per host policy) | Product-specific defaults, compatible providers and overrides |
| View | `SessionDataspace` for live view intent; `ArtifactEntity` (`TravelsWithArtifact`) for exported arrangements | An intentional arrangement for one view, distinct from the active focus |
| Device | `Device` (`LocalOnly`) | Hardware bindings, platform adaptations and device-local attention |

Display the source layer, effective value and effect of clearing an override.
Scope is not consent to sync. Replicate only what the existing movement
policy admits. Importing an arrangement on another device cannot install a
provider, acquire a grant or revive an armed recorder.

Give each operation, published reading, provider, preset, sequence, widget,
placement, surface, slot, reusable binding, link, collection,
[block and saved query](#c6d-block-based-panes-and-saved-queries) a stable key.
Inline rules belong to their parent. Type the edges: implements, invokes,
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

**D4 and D13.** Correlate the levels that actually occur. A control may
handle a step locally, a script may start at an operation and an observation
can arrive without any request. Distinguish origin (person, assistive
technology, test, script) from route (driver, control action, direct request).

| Level | Zoom example | Responsibility |
| --- | --- | --- |
| Physical input | Pointer position, key transition | The active input driver routes local samples. D5 governs recording. |
| Interaction | Begin adjustment, increment, release, cancel | The control owns capture and preview; meaningful steps are bindable. |
| Operation | Request a scale for the captured page | The host rechecks the offer. The owner accepts, refuses or reports pending work. |
| Observation | The engine presents a bounded scale | The publisher reports the witnessed value and revision. This cannot trigger an implicit write. |

Use an interaction ID across the gesture and a request ID per invocation.
Keep the operation's outcome separate from the observed reading. Only
attribute a sample to a request when the owner can establish that link.
One drag may have many updates but only one committed edit.

**D4 and D25.** House one canonical, `wgpu`-free `KeyChord` and
interaction-step vocabulary in `hest` (`serde`-only, below `cambium`) so
Cambium, Turnstone, Knot, Woodshed and Isocosm normalize modifiers, chord
text and step schemas through one contract. Register interaction steps with target roles, permitted phases and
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

**Symbols, faces and authoring tools (D21).** Use Emblem's codec and
Pictograph's size variants, palette roles and rendering adapters for a
command mark or a face. Offer selection, deterministic generation,
parametric shape-and-layer composition over palette slots `0` to `10` with
`<14px`, `14..32px` and `>=32px` size-arm and theme previews, external
editor handoff for freehand paths, and W2-bounded SVG or IconVG import
compiled upstream into slot parameters rather than stored RGBA bytes
(Iconography G5). Reserve palette slot `11` (`HOST_SEAL_ENTRY`) exclusively
for host seals. Enforce decode budgets in `emblem::vm` (operation count,
emitted path segments, `Call` prohibition where W2 applies, rejection of
literal RGBA register writes and scrubbing of slot `11` for non-host marks)
so imported or guest assets cannot trigger `O(L^2)` `Call` amplification or
spoof host identity. Editing a local mark does not extend Chirograph's wire
contract. The mark can sit inside a moving instrument, which supplies its
changing geometry and hit regions as described in [C6a](#c6a-compose-and-inspect-in-place).
Distinguish an asset selected by the person from bytes supplied by a guest.
Keep the guest allowlist and the iconography plan's W2 limits. A mod cannot make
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

**Toolbars (D20, D32).** Protect one non-replaceable primary navigation row under
Turnstone D34 (top or bottom), keeping traffic lights, caption buttons, drag
regions, location pressure and trust indication with the host. Within
the row, [style and group buttons and rebind secondary gestures](#c6c-author-buttons-and-groups).
Allow additional named toolbars to dock independently at any window or
pane edge as ordered surfaces of stable placements with orientation,
overflow policy and compact alternatives. Each carries an explicit C1a
subject binding (`Own`, `Follow`, `FocusedInOwnSpace`, `Application` or a
fixed subject) and renders a visible target label whenever bound away from
active focus so a tool for a pinned page or camera never masquerades as
acting on the active address. Reordering, resizing and docking must not
mutate the binding. Side docking needs vertical focus travel and a usable
full-width address editor. Move an active editor without losing draft,
caret, selection or composition. Expose keyboard and non-drag alternatives
to dragging items and changing edges.

**Slots and surface isolation (D19).** Support both additive region slots
inside a surface (so contributions from several mods stack in user-chosen
order) and whole-surface replacement slots for named menus, palettes,
inspectors and secondary toolbars. Slot providers execute as pure
declarative guests (`log` and `caps` only, without `net` or ambient I/O),
clipped to their surface bounds and z-ordered strictly below
Surface-Anchored trust and permission sheets. Distinguish **invoke this
named surface** from **request the context menu**. The latter asks a slot
for a compatible provider. Derive pointer context from the hit; derive
keyboard context from focus, selection and caret bounds. Capture origin and
subject before focus enters the menu. Give the provider only admitted
readings and actions. Bind a key to a named menu independently of choosing
the normal link-menu provider. Dismissal returns focus to a surviving
origin. The host owns primary navigation, trust, permissions, caption
controls, fallback and a reachable customization reset.

**Done when:** construct and reuse a compound control, edit its bindings,
move and duplicate it at each edge, and reopen the saved arrangement. Check
wide, narrow (including 320 logical pixels), zoomed and touch layouts,
overflow, high contrast and directional focus. Install a replacement link
menu, exercise direct and contextual opening, and confirm that ordinary
page and selection menus still work. Break its schema, revoke its access,
reload it while open and remove it. The built-in contextual route recovers;
an explicitly pinned provider remains visibly unavailable.

### C6a. Compose and inspect in place

**D12.** Inspect selects a UI object without activating it. It is read-only.
For editing parts, layout and behavior, see [C6e](#c6e-composable-interfaces).
Reach the same inspector from the object, keyboard, accessibility action
or library. Show what it displays, follows, controls and affects, which
presentations fit and where else the definition is used. Distinguish an
unavailable reading from a disabled command.

**Show connections** draws the links between visible objects. Follow a link
across a surface or into a nested space. Offer the same paths as a navigable
list. A person can connect two compatible cameras without writing a circuit.

Enter Customize explicitly for one object or the current arrangement.
Edit the same draft in place or in the composition workspace. Choose the
C3 scope and distinguish three edits: change this placement, change the
shared definition for its followers, or detach a copy. Preview uses admitted
data and local draft state. Cancel drops the preview. Neither inspecting nor
previewing may fire a command.

Apply records one change in the selected scope: affected keys, prior
and resulting definitions or edges, and the revision against which the
edit was made. Undo reverses that edit and reprojects the current state.
Preserve the difference between an inherited setting and an empty override.
Detect conflicting later edits before reversal. Never restore old domain
content, permissions, focus, playback or a captured reading.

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

**Coordination (D11).** Sharing a Mere or a screen does not connect
instruments. Show the links supplied by an arrangement alongside those
the person adds. Inspect, change and disconnect them independently of layout.
Keep focus, selection, attention or emphasis, filtering, navigation, history,
camera or viewport, time or playback, editing destination and identity or
perspective separately addressable. Highlighting a passage need not select
it, navigate to it or add a visit. Following a perspective never changes
the principal under which an action runs.

A role can be independent, share one state, follow a publisher, transform
its signal or temporarily override its binding. Offer only modes the role
supports. A shared state has one owner, not two reciprocal forwarding rules.
When an override ends, resolve the current input again.

| Contract | What it carries |
| --- | --- |
| Saved link | Stable key, source port and receiver role, channel, mode, versioned schema, units or frame, optional typed transform, lifetime and clear rule |
| Live contribution | Link key, binding generation, origin and source revision, admitted value or withdrawal. Keep this out of the saved arrangement. |
| Receiver | Accepted types and cardinality. For several inputs, a combination rule including ordering, missing inputs and withdrawal. Check each source's disclosure independently. |

Validate the proposed graph before exchanging live bindings. Expand named
rules, transforms and nested surfaces. Reject feedback loops and show
the path, including one through focus. Recheck on rebind. Suppress echoes
and stale revisions on delivery. Explicit time-dependent computation belongs
in C8. A layout change cannot implicitly feed a circuit or invoke a command.

Without a combination rule, show both writers in conflict and keep the
working connection intact. Never choose by arrival order. On disconnect,
revocation or rebind, retract only that link's contribution and recompute
from current admitted inputs. Apply presentation changes over the current
domain. Clearing a dial must reveal work that arrived while it was tuned.

| Study supplied by the design review | Reusable part | Observable behavior in the composed environment |
| --- | --- | --- |
| Landfall | Neighborhood and activity landscape | Hosts the composition. Contributor emphasis changes the projection without changing membership or stored positions. |
| Concertina | Reading binding along the left edge | Keeps its reading position and history; marks relevant passages independently of navigation. |
| Shortwave | Contributor dial | Publishes the tuned contributor to chosen receivers, without moving focus to that person's work. |
| Loom | Relationship instrument | Opens between exactly two selected subjects. Uses the contributor signal to rank paths without asserting new relationships. |

**Expression (D13).** A dial, spatial object, editorial reference, ambient
indicator and checkbox need different geometry. Preserve C5 and the title-bar
requirements on toolbar buttons. A typographic reference need not show an icon.

| Responsibility | Proposed contract |
| --- | --- |
| Composition | Cambium places and clips keyed parts. A Sprigging leaf can occupy a part without replacing the surrounding control tree. |
| Graphics: symbols and faces | Emblem's Pictograph renders themed marks at the appropriate detail. A dial face supplies neither the needle's current angle nor a hit region. |
| Graphics: changing geometry | Draw local paths and indicators through paint-list or a host-supported Netrender path. A Sprigging scene leaf supplies a Vello scene for host rasterization, not a second hit tree. |
| Interaction | The instrument defines regions and gestures. The host resolves transforms, clipping, occlusion, focus and capture against the presented frame. |
| Motion | Keep interpolation, animation and redraw local. Reduced motion must retain the value, focus and outcome. |
| Dynamics | A field or simulation can supply observations with a frame and tick (C8). Motion alone confers no write authority. |
| Semantics | Publish name, role, state, value, bounds and equivalent actions. Keep keyboard access, non-drag adjustment and high contrast independent of decorative paint. |
| Extensions | C7 admits the provider and its capabilities (`D22`). In-process `Sprigging::Leaf` stays reserved for host Rust code, wrapped in a host-enforced outer clip and balanced `PushClip`/`PopClip` check on Path-A splices. Extension instruments run through a host `GuestLeaf` over a pure WIT world (`1 MiB`-capped `sceno::Scene` hit and accessibility footprints plus `VectorSheet` or validated `PaintCmd` batches) budgeted off the synchronous paint and accessibility passes. The host validates every requested effect and can retire the provider mid-gesture. |

Replace Sprigging's placeholder `LeafEvent` with a routed event for a live
occurrence and generation: interaction ID, phase, local hit or semantic
action, and cancellation reason as applicable. Deliver raw samples only to
the local input handler. Return meaningful steps and typed intentions via
`LeafAction`, not trusted callbacks. Keep redraw and capture requests
distinct from domain actions. On capture loss, replacement or revocation,
cancel the preview, release capture and reject late events. A key or an
assistive action need not synthesize a pointer.

**Done when:** independently place the four parts. Tune to Jo and back;
observe highlights, marks and path ranking change and clear. Compare the
page, visit history, selection, stored coordinates and domain revisions
before and after tuning. Disconnect one receiver and show the others
still follow. Reduce the pair to one selection and retire the pair offer.
Repeat from the keyboard with motion reduced. Move the clip action, close
the original Inspector, change the note during a prompt and verify refusal.
Import the recipe under another identity and verify that it cannot read
the original selection or write to the original destination.

Inspect the dial without tuning it. Preview a list in its place, switch
editors and cancel. Apply the change in the view, edit a device shortcut,
then undo the view edit. Verify the dial returns with the current reading
and the new shortcut, without dispatching a command.

Connect two emphasis sources to a receiver declaring set union. Reverse
delivery, withdraw one and replay its stale update. Only the other source
remains. Try the same connections on a single-source receiver and expose
the conflict. Close a loop through a named rule and a nested view, then
through a focus change at rebind. Identify the offending path without
repeating an action or losing unrelated links.

### C6b. Zoom dial acceptance

**D9 and D14.** Run a Mandrake scenario against a custom-painted Sprigging
leaf in Turnstone, bound to a live member's **page** zoom. Keep a second
page and the graph camera in view to detect misrouting. This test covers
the C1a, C4 and C6a contracts together. Retain the five-context checks,
the four-study composition and the other product checks.

Turnstone owns the ladder, `page_zoom_offered` and the current member's
request. Snap the preview to those 17 steps. On release, revalidate the
captured member and request the chosen rung once through the owner.
Add this operation alongside in/out and reset, sharing their validation.
Dragging across several rungs must not replay a series of zoom-in commands.
Keep the leaf out of the session store and the engine. Show its preview
separately from the saved request, any pending operation and the last
confirmed engine reading.

In Mandrake, record a baseline and inspect presented frames, the actual
accessibility tree, the host's request and save effects, and the engine
reading. Exercise each route independently from 100%. Check 110% and
back to 100% on the same member, with exactly one accepted change per
adjustment. Match the resulting state, not just the command name.

| Route | What the scenario must do and observe |
| --- | --- |
| Pointer | Hit the painted dial through the real transform and clip, capture, drag and release. Also cross 110% and 125% to 150%. Only the dial moves until release, then exactly one 150% request and one save. Verify the presented needle and label. |
| Keyboard | Reach the dial by focus traversal. Use the bound step keys in both directions without dragging. Focus stays visible, and the requested page stays the subject. |
| Accessibility | Locate the adjustable control by role and name. Check bounds, value and offered actions. Route AccessKit Increment and Decrement through the native adapter and Rootstock to the leaf. Preserve tree and occurrence identity. Check updated value text. |
| Direct operation | Submit the same admitted adjustment without the control. Check the effect, and prove the trace contains no fabricated hit, key or accessibility step. |

**Clamp and readback.** Restore a session with `web.page_scale = 12.0`
for the retained Livery page. Let normal session creation replay the request.
Require **1200% requested, 500% applied** in the visible and accessible
readouts and the Inspector. Keep the bounded indicator within its range.
Verify the persisted request is still 12.0 and the observation did not
issue a corrective write. Separately try to step beyond 500% from 500%:
that is a refused step, not a clamp. With a provider lacking readback,
show only the request. Delay a report across a rebind and reject it.

**Done when:** the routes above pass, including the clamp. Cancel a drag
with Escape and with capture loss. Revoke access or replace the subject
before release. Each case must drop the preview without a write, save or
retarget. Cover the dial with an overlay and verify the pointer check
fails while direct adjustment still works. Remove Decrement and verify
the accessibility check fails while keyboard input still works. A queued
Click cannot stand in for either route. Report Mandrake input separately
from platform assistive technology and browser checks below. On web,
exercise the equivalent adjustable control through the accessibility mirror.

### C6c. Author buttons and groups

**Turnstone host checks (D41).** Activate a button on a split Read view
while another view has focus. Check which view reflows and which passage
reaches the destination, including two views of the same document.
Keep the source identity and current offer through dispatch. Moving
focus alone must not redirect an action. Close or replace the showing
before release and expect refusal. Check script arguments before the
first effect. A script may request review, never confirm its own write.
For D71 in Turnstone's synthesis plan, transfer the dial to a real
secondary presenter or, if blocked, float it in the original tab. Keep
the workspace writer in the original tab throughout.

**D29.** In Customize, put a command on a surface, create a button and
assign its action, or duplicate a control where it sits. Offer the same
choices from the library and in place. A draft can be incomplete. Show
what is missing before Apply. Save the result as a reusable widget or
keep the edit on this placement (C6a). A group is a widget with keyed
members. Moving it as a unit preserves each member's identity and target.

| Edit | What changes |
| --- | --- |
| Footprint | Size, padding, spacing and compact layout within the available slot. |
| Contour | The outline of the button or group, distinct from the mark drawn inside it (C5). |
| Face | Icon, label, palette roles and variants selected by live readings. Preview disabled, pressed, focused and unavailable states. |
| Behavior | Bind click, secondary click, hold or wheel steps to compatible commands or menus. Show conflicts and keyboard and assistive alternatives (C3–C4). |
| Action | Refer to a built-in, preset, sequence or script-backed command by stable key. Keep inputs and provider requirements visible. |
| Context | Choose what the control follows or pins (C1a). Show the resolved target and why an action is unavailable. |

Duplicating the button creates a new placement. Editing its outline
must not fork the action. Show “used by” before editing a shared definition
and offer to detach it. A command remains available to a menu, shortcut
or another workflow when its last button is removed. A script runs as its
actual provider with the current grants (C7), never as the toolbar.
Inspection, editing, preview and changes to readings must not invoke it.

**Button outlines (D30).** Choose a shape and adjust its parameters,
such as the corner radius of a rounded rectangle or the depth of a bevel.
Save the shape key and parameters. Derive the contour at the displayed
size so a compact layout does not overwrite the preferred values. The
ordinary button editor neither edits points and curves nor imports an
outline. A custom icon (C5) changes the mark inside the button. Freeform
outlines belong to custom controls under C6a's drawing, input and
accessibility contract.

**Groups (D31).** Draw one outer shape and divide it into regions.
Rows and columns are presets. A circular compass can use wedges. Save
the division and a stable member key per region. A member keeps its
bindings when the dividing lines move. A shaped group does not require
a freeform editor on each member.

Use the same transformed, clipped division for painting, hover, press,
secondary click and hold. A shared edge has one deterministic owner.
Reject overlapping interiors. A point outside the outline cannot hit a
member through its bounding box. Resizing or moving between regions
during a press cannot transfer the gesture to another command (C3).
Expose the group and each member's role, name, state, focus and actions
independently. Keyboard and assistive input address members by key,
without synthesizing a click at the center of a bounding box. Preserve
every action in compact layouts or labeled overflow (C6).

**Primary navigation (D32).** Restyle and group built-ins while preserving
their primary actions, live state cues and D20's responsive order. Put
personal commands in the actions area or on extra bars. Secondary click
and hold can be reassigned independently. Show the effective bindings in
help and restore the defaults through Customize.

Expose the original menus as named commands in the palette, independent
of those bindings. For Turnstone, “Back history” and “Forward history”
open the same menus as the default gestures. Capture the originating tab
and arrangement path before focus enters the palette. Revalidate them on
use. Do not synthesize a press, require a visible button or navigate just
by opening the menu. A stale choice cannot jump to a different tab.

**Script authoring (D33).** Beside the action picker, create or edit a
script without leaving the button draft. Name the command. Show its
inputs, owner, required permissions and other uses. Edit the shared source
or fork a separately named command and rebind this button. The button
stores a reference, never its own copy of the source. Personal placement
edits cannot rewrite an installed pack (D18).

Save through the command's authoring and admission route (C7). Make the
named command discoverable to other controls, menus and shortcuts. Report
missing runtimes and refused revisions in place. Keep the last admitted
revision distinguishable from a failed edit. Cancelling a draft must
neither publish a command nor change an existing binding.

**Done when:** make a “Clip to notebook” button beside Read (C6a). Click
to clip to a pinned note. Hold to choose a different destination for
one clip. Release and dismissal must not also clip to the pinned note.
Change focus to Map and verify the named source and destination, then
revoke the destination during the prompt and check that neither note
changes. Exercise the same command from a shortcut and a menu.

Apply [C6a](#c6a-compose-and-inspect-in-place) with the Inspector closed.
Each surface obtains its own offer. While the picker is open, edit the
shared script: the running call keeps its original revision (D27). In a
separate run, open another arrangement that keeps Read but replaces the
source documents (`turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md`
D125). Refuse the stale source without writing to either note.
Check evidence and partial completion
against the [authoring handoff](2026-12-29_common_authoring_plan.md#from-a-command-to-an-owner-result).

Place the button twice. Reshape one copy, cancel and check both. Apply
a local radius change, switch icons, shrink the toolbar and reopen it at
full width. Check the saved radius on that copy alone. Verify an imported
icon cannot replace the outline. Edit the shared command, detach one copy
and reopen the workspace. Verify which edits follow each definition. Remove
both buttons and invoke the command from the shortcut. Remove its provider:
the shortcut must report the missing dependency rather than run a namesake.

Join Back and Forward as two halves of a lozenge. Check each side of
the seam with pointer, touch, keyboard and assistive actions. Each half
retains its own name, focus, availability, menu and live single or double
arrow (Turnstone synthesis D127–D129). Opening a menu must not navigate
on release. Cross an arrangement and return; the arrows must follow
the new destinations, even after the group is resized and restored.
Change a row to a column and then a circular compass. Pick a point
inside one wedge and inside a neighbour's bounding box. Check that only
the visible wedge responds. The same test must fail with rectangle-only
routing. Check the seam, a transparent corner, an overlay, focus travel
and cancellation during a resize.

Rebind secondary click and hold on both directions to non-navigation
commands. Each binding fires once without navigating on release. From
the palette, open both original menus with the row compacted. Check that
the same pages and arrangements appear and that dismissal leaves history
untouched. Change the originating tab before choosing a destination and
verify refusal. Reset and repeat with the default gestures.

Write a script in Customize. Cancel once, then save and bind its named
command to two buttons and a shortcut. Confirm the editor lists all three
uses. Edit the shared script and verify all three follow the admitted
revision. Fork for one button and verify the other two stay together.
Reject a revision and revoke a grant. Check the displayed reason and
that neither preview nor the refused code produces an effect.

### C6d. Block-based panes and saved queries

**D40.** Give saved panes stable keys and the usual base, tab, split
and window placements. A pin changes discovery only. Keep group geometry,
member roles and gestures intact in a pane, not just the primary commands.

**D34.** Treat Settings as the application's authored arrangement of
blocks. In Customize, place the same blocks in a personal pane, move a
section as a unit, fold it, link to it or restore the application layout.
Keep layout undo separate from changing a setting. Editing a pane's
contents does not rearrange its tiles or change the base activity.

For example, group Turnstone's four controls from
`turnstone/src/settings_provider/omnibar.rs` under **Omnibar**. Explain
what Enter does once, then label the two choices **While reading** and
**On the map**. Keep the search provider and custom address together.
Move routine scope and movement details to filters and Inspect. Leave
the effective target, consequential warnings and pending edits visible.

| Part | What it owns |
| --- | --- |
| Block definition | Qualified key, kind, semantic heading, description, aliases, tags, subject, provider, relationships and supported presentations. Refer to child blocks, commands, readings and setting bindings by key. |
| Placement | Its own key, parent, manual order, presentation overrides and C1a context rules. Two placements can address the same setting without sharing focus or drafts. |
| Saved query | Stable key, source and scope, search terms, typed filters, grouping, sort keys, presentation, pins and exclusions. Save the rule, not today's results. |
| Current view | Resolve admitted matches, availability, effective state and actions against the current owner. Keep focus, scroll, folds and unfinished edits with the view. |

**Composition.** Use Knot's text tools for explanatory prose, headings
and annotations. Derive the pane outline from keyed sections, including
sections without prose. Text offsets are local to a text block.
Use Cambium's keyed controls for settings, forms, buttons and groups
(C6c), readings, instruments, tables, lists, trees and embedded previews.
Reordering a form must keep its fields, validation and actions together.
Resolve each setting through its provider reference and setting ID.
Keep specialized actions such as Network changes on their typed routes
(`turnstone/src/settings_provider/owner/typed.rs`). Preserve existing
component keys, hidden rows, group order and bindings on first open.
Only the owner can validate and apply a change. Text, sorting, unfolding
and query refresh cannot write settings or invoke commands.

**Index and views.** Derive a searchable index from C3 declarations and
permitted metadata, independent of which rows are mounted. Include aliases
such as “address bar” for Omnibar. Distinguish a control's definition from
the places it appears. Offer grouping and sorting by section, name, subject,
provider or scope, with stable keys to break ties. Clearing a filter or
sort restores manual order. Provide links to the block and its occurrences.

Save a search as a named pane or embed it between manual sections. A
personal reading pane could put a fixed zoom dial above **Commands for
Read** and **Changed from defaults**. Compare effective values with
defaults supplied by the owner; an explicit override equal to the default
is a different question. Distinguish an unknown default from a match.
Allow the same results as an outline, table or control panel. Follow
[pane workspace W2–W4](2026-12-19_pane_workspace_plan.md#w2-sources-arrangements-and-independent-views)
for source, view and projection. Use D18 for definitions and C7 for
sharing. Keep a query's generated rows out of its own input catalog.
Key a result by query placement and matched identity, never its rank.
Explain which filters matched. A provider with no matches, an unavailable
source and a loading query are different states.

Apply C1a disclosure before matching, counting or suggesting. Exclude
private values from the text index. Refresh on relevant catalog, binding,
permission and owner revisions. Withdraw inaccessible results and stale
offers even during an edit. A saved query cannot restore a grant, switch
to a different source on failure or export its live results.

**Search (D35–D36).** Start with all available settings. A setting hidden
by a layout is still searchable; a setting the owner cannot disclose is
not. **This pane** narrows to the pane's contents, including folded and
offscreen sections. Widening the search includes commands and blocks.
Changing scope does not rearrange the pane.

Show the section heading and matching controls first. Edit a result
through the same owner and validation as in its source block. Expand
in place for surrounding context or jump to the original location.
Keep expansion local to the results. For a hidden setting, identify its
home section without silently making the placement visible again.

**Live results (D37).** Keep background updates from moving the active
row as other matches arrive, move or leave. Preserve its focus, caret and
draft. Reconcile its position or removal against the latest results
only after focus has left the row and the edit is settled. Leaving
while Apply is pending is insufficient, as is a successful Apply while
focus remains. A rejected edit with a retained draft still needs attention.
This hold never extends disclosure or write access (C1a).

**Pins and exclusions (D38).** Store these against stable result identities
on the named query. They survive a re-sort and do not change other queries
or the catalog. Distinguish pinning a result from pinning its provider or
subject. Dragging a result out, or using the equivalent keyboard action,
creates a new placement referring to the same control. It copies neither
the draft nor a live offer. It does not pin, exclude or remove the result.

**Done when:** find the same Omnibar controls by heading, alias and
setting ID. Move the block, rename its heading and follow the old link.
Duplicate it, apply a change in one copy while the other has a draft,
and check the owner value and the second draft separately. Restore
the layout without undoing the setting. Include Network and Site Data
from outside the current managed rows.

Hide an Omnibar setting. Find it in the default search, edit it there,
expand the block and follow its source link. Verify that clearing search
restores the hidden layout. Compare **This pane** and the wider scope.
In a narrow pane, compare the initial “address bar” results with the
expanded section. Check that a match is usable without scanning unrelated
controls and that warnings and the target remain legible.

Reset a match in **Changed from defaults** while other rows re-sort.
Test both event orders: leave before confirmation and confirm before
leaving. Check the row remains until both have happened. Repeat with
a rejected write, then revoke access and check withdrawal.

Pin one result and exclude another. Reorder and reopen the query; check
a second query over the same catalog is unchanged. Drag a third match
to a manual section. Make it stop matching and match again. The manual
placement survives, and the result returns exactly once.

Save, embed and reopen a query. Add a matching extension command,
rename it, remove its provider and restore it. Check membership and
order without recreating unrelated controls. Switch subject and revoke
access; check search results, counts, suggestions and keyboard focus.
Show the same composition and search behavior on Inspect, Arrange,
Memory, Places, command configuration and extension management. Verify
keyboard, assistive and non-drag editing routes and narrow layouts.

### C6e. Composable interfaces

**D39.** Inspect a value and open **Actions**.
From the percentage on Turnstone's page zoom dial, put a readout in the
status bar. Leave the dial where it is. Give the readout larger figures
and two step buttons in a wide pane. In a narrow pane, keep the percentage
and put the steps in its menu. All three presentations follow the same
page. Removing the readout leaves the dial, zoom level and shortcuts alone.

The useful unit can be smaller than a widget. Take a value, an action,
a group or a relationship and give it another presentation. Compose a
reading strip from a page's zoom, a selection count and a clipping action.
Each part keeps its own source and authority. Saving the strip as a
reusable definition exposes those choices as parameters. A second instance
can follow another pane. Show which instances still follow the definition
and which have local changes.

Use [C6c](#c6c-author-buttons-and-groups) for shaped controls and
[C6d](#c6d-block-based-panes-and-saved-queries) for blocks, queries and
their occurrences. Both expose the same inspection path. The stack design principle (D1), toolkit interaction and host adapter
tests belong to
`cambium/design_docs/cambium_docs/implementation_strategy/2026-12-30_inspect_customize_plan.md`.

#### Inspect a part

Enter Inspect from the current focus, a pointer pick, an accessibility
action or the library. Consume the inspection gesture, including its
release. Never trigger the underlying control. Show a path such as
**Reading pane → Status bar → Page zoom → Value**. Move up to the group,
down to a part, across to another use or along a connection. Keep the
original subject when the inspector takes focus. Include disabled controls
and things currently in overflow in the navigable list.

| Section | Inspector details | Explicit edit in Customize |
| --- | --- | --- |
| Source | Reading, unit, source rule, current permitted subject and freshness | Follow a different compatible source, pin a subject or change the presentation |
| Action | Action, target, provider, effect, shortcut and reason if unavailable | Add a button, bind a key or connect a compatible operation |
| Appearance | Named part, active state, winning declaration, inherited value and any host adjustment | Change a named property or edit a scoped rule |
| Placement | Slot, order, available space, chosen variant and overflow reason | Move, duplicate, group, dock or choose an alternate layout |
| Dependencies | Owner, scope, followers, overrides and protected parts | Edit this placement, edit the definition when authorized or detach a copy |

Offer the same actions in a keyboard list. A private source can explain
an unavailable value without revealing its identity. A transient hit with
no published key can be described for this frame. Offer a durable edit
only on a published ancestor or part.

For a relationship, follow either end with
[W3a](2026-12-19_pane_workspace_plan.md#w3a-inspect-relationships-and-wire-panes).
[W4a](2026-12-19_pane_workspace_plan.md#w4a-the-reservoir-on-canvas)
traces a pane's results through a query, a scene or a field back to its
sources. Pane workspace D13 covers the cross-application choice.

#### What an application publishes

Join C1a, C3 and C6d through these **proposed records**. Extend the
existing placement and block records. Keys are qualified by publisher.
Keep translated names, tree positions and rendered element IDs out of
saved references.

| Record | Fields and lifetime |
| --- | --- |
| Part declaration | Definition key and version, local part key, parent, role, public states, editable properties with types and bounds, compatible readings and actions, allowed child slots and supported variants |
| Placement | Stable placement key, definition reference, parent slot, order, variant rules, context bindings, links and sparse overrides. A duplicate gets new placement keys and retains references to shared definitions |
| Mounted part | Host, surface, placement path, local part key, occurrence and generation, frame, bounds and semantic target. Valid for inspecting this showing only |
| Explanation | Property or binding, candidates with their sources, resolved value or refusal, limiting rule and affected uses. Compute from the current admitted view and redact before display |
| Draft | Owner, scope, base revision or source guard, target keys, edits with prior values and validation results. The text and visual editors share it |

**Graphshell owns the composition contract and this plan.** It defines
what survives moving, copying, reconnecting and sharing a control. The
host joins the declarations to current offers, checks authority and
projects the arrangement. Keep the contract usable without a GUI. Use
the [pane workspace](2026-12-19_pane_workspace_plan.md#boundaries)
where present.

**Cambium owns the shared inspector and editing controls.** It presents
the component metadata, resolves CSS, lays out the result and handles
input, focus and accessibility. An app can supply a local catalog and
settings provider without loading Graphshell's host workspace.
Scenograph supplies scene appearances and their bounds. Each app
publishes its supported parts, slots, states and actions.

To resolve a pick, join the current mounted part to its placement, then
its definition, bindings and current offers. A repeated row or mirrored
widget needs its own occurrence. Refuse a stale generation before routing
input. A style for one row requires a stable key that the owner agrees
to persist. A list index can never substitute for one.

#### Three ways to edit the same part

**Appearance.** Generate controls from named properties. Allow scoped CSS
over published parts and states. Show the applicable rules in order, the
value after variable resolution, its source and any limit that changed
it. Editing a control changes its declaration in the draft. If a rule
wins instead, show that rule and offer to edit it. Clearing an override
reveals the next applicable value. Preserve expressions and comments
when changing one field.

For example, follow the shell control height from Tabard's measure
through the shell default and any app override to a local rule. Apply
the host's minimum target size last and report both requested and used
heights. Resolve competing CSS rules with the same cascade in the
preview and the running surface. Report the source declaration and any
host constraint separately.

**Layout.** Move or copy a placement into an advertised slot. Check
accepted roles, capacity, ancestry and ordering before preview. Change
the order, grouping, docking, compact variant or overflow destination
through the same operations from a drag, a keyboard list or text.
Select a variant from the space the parent allocates, independent of the
child's resulting size. Keep one active control and one focus target
through a variant switch. Restore the last usable arrangement on failure.

**Behavior.** Bind an admitted reading to a compatible presenter.
Offer a readout even when the owner offers no write. Adding adjustment
buttons requires matching actions and units. Expose **Connections**
from C6a. Moving or restyling preserves the subject rule. Changing that
rule previews the old and new targets. Validate live authority again
on invocation. A copied control carries no live target or permission.

**Illustrative TOML and CSS for one placement.** This is a proposed
editor representation. The part names and bindings are examples.
The host supplies the placement boundary for the stylesheet.

```toml
[placement.reading_zoom]
definition = "reader:page-zoom"
slot = "reading-pane:status"
follow = "active-page-in-this-pane"
wide = "value-and-steps"
compact = "value-and-menu"
```

```css
[part="value"] {
  font-size: 18px;
  color: var(--tabard-color-text);
}
[part="steps"] {
  --cambium-shell-control-min-height: 36px;
}
```

Publish a versioned list of selectors, properties, states and permitted
value types for each part. Resolve selectors inside the chosen scope.
Check variable references and their final values. Reject a rule that
escapes the scope, loads resources, probes private state or overrides
protected focus, input or trust affordances. Keep invalid text available
for repair alongside the last valid preview. CSS can affect measurements.
It cannot reparent controls, assign actions or select a private subject.
Render a custom-painted part through the same validated role values only
where the renderer advertises a mapping. Show unsupported rules. Keep
host chrome, guest document styles and nested providers in separate
scopes. A replacement inspector remains subject to D19. The host retains
an independent inspection and recovery path.

#### Apply, undo and reuse

1. Choose **what** to change and **where** to save it independently.
   Editing a placement, changing a shared definition and detaching a copy
   have different followers. C3's scope and movement rules govern storage.
   An app-wide token stays app-wide. A pane-specific style needs a
   separately supported placement override. Show the affected uses before
   Apply. Keep the shared definition intact on a personal edit.
2. Preview an isolated draft with allowed observations. Publish geometry,
   hit targets and accessible bounds together. A preview cannot dispatch
   a command, acquire a new grant or write through a settings provider.
   Cancel restores the current live arrangement. Re-resolve it if the
   source changed during preview.
3. Apply one guarded edit in one owning scope. Validate the part version,
   bindings, slots, style and current owner revision. On conflict, show
   the changed keys and retain the draft. Separate writes to different
   owners visibly. Reuse the owner's revision guard for a setting.
   A multi-part edit needs one definition write or an owner transaction.
   Undo checks the resulting revision and reverses just that edit
   against current data. See
   [workspace authoring](2026-12-19_pane_workspace_plan.md#capabilities-and-done-conditions)
   for project sources.
4. Reuse a definition, copy it with new identity or export a reviewed
   arrangement under C7. Preserve required versions, named roles and
   parameters. Omit observations, grants, history and private targets.
   On import, show resolved, missing and incompatible parts before Apply.
   Apply explicit migrations by key and version. Retain unavailable
   declarations for repair. Never redirect by label.
   Keep a host-owned route to disable overrides and recover the built-in
   interface, including when reopening a broken arrangement.

#### Done when

- **One reading, several controls.** Run the opening example with two
  pages and a graph camera. Inspect, duplicate, restyle, resize and cancel.
  Verify zero zoom requests and saves. Apply the arrangement, then use
  one step and observe one request to the intended page. Remove the copy
  and verify the original still works. Repeat by keyboard and accessible
  actions on native and web hosts.
- **Independent edits.** Change a shared style with two followers and
  one detached copy. Override one follower, edit the definition again
  and clear the override. Inspect the winning rule at each step. Switch
  between text and controls. Undo the layout after a zoom change. Keep
  the live zoom, caret, focus and unrelated settings.
- **A second app.** Use Pelt's settings owner to edit a named shell
  property and a published part. Exercise the same editor without the
  Graphshell workspace runtime. Check the local setting survives restart.
  Transfer just the style to another participating app. Report unsupported
  parts and verify unrelated controls retain their appearance and actions.
- **Custom paint and recovery.** Inspect a Turnstone Map label and a
  recent-item outline. Change a published paint value, then change the
  Focus rule separately. A page stylesheet cannot reach either. Check
  revoked data, a replaced owner, a removed part, a malformed draft, high
  contrast, reduced motion, narrow overflow and keyboard reset. No stale
  hit or private reading survives. Run the remaining
  [owner checks](#adoption-and-acceptance-by-owner) for each advertised
  capability.

### C7. Package admission and lifecycle

**D18, D19, D23 and D24.** Extend the existing mod manifest with typed
references between contributions, and close `document-host`'s
[`undeclared_record` permissive arms](../../../host/crates/script/document-host/src/mod_loader/loader/contributes.rs)
so `Action`, `Reading`,
`Widget`, `SlotProvider`, `CircuitNode` and `Theme` records fail activation
with rollback unless declared in `[[contributes]]`. Use the
[mod project](2026-11-25_mod_projects_plan.md) authoring loop for custom
code and extend `authoring.rs` beyond `src/` and `fixtures/` to track
declarative project TOML directories, recording an open-time file hash
guard in the visual editor so concurrent disk edits surface as conflicts
independently of `last-good/`. Keep declarative edits available without a
compiler. On web builds (`D23`), run admitted Wasm mods in terminable Web
Workers with load-time module memory maximums under
[guest runtime](2026-11-21_guest_runtime_plan.md) D1, D4 and D5 where
supported, and report `mod-projects` D46 target refusal reasons where a
target omits guest execution.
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

**Application boundary.** [Graphshell applications W7–W8](2026-12-19_pane_workspace_plan.md#w7-run-an-authored-application)
use this portable environment as the interface graph of a launchable
application. This plan owns command, contribution, workflow and export
semantics. The workspace runner resolves entry points and requirements,
activates the result and exposes the running application for inspection.
An exported toolbar or saved layout need not be an application.

**Portable definitions.** Export a command, custom icon, binding profile,
widget, toolbar, replacement menu, context provider, linked surfaces or
a whole environment. List the selected roots, referenced definitions and
versions, required providers and capabilities, compatible subjects and
typed slots to fill locally. Show dependencies and scope changes for
review before applying an import.
Carry definitions and links, not live readings, private subject identities,
UxTree hashes, grants or executable authority. Resolve each slot again.
An absent provider or refused capability leaves a repairable reference.

**Install or copy (D28).** Inspect one shared definition and its
requirements before choosing what to do with it. A workflow can supply
a command. A pane recipe can compose existing renderers and readings.
Neither needs a new script just to make it installable.

| Choice | Owner and identity | What happens later |
| --- | --- | --- |
| Install | Admit a declarative mod through the existing manifest and loader. Bind its contributions to the package and their declared IDs. | Reload, disable and removal follow the mod. Preserve references to unavailable contributions for repair. |
| Copy | Create a new local definition in the chosen writable library or project (D18). Editing the copy does not edit or install the package. | Changes to the original do not update or remove the copy. It remains editable even with missing providers. |

For a copy, remap references among definitions actually copied together.
Keep external references, including child programs, operation contracts,
version constraints and explicit provider pins. Preserve a compatible
role as a role, not as a pin to the sender's current implementation.
Resolve local sources and permissions afresh in both paths. Inspecting,
installing or copying a recipe must not invoke it.

**Check:** install and copy the same workflow and pane recipe side by side.
Edit only the copy, reload the package, then remove it. The copy still
works with independent providers. If the removed mod also supplied a
required operation, the copy survives and identifies the unmet reference.
Reject a same-named but incompatible replacement. Restore the provider
and recheck admission without rewriting the copy or the installed IDs.

**Application export uses the project, not the running session.**
Resolve an explicit application root against one coherent source snapshot.
Walk entry workspaces, commands, child programs, port schemas, defaults,
styles, migrations and assets by typed references. Show what included each
member and why a dependency remains external. Check declared scope and
redistribution authority per member. Review exact versions or portable
replacements for private collection inputs. Where the definition calls
for a local source, preserve the typed slot, never the resolved local
value. Block a required private dependency with its reference path rather
than dropping it or substituting a live head.

Review source text as well as compiled values. An unused declaration,
a comment or a literal path in an otherwise eligible file can disclose
private material. Require a reviewed portable source when the original
cannot travel. Revalidate the resulting graph. Fail if inputs change
under review. Keep the approved content identity distinct from an app ID,
a revision label, optional Git provenance and the locator that supplied
it. A modified working tree cannot be attributed to a clean commit.

**Recipient.** Verify the content before trusting the supplied index.
Reopen it with the ordinary reader and compare its resolved definitions
to the reviewed selection. Show publisher evidence or its absence,
changed requirements, unsupported targets, required roles, optional
degradations and grants still needed. A valid historical release need
not be the latest; a fetch location proves neither authorship nor currency.
Inspection must still work without compatible providers. Choose local
bindings and admit each operation through the existing host policy before
activation. A pass through the project editor, Git, a carrier or an
application import cannot turn data into a permission.

**Done when:** an untrusted contribution cannot replace a host ID, claim
a reserved surface, request undisclosed state, smuggle a second action into
one authorized click or retain access after unload. Verify a failed reload,
an unsupported host, rollback and recovery without losing personal edits.
Import the four-study arrangement under another identity with a provider
missing and one read denied. Verify the remaining links work and that
repairing the provider cannot restore the original person's access.

### C8. Nested programs and their spaces

[History](#c8a-make-a-command-from-history) can supply an example for
a new draft in this editor under D47–D48.

**D42.** Open the same workflow pane from Customize and from the
palette. Give it the same placement choices as a personal pane. Editing,
inspecting or exporting a definition never runs its actions.

**D15.** A command can have a program behind it. A chain is the linear
case of a functional circuit. The invoking host evaluates the typed wiring.
A script has declared ports even when its internals are opaque to the editor.
A compound node exposes a small signature at its boundary. Opening it shows
the definition or a particular invocation; make the distinction conspicuous.

| Record | Identity and contents | What can change it |
| --- | --- | --- |
| Definition | Program ID, immutable revision, typed input and output ports, nodes, wires, fallback policy and referenced child revisions | An authored edit creates a new revision. |
| Execution plan | Definition revision, resolved schemas, explicit data dependencies, effect order, required capabilities and resource bounds | Validation and lowering, not camera position or display order |
| Instance | Parent run, call site, instance path, pinned revision, activation and step correlations, per-instance state | An admitted invocation, host results and cancellation |
| Spatial observation | Source, coordinate frame, field or feed revision, tick or cursor, value and validity | A declared source publishes a new sample. |
| Spatial trigger | Rule revision, field binding, transition, allowed causes, subject rule and operation | Editing changes the rule. A matching observation can request a dispatch, not change the rule. |
| Projection | View and instance path, visible members, folds, layout, selected time and overlays | Viewer edits; camera and focus remain local. |

A Mere relation does not execute merely by existing. Lower only declared
program nodes and typed wires. Resolve child signatures and expand their
dependencies before detecting cycles, including those hidden across a
boundary. Reject zero-delay cycles and recursive expansion without a bound.
An event arriving on a later tick is a new activation, not a back edge in
the current DAG. Give external effects an explicit ordering dependency.
Reuse pure results only with matching input revisions, scope and authority.
A redraw, a cache miss or an inspector request must never schedule a write.

**Execution boundaries.** Use the same plan format for a local gesture
and an admitted resident run. The host schedules ready steps, supplies only
declared inputs, checks returned values against the output ports and
submits requested effects to their owners. Keep Hest a contract and Mere
the home of editable relationships. A local control needs neither a resident
nor a guest runtime to run built-in nodes.

Give a custom node a versioned signature and a provider reference (`D23` and
`D24`). Use the existing Lua bindings for their admitted purpose or a
compatible component world over the Hest-aligned typed WIT interface.
Check actual imports against the selected WASI profile
([W6 and W7](2026-12-17_wasm_components_plan.md#w6-know-what-a-component-actually-requires)).
On pure UI and circuit worlds, virtualize clocks to the circuit or frame
tick. Seed only `wasi:random/insecure` and `wasi:random/insecure-seed` per
activation (`(run_id, step, attempt)` or frame generation). Omit
`wasi:random/random`; a component requiring secure randomness cannot run
as a pure node. Meter Wasm turns by deterministic instruction fuel
plus `table_elements` and `instances` limits, keeping native watchdog epochs
and web worker termination (`guest_runtime_plan` D1, D4, D5) as outer hang
guards. A node that needs a new interface must declare it and obtain
admission. A pack still cannot call another pack through a child. Validate
runtime availability, capability requirements and budgets before dispatch.
Mark unsupported nodes and apply C2's failure rules rather than silently
running them in a more privileged host.

For resident execution use Servitor's run identity and gate. Keep the
execution plan distinct from GB4's advisory guidance. Correlate requests
by the existing (run ID, step, attempt, binding generation) tuple plus the
instance path for inspection. A late reply to a replaced child must not
complete its successor.

Turnstone's existing resident log omits action payloads; do not treat it as
a value cache. A resumable circuit needs an admitted checkpoint or must
reacquire its inputs and revalidate before resuming. Persist intent before a
consequential dispatch and reconcile uncertainty on recovery. Parent and
child receive only their own admitted scope. A circuit edit cannot change an
already running version. A fresh version needs fresh checks.

**Editors and linked reload (D26–D27).** Use a list, a wiring
view and TOML as projections of one versioned program. A simple list can
become a branch without changing its command ID. Preserve stable call
sites, explicit result cases, join inputs and child revision references
when returning to the list. Represent branches as nested rows, not a
flattened order that executes both arms. A conditional join takes a value
from the selected arm. A join of independent requests waits for the named
outcomes, including failures. Neither presentation order nor diagram
geometry sets execution order.

Pin each invocation to its complete program and child revisions.
New calls use the newly activated revision. Let prior calls finish under
their original bindings only while those bindings remain valid. Removing a
provider or losing permission takes precedence over pinning. A changed
generation cannot fulfill an old ticket, and an old completion cannot
write into a replacement view. Reconcile outstanding external effects even
when the view that requested them has gone away.

**Check:** pause before a child call. Edit that child from TOML, inspect
the changed branch in the list, then activate from the wiring view.
The old call must still enter the original child; a new call uses the
new child. Inspect both runs from all three views, including the original
source location. Repeat with the original provider unloaded and with
permission withdrawn. Neither run can borrow the other's completion.

**Spatial inputs and triggers (D16).** A feed publishes ordered records
with a source revision, cursor and gap indication. Declare whether the
consumer needs every event or just the latest sample. An overflow cannot
silently turn one into the other. A field samples a
value or membership in a named frame at a particular simulation tick.
A portal connects named boundary ports across instance paths with a type,
direction and timing rule; navigation through a portal is a separate action.
A portal carries neither a global object pointer nor an inherited grant.

Treat the input event sequence, simulation tick, circuit activation and
presented frame as different clocks. The inspector should label which
sample an activation consumed and which frame first showed its result.
For Cartography, consume the field owner's report at a simulation tick.
The query picks candidates; test the appearance's reference point, boundary
included. Pause freezes field time and reseed starts a new epoch. An initial
match, including after reset, is a reading. Camera movement never counts.
Do not infer a crossing from rendered geometry between samples.

Retain the appearance, binding generation, epoch, tick and reported causes
of a transition. For motion, include evidence from the owner about what
moved that appearance in that tick: a C4 drag ID, a solver step or
another attributed change. Pointer-down elsewhere is not evidence of a
drag. An absent drag ID is not evidence of physics. A missing body or
invalid point is not an exit.

Require an explicit match for a combined cause. If the owner cannot
distinguish causes, show the reading and explain why the trigger could not
run. Deduplicate by rule and transition identity, not by frame. Apply
declared overlap and re-entry rules over observations without changing
the owner's membership test.

Queue a matched request outside rendering and recheck the current target
and grant. A rule cannot turn an observed drag into a trusted user gesture.
Route graph changes through the participant gate. Use the existing watch
and cascade budgets for resident behavior. Never drain a cascade recursively
from a physics callback.

**How to read a space (D17).** Open a child in place or in a linked pane.
Keep a path of call sites from the root and show the selected instance,
revision, clock and tick. Return to the parent at the originating port.
The list view follows the same path and selection as the canvas. Label
host, script, simulation and resident work at their boundaries. The path
is a program path, not a list of carrier hops. At a mounted guest show
only the admitted ports and disclosed state. Preserve refusal, disconnect
and lapse without exposing private inner instances.

| Mode | What the person can do |
| --- | --- |
| Edit definition | Change the draft and inspect its uses. Applying makes a new revision. Running instances stay pinned. |
| Inspect run | Select an instance and follow current values, pending requests and outcomes through its ports. Opening the definition is an explicit switch. |
| Replay | Scrub an admitted recording. Label gaps and redactions. Never query live values to fill a gap or dispatch a recorded effect. D5 input replay is a different action. |

Keep four questions answerable at any selection:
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

Run the built-in circuit with the resident offline. Refuse an unavailable
required guest before any effect. Interrupt a consequential resident request
and reopen in reconciliation. Inspect the two instances side by side, then
replay a recording with a missing value while the live source changes.
Verify that replay neither fills the gap nor resubmits a request.

Make the same appearance enter by dragging, by physics and by changing
query eligibility. A drag-only rule requests once on drag entry. Enable
each other cause explicitly and verify its effect in isolation. Try an
unattributed move and a simultaneous drag and query edit. Repeat the same
tick, reset, pan, change zoom and revoke the grant before delivery.
Check both the recorded reason and the number of accepted actions. Inspect
an opaque child across a relay: a lost session stays distinguishable from
a refusal, and neither the canvas nor the list reveals the hidden path.

### C8a. Make a command from History

**D47–D48, design.** Select a range or individual events across
participating panes and applications. Choose **Make command**. Open the
selection beside a new draft in the D42 workflow pane. Leave the actual
workspace, Back cursor, undo stacks and earlier run untouched. Keep the
original evidence available for comparison only while disclosure permits.

#### Clip and review

In Turnstone, open Almanac from Map, select a passage in Read and clip
it to a note chosen in Knot. Look up a different page while the write
is pending. After confirmation, open the destination beside Read.
Suppose both applications can explain the handoff and expose the
operations below. The final placement is an illustrative operation.

| What you pick in History | What the draft offers |
| --- | --- |
| Only the notebook insertion | A named preset for the exact clip operation. Supply a passage at use and choose the destination each time |
| Only the final placement | A command taking a note as input. If the owner proves which earlier step supplied that note, offer **Include clip** separately. Leaving it out avoids a write |
| The insertion and the placement | A workflow. Wait for confirmed insertion before revealing the same destination. Keep the new reader beside the original showing |
| The full interval | Review the selected page opens too. Remove the unrelated lookup. Treat passage selection as an input choice. Group the request and receipt for one write together |

Name the third version **Clip and review**. Bind the passage to the
selection of the invoking Read pane. Choose a note at use. Give both
steps the same destination binding for this run. Require a successful
receipt for that destination before the second step. The ordering edge
and the note input serve different purposes. A receipt that confirms a
revision alone cannot supply a missing note address.

Try a different page and a different destination in preview. Only the
input rules, the placement and the wait should survive. Save one named
command. Put it on the selection menu, bind a key, drag it onto the
canvas or use it as a child of another workflow. All uses point to the
same definition under C2 and C8. Invoking it on another page must never
clip the example passage by accident.

#### Select evidence across windows

Open **History** from a pane, an inspected result or the workflow
editor. Start in the initiating scope. Add admitted panes and apps by
name. Show owner, operation, target role and outcome where permitted.
Allow a range, checkboxes and keyboard selection. Keep individual picks
when filtering. Review the complete still-disclosed selection before
saving. A contiguous range on screen can mix several independent tasks.

On the canvas, drop the selection into the workflow pane to see the
same calls as connected nodes. Expand one call back to its permitted
example. A solid input wire belongs to the draft. A suggested producer
stays separate until included. Rerouting a port edits this draft alone.
Preserve that distinction in the list and keyboard commands.

Give **Follow inputs** the same meaning as
[following an influence](2026-12-19_pane_workspace_plan.md#w3b-follow-an-influence-across-owners).
An owner can attest that a particular output supplied a particular
input. Across apps require the accepted handoff and evidence of use
under the matching generations. Preserve local order and explicit
dependencies. Overlapping clocks, equal text, adjacent rows, visits
and similar layouts cannot supply missing wires. A destination picker
and a write can be two phases of the same operation.

Show selected calls separately from suggested producers. For each
unsatisfied port offer **Include step**, **Use input** or manual repair.
Expanding a suggestion shows its own requirements and effects before
acceptance. Never include an upstream write merely to obtain a value.
If the author removes a producer, keep its consumers and reopen the
affected inputs. A missing required input blocks Run. A person can
still save an incomplete draft. When a prior dependency is private,
show only the input role the consumer itself publishes.

#### Record example

A past layout can describe a placement. A workflow trace may identify
the definition and requests. Neither guarantees that all values or
results survive. Use only evidence each owner already permits. Never
extract executable commands from trace strings or a sequence of clicks.

If material is missing, choose **Record example**. Select the apps,
panes and allowed operations for this demonstration. Show which owners
accepted and which cannot participate. Each participant keeps a visible
recording indicator and a local stop control. Opening another window or
moving focus does not enroll it. A replacement instance needs fresh
admission. Stop on a scope change that invalidates the session. Reopen
disarmed. Offer **Stop and review**, **Discard** and **Clear**.

Recording observes real actions. A clip made during the example really
writes the note if approved. Discarding the recording cannot undo it.
Capture declared operations, binding choices and permitted correlations
under C4. Exclude raw typing, passwords, clipboard contents, private
bodies and live credentials. Keep detailed capture, snapshots, replay
and future automation separately controlled. A local owner may supply
a typed port without sharing the example value. A one-use
[draft offer](2027-01-01_personal_meres_plan.md#decisions) expires on
its original terms. Every later run needs new eligible inputs.

#### From observations to an editable definition

Keep the following distinctions in the host. These are proposed
responsibilities, independent of the owner's storage format.

| Item | Information needed | Lifetime |
| --- | --- | --- |
| Example | Disclosing owner, scoped event reference, instance and revision, operation, target role, permitted outcome and gaps | Bounded by the source and recording scope |
| Contribution | Producer occurrence and output, consumer occurrence and input, allowed evidence of use, distinct completion dependency | Inspector only. A proposed wire requires review |
| Draft | Stable new call sites, C1b declarations, parameter choices, result wires, explicit waits and unresolved inputs | Author's editing scope |
| Saved command | Reviewed references and contracts, prompts, input rules, effects, control flow and revision | C2, C7 and C8. Exclude history records, sample payloads, live offers and tickets |

1. **Identify the operation.** Resolve the qualified owner declaration.
   Keep a choosing clip distinct from a clip to the default note.
   Coalesce phases by original invocation and attempt. Two deliberate
   identical invocations remain two calls. A failed attempt followed
   by a retry needs review. A confirmed compound operation stays one
   call unless its owner exposes independently usable parts. Never
   expand a child and also dispatch the parent.
2. **Generalize the inputs.** Offer the current selection, a typed
   prompt, an admitted pin, a permitted explicit constant or a previous
   result. Show what will change on the next use. Capture the invoking
   showing before a prompt takes focus. Recheck subject, selection,
   destination and provider generation before dispatch. Never fall
   through to the pane that happens to have focus now.
3. **Wire dependencies.** Show a receipt wait separately from a typed
   result. Order independent writes explicitly. Ask before converting a
   manual check into a branch or repetition. One example establishes only
   the path taken. Keep an unresolved human decision as a prompt or
   pause. A gesture with no declared equivalent
   remains a manual step or is omitted explicitly.
4. **Review before running.** Show all reads, writes, data crossings,
   missing owners and remaining prompts. Use fixtures or owner dry
   runs. Opening History, following an input, preview, save, export and
   trace inspection issue no domain effects. Saving cannot schedule
   the command or authorize an unattended trigger. Require an explicit
   new invocation and current checks for every real effect.

**Failure and recovery.** An acknowledged dispatch can still be awaiting
Knot. A changed selection before dispatch stops that call. A refused or
cancelled insert cannot open a success path. If confirmation is lost,
reconcile the original attempt with its owner before any retry. If Knot
confirmed the write and then the reader closed, report **Saved · View
unavailable**. Offer to retry just the view with a revalidated target.
Do not insert again. Clearing history cannot erase reconciliation state.

**Done when** select a sparse sequence and a range from the same
two-app example. Select just the reveal and demonstrate both a version
with a note input and one with the clip included. Compare list, wiring
and TOML round trips. Exercise a missing producer, interleaved unrelated
lookup, repeated identical clips, opaque child, expired offer, replaced
pane, delayed receipt and a refusal. Verify a fresh invocation on
different inputs. Inspect an exported definition for retained sample
material. Verify no write during authoring, exactly one approved insert
during the full successful run and zero inserts during a reveal retry.
Repeat by keyboard and with one participant unavailable. History
withdrawal must remove protected labels and suggestions immediately.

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
| Turnstone desktop, web and retained viewer | Run the [zoom dial](#c6b-zoom-dial-acceptance), [authored control](#c6c-author-buttons-and-groups) and [block pane](#c6d-block-based-panes-and-saved-queries) checks. The toolbar, overflow, pointer menu, omnibar, shortcut, scenario runner and applicable pack reach the same command and target. A link under the pointer can differ from the focused page. Test Reload/Stop during a load, Keep/Drop, both histories, a locked graph selection and missing web runtime capabilities. Compare `turnstone/ports/graphshell/src/viewer_commands.rs`. |
| Knot | In `knot-editor/apps/desktop/src/workspace_commands.rs`, keep nested File, Edit, View, Document, Site and Packs groups. Menu, flattened search, toolbar and shortcuts agree about document, editability, disabled reason and actual binding. Reordering cannot turn a saved tree index into another operation. |
| Woodshed, Hocket, Redshank and Ringdown | Exercise panels and transport in `woodshed/crates/woodshed-views/src/stage.rs` and each port's independent host. Ringdown's `woodshed/crates/ringdown-model/src/{input,command}.rs` has Note and CC, Trigger and Release. Preserve arming, source, learn mode and momentary release through focus loss, disconnect and rebinding. Keep UI work out of audio callbacks. |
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
authoring a preset and typed sequence, shaping a group, binding a button
to a script, creating a widget, changing an icon, docking, assigning a menu
provider, tracing a failed activation and restoring defaults. Show how to
inspect a reading, customize and undo in one scope, connect instruments,
resolve a conflict and share an arrangement. Show how to make a personal
pane from fixed blocks and a saved search. Publish the extension contracts
with compatibility and refusal examples. Update each adopting app's own
settings and help at adoption.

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
- 2026-12-14: D9 to D14 settle scope, reading identity, coordination,
  customization, instrument behavior and the dial gesture. Added the
  Turnstone acceptance scenario and identified the missing leaf and
  accessibility routes. These are test requirements, not runtime results.
- 2026-12-15: D15 to D17 settle execution, spatial triggers and the nested
  editor. Corrected the field membership finding and identified where
  motion needs attribution before a rule can request an action.
- 2026-12-15: Revised the four open recommendations after review: promote
  or fork between scopes, slots inside a surface, the existing primary
  row, and icon previews before a composer. None is ruled.
- 2026-12-16: Audited live code and sandboxing boundaries across the stack
  and recorded D18 to D25, settling visual edit ownership, pure declarative
  surface slots, secondary toolbar subject bindings, full-scope slot-bound
  icon tools with W2 decode caps, GuestLeaf and Path-A clip isolation,
  virtualized deterministic WASI with fuel metering and web workers, the
  Hest-aligned CBOR WIT command and reading taint contract, and
  SettingScope plus hest KeyChord alignment.
- 2026-12-17: D23's native half landed as `host/crates/script/guest-sandbox`,
  which replaces the engine, limits, WASI, log and watchdog code each of the
  five component hosts kept for itself. Every call gets fresh fuel and a
  fresh deadline. Memory is capped across all of an instance's memories,
  tables and instances are capped, and logs are bounded. Pure worlds read the
  host's tick (`set_tick`) and seeded randomness (`set_seed`) and trap if
  they wait. No world is linked sockets. Passing a frame or circuit tick from
  the panes, and the web worker half, remain to build.
- 2026-12-25: C6b's dial landed. Sprigging has `Dial`, a stepped leaf
  (Cambium e5b217e4). The drag, key and assistive handling Rootstock kept to
  itself is now `cambium::leaf_host`, and contributed panes use the same copy.
  Turnstone (d288eebe) has the pane, opened by "Open zoom dial", and
  `Action::PageZoomSet`, which sets a chosen step with the checks in/out and
  reset get. Tests in `src/zoom_dial/tests.rs` cover the four routes, the
  cancels, the clamp, the refused step, a stale report and both failing
  controls. `scenarios/zoom_dial.scn` and `zoom_dial_clamp.scn` run keys, a
  drag, Escape and the 12.0 restore in the real app. The first run showed that
  contributed panes never painted keyboard focus; they do now.
- 2026-12-25: Open in C6b: assistive steps through the platform adapter with
  a real screen reader; revoked access, a replaced page and an overlay in the
  real app, which only the unit tests cover; a second page and the graph
  camera in view during the drag; and the web mirror. The dial follows the
  page in use and cannot be pinned to one. Contributed panes do not yet pass
  modifier keys to a leaf with pointer and wheel input.
- 2026-12-30: D29 adds button and group authoring to C6c. The checks
  were written before Turnstone shipped the button editor.
- 2026-12-30: D30 to D33 settle adjustable shapes, divided groups,
  secondary gestures on the primary row and writing scripts in place.
  C6c checks the seam, focus on each member, original menus through the
  palette and shared versus forked commands.
- 2026-12-30: D34 adds C6d for searchable block-based panes, including
  Settings as a default layout and saved queries as sections or panes.
  These requirements preceded Turnstone’s saved query and block editors.
- 2026-12-30: D35 to D38 settle search scope, inline controls, live row
  movement and query customization. On visual density, Mark: “I'm a
  little conflicted, but we can always scale back if it turns out that
  it's too busy”. C6d calls for comparing compact and expanded results before
  reconsidering the presentation.
- **2026-12-30.** Integrated the December 28 composable interface ruling
  as D39. C6e links control and block authoring to the shared Cambium
  inspector. The new editor and its acceptance checks are planned.
- 2026-12-31. Recorded D40–D42 and reconciled Turnstone's C6c/d
  implementation with the remaining checks. The shared provider model,
  icon tools, general inspector, guest lifecycle, resident execution and
  cross-product acceptance remain separate from Turnstone's local UI.
- 2027-01-01. Turnstone now checks the reusable palette for stable
  placement IDs and migrates old kept and recent commands. The first
  dial placement used the native engine. 180 focused Windows tests
  passed. A native private
  desktop run saved a two-step workflow and opened its read-only replay.
  Packaged Chrome runs covered control gestures inside a pinned pane,
  query placement, all three workflow views, step/resume, export/copy
  and restoring a split after changing the base activity. The split
  exposed indistinguishable program copies. The picker and command
  catalog now qualify duplicate names without renaming the programs.
  See Turnstone’s command workspaces plan for the tested boundaries.
- 2027-01-01. D43–D46 define C1b publication and resolution. Existing
  product commands and saved surfaces are consumers to migrate, not
  evidence that the shared declaration contract has shipped.
- 2027-01-01. Recorded D47 and D48. C8a describes selecting an example
  across panes and apps, scoped recording, dependency review and fresh
  invocation. Design only.
- 2027-01-01. C1b introduces Hest declarations and resolution, the
  Graphshell address package and explicit Turnstone control mappings.
  Saving from a projection checks the current showing. Running a tool
  and confirming an owner result remain separate common-authoring steps.
- 2027-01-01. C6b–d in Turnstone: selecting another Read showing from a
  button carries that showing to zoom and notebook dispatch on both
  hosts. A subject can be shown twice. Keep the requested percentage
  for each view, not just the last confirmed scale. Both Settings
  surfaces edit a Lua definition without placing a button. Browser
  Settings indexes the reader, local notebook, Connections, command
  permissions and personal scripts alongside the existing sections.
  A command with no arguments must not silently discard an argument.
  In packaged Chrome, pressing the detached dial changed the original
  reader to 110%. A denied popup floated instead. With two readers,
  one remained at 110% while the pinned one reached 125%. The notebook
  owner confirmed one citation for a passage in that same target.
  A browser presenter forwards input to its writer. It does not gain
  desktop file authority or ownership of the outer browser's settings.
  D49–D52 supersede the open host questions here. See Turnstone's
  command workspaces plan for implementation and verification.
- 2027-01-02. C6c and C6d acceptance: test one direct pinned insertion
  and the same command from Lua with review, an exact 150% request and
  an invalid later argument with zero effects, a working web control
  beside a searchable desktop explanation, and a chosen file changed
  by another editor. Keep local copies intact on denial or conflict.
  A download request is not a confirmed write. These rulings do not
  change operating-system permissions, browser ownership or C8a.
