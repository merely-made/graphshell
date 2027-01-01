# Graphshell applications and the pane workspace

**Status: in progress, 2027-01-01.** W3a, W3b, W4a and W4b propose live connections, influence trails and a reservoir canvas with permission inspection. Platen supplies W1 outer pane placement and transfer. W7 now has a portable definition reader, entry preflight and typed workflow runner in Incipit. Host integration, editing, packaging and the combined workspace remain in progress. W0a sets out the inspectable application graph. W4c proposes deriving whole tools and navigation from relationships in user data. W8a proposes authoring an application on the canvas. W0–W8 group capabilities and checks.

**[The application is an inspectable graph](#w0a-the-application-is-an-inspectable-graph).**
Follow a part of the running interface to the rule that supplies it.
Reuse the rule, change the presentation or take a working selection
[into a new application](#w8a-author-an-application-on-the-canvas).

A pane gives a person somewhere to work on a subject. It can show a
document, arrange other panes, project data, or bring in an application.
A person can change the representation without changing the underlying
data, and can rearrange windows without losing what a tool follows.
They should not have to choose between three layout engines.

This is the library side of `turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md`.
That plan owns the user agent, its native and web builds, its migration
and retirement of the imported app. This one owns the common behavior
that both of Turnstone's implementations currently supply in part.
Graphshell is still a library. Its use does not require launching a
second application, connecting to Djinn or running a browser. The two-way
review is recorded in Turnstone as graphshell-synthesis D44. See
[W7](#w7-run-an-authored-application) for the common launch path and
[W8](#w8-author-inspect-fork-and-distribute-a-working-application) for
editing the running application.

## Decisions

- **D1. A configurable workspace runtime (Mark, 2026-12-19).** Refines
  the host library's role. Asked whether to supply (1) an embeddable
  runtime or (2) independent pieces assembled by each application:
  “1, as long as they're still utilizable in a modular fashion that 2 would lend itself to. no hardwire if we can make something configurable.”
  Ship the assembly and let applications use its parts directly. The
  assembly must be a customer of the same public parts.

  Links: area The stack · draws on turnstone:graphshell-synthesis D36, turnstone:graphshell-synthesis D6 · plans pane-workspace W0 · summary Provide a configurable runtime built from independently usable parts

- **D2. Cheap identity for navigable children (Mark, 2026-12-19).**
  New, conditional. Asked whether (1) an independently navigable child
  starts with a pane identity or (2) a tile gains one only on promotion:
  “i thought there were costs associated with 1 but if it can be cheap, sure”
  Plan for stable identity from the start, subject to the W1 cost check.
  The decision does not authorize a heavy session per child.

  Links: area panes · draws on pane-workspace D1, turnstone:graphshell-synthesis D9 · plans pane-workspace W1 · summary Preserve identity through tear-out on condition that dormant identities stay cheap

- **D3. Access belongs to the source (Mark, 2026-12-19).** Refines
  the distinction between a source and its presentation.
  “Treat origin and access as source properties (Recommended). Reuse any compatible view; each source determines which readings and actions are available.”

  Links: area panes · draws on pane-workspace D1, turnstone:graphshell-synthesis D32 · plans pane-workspace W2 · summary Bind compatible views to admitted sources instead of making a pane kind for each access mode

- **D4. Author workflows as well as surfaces (Mark, 2026-12-19).**
  Refines W3. “Author workflows as well as presentation (Recommended). Connect typed operations, results and failure paths; the browser owner still validates and executes each operation.”
  A definition may describe control flow. It cannot declare a successful
  result for a service, change its grant or bypass its reducer.

  Links: area The stack · draws on pane-workspace D1, command-surfaces D15, command-surfaces D24 · plans pane-workspace W7 · summary Author typed workflows while operation owners validate and execute them

- **D5. Both customization and project authoring (Mark, 2026-12-19).**
  Applies the existing ownership rule to whole applications.
  “Both personal customization and app authoring (Recommended). Edit the installed experience through overrides, or explicitly open or fork the application project and build a distributable definition.”

  Links: area The stack · draws on command-surfaces D12, command-surfaces D18, command-surfaces D19, command-surfaces D20 · plans pane-workspace W8 · summary Keep personal overrides separate from authoring and distributing an application project

- **D6. One runner (Mark, 2026-12-19).** Refines D1. “they should be the same thing regardless, right? isn't that what a reference browser for the stack should be: an exercising of the stack components?”
  On the clarified choice: “Yes, one runner (Recommended). Turnstone and an equivalent general host run the same definition through the same path. A branded build can bundle the providers.”
  The runner is shared library behavior. A separate Graphshell product
  or a resident is not required. Callers may still use W0 parts alone.

  Links: area The stack · draws on pane-workspace D1, turnstone:graphshell-synthesis D36 · plans pane-workspace W7 · summary Run the same application through one Graphshell implementation in branded and general hosts

- **D7. Inspect before activating code (Mark, 2026-12-19).** New.
  “An inspectable application definition (Recommended). Graphshell assembles it. Mods can add behavior, including startup workflows, through declared interfaces.”
  This is a choice about who assembles the application. Native linking,
  component instantiation and script interpretation remain implementation
  choices for individual contributions.

  Links: area The stack · draws on pane-workspace D6, pane-workspace D4, command-surfaces D18 · plans pane-workspace W7 · summary Open a declarative application root rather than running a startup mod to discover the application

- **D8. Give each loader the host's diagnostics sender (Mark, 2026-12-20).**
  “Give each loader its host’s sender explicitly, so two hosts can stay separate.”
  Outcome: applies W0. Bind the sender when constructing the loader, rather than
  at process start. Route each of the nine mod-loader emission sites through
  that binding. Exercise simultaneous hosts, refusal, quarantine, rollback,
  a full queue and a dropped receiver. A failed send cannot fall through to
  a different host. Preserve the observable reason for the loss.

  Links: area The stack · plans pane-workspace W0 · summary Route mod-loader diagnostics to its owning host

- **D9. Finish the six forwarding renames at the consumer boundary (Mark, 2026-12-20).**
  “Use the more precise implementation names, migrating all affected consumers together.”
  Outcome: new. Use `find_semantic_statement`, `find_held_semantic_statement`,
  `append_shown_properties`, `add_shown_classifications`, `set_node_nested` and
  `visible_link_segments_with_assertion_hides`. The last stays internal. The three
  graph mutations need the visibility of the old public entry points. Search the
  consumers before removing `find_assertion`, `find_held_assertion`,
  `append_node_properties`, `add_node_classifications`, `bear_nested` and
  `visible_link_appearances_with_assertion_hides`. Check each consumer against the
  same revision and preserve graph revision, selector and visibility behavior.

  Links: area The stack · plans pane-workspace W6 · summary Keep one name per graph operation and migrate callers together

- **D10. Pin installations and link development sessions (Mark, 2026-12-20).**
  “Pin the installed revision; offer linked development sessions
  (Recommended). In a linked session, show changes and allow configurable
  validated reload. Installing a revision stays explicit.” Outcome:
  refines D5–D7. Bind a development session to a named project within
  its checkout. A source edit, reload or recovered draft cannot update
  another instance's installation.

  Links: area The stack · draws on pane-workspace D5, pane-workspace D6, pane-workspace D7, mere:domain-adoption D11, mere:domain-adoption D12 · plans pane-workspace W7, pane-workspace W8 · summary Keep installations pinned and reload validated changes only in linked development sessions.

- **D11. Share an editable application codicil (Mark, 2026-12-21).**
  Refines D5 and D7. “yeah, i agree with the recommendations on all four.”
  On distribution: “An editable application codicil (Recommended). Include
  the reviewed portable definition, workflows, assets, dependency
  requirements and provenance. Open or fork it without the original
  checkout.” The edition stays immutable; the fork is editable.

  Links: area The stack · draws on pane-workspace D5, pane-workspace D7, command-surfaces D26 · plans pane-workspace W8 · summary Distribute a reviewed application revision with editable sources, independent of its original checkout.

- **D12. Providers can accompany the application (Mark, 2026-12-21).**
  Refines D6 and D11. Fourth accepted recommendation: “Allow a companion
  bundle (Recommended). The definition names requirements. An offline
  distribution can bring separately verified provider packages alongside
  it. Native installs stay with platform tools.”

  Links: area The stack · draws on pane-workspace D6, pane-workspace D11, long-runs D90, turnstone:release-hardening D3 · plans pane-workspace W7, pane-workspace W8 · summary Permit companion packages while keeping provider verification and native installation separate from the definition.

- **D13. Live readings between applications (Mark, 2026-12-30).**
  Refines D3. “Allow live readings across apps, with explicit connections and separate authorization for actions. (Recommended)”

  Links: area The stack · draws on pane-workspace D3, command-surfaces D11, command-surfaces D15, command-surfaces D16, command-surfaces D39 · plans pane-workspace W3a, pane-workspace W4a · summary Connect live readings across apps explicitly and authorize actions separately.

- **D14. Navigate by influence (Mark, 2026-12-31).**
  Refines D13. “i like the idea of following influence as a form of navigation.”

  Links: area The stack · draws on pane-workspace D13, command-surfaces D5, command-surfaces D12 · plans pane-workspace W3b · summary Follow a contribution from a result to its inputs or onward to its uses.

- **D15. The application is an inspectable graph (Mark, 2026-12-31).**
  Refines D5, D7 and D14. On “application itself becomes an inspectable graph.” Mark answered “Yesss” and asked to “flesh that out as a foundational principle in graphshell.”

  Links: area The stack · draws on pane-workspace D5, pane-workspace D7, pane-workspace D14, command-surfaces D26, command-surfaces D39 · plans pane-workspace W0a, pane-workspace W8a · summary Let a person follow working parts to their definitions and use the same parts to author an application on the canvas.

- **D16. Let user data shape the application (Mark, 2026-12-31).**
  Refines D15. “i'm especially interested in the graph of user data determining the structure of the application itself.”

  Links: area The stack · draws on pane-workspace D3, pane-workspace D14, pane-workspace D15, command-surfaces D37, command-surfaces D38 · plans pane-workspace W4c · summary Let graph relationships determine which working parts exist and how they connect under an authored rule.

- **D17. Automatic growth stays in a chosen region (Mark, 2026-12-31).**
  Refines D16. “Let a rule I enabled add whole tools, panes and navigation within a part of the workspace I choose. Preview changes outside it. (Recommended)”

  Links: area The stack · draws on pane-workspace D16, pane-workspace D5 · plans pane-workspace W4c · summary Let enabled rules realize tools, panes and navigation inside the chosen region and preview changes beyond it.

- **D18. Make a rule from one example or review a pattern from history (Mark, 2026-12-31).**
  Refines D16 and D17. Offered “Let me turn one example into a reusable rule and offer inferred patterns for review only. (Recommended)” Mark answered “1, history, no?”

  Links: area The stack · draws on pane-workspace D16, pane-workspace D17, command-surfaces D5 · plans pane-workspace W4c · summary Turn a chosen example into a rule or review a pattern suggested by permitted workspace history.

- **D19. Keep personal changes with the subject (Mark, 2026-12-31).**
  Refines D16. “Keep my changes attached to the same subject for its return. Let me pin the desk or make it independent. (Recommended)”

  Links: area The stack · draws on pane-workspace D16, command-surfaces D37, command-surfaces D38 · plans pane-workspace W4c · summary Restore compatible changes when the subject returns and offer pinning or an independent placement.

## Boundaries

This work belongs in the **host** workspace. Extend the existing owners
rather than putting application state in the contract root. A headless
endpoint, relay or client must still work without constructing a pane.
Cambium may consume contracts; it must never depend on this host code.

| Owner | Responsibility |
| --- | --- |
| Mere and each source owner | Domain facts, RDF and queries, authoritative revisions, disclosure and acceptance of writes. A local graph, a document and a carried projection need different adapters. |
| Graphshell | Inspect, resolve and run the application definition. Bind a pane to a source and projection, resolve what it follows, coordinate views, route commands and preserve the relationships when placement changes. Use Incipit for semantic arrangements and Platen for their tiled projection. |
| Cambium | Window and surface lifecycle, docking and split mechanics, control layout, event delivery, focus traversal, IME and accessibility. Receives a placement and returns interaction events. |
| Genet and Scenograph | Document layout and presentation, and scene layout and presentation respectively. The host supplies content slots. Graphshell's Cartography supplies graph-specific inputs. See the engine plan (`scenograph/design_docs/scenograph_docs/implementation_strategy/2026-12-19_scenograph_engine_plan.md`). |
| Application definition | Choose entries, requirements, initial arrangements, tools, commands, workflows, recipes and editable defaults. |
| Host and providers | Supply platform services, protected controls, implementations and authority checks. Preserve the actual owner of every operation. |

The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
still governs guests. A pane is a local context, not a protocol session.
A retained Cambium subtree and a projection over a carrier can both occupy
a pane. Whether one mounting contract can implement the other remains open
there. Nesting a Workbench does not re-export a guest or delegate a grant.

### What a mod supplies

Distinguish the loader's **mod** from the user-facing terms in
`mere/design_docs/TERMINOLOGY.md`. The loader manages a bundle's
identity, requirements, activation and removal. A Lua command **pack**
is a mod there: [command-packs D1](2026-11-24_command_packs_plan.md#decisions)
uses a single `mod.toml` with command contributions. The interface calls
data and script bundles packs and reserves mod for deeper extensions such
as Wasm components. The requested capabilities still need separate review.

The bundle is the unit of installation. A pane or command is something
it contributes. A workflow can implement a command or stay private to an
application. A pane recipe can use an existing renderer; a new renderer
requires an actual provider. Distributing the recipe does not distribute
a live pane, its subject or access to either. An application additionally
declares entry points and what to assemble at launch. The codicil is a
way to carry a revision, independent of how contributions are implemented.

For a shared workflow or pane recipe, offer **Install** and **Copy**
under [command-surfaces D28](2026-12-14_command_surfaces_plan.md#c7-package-admission-and-lifecycle).
Install manages the contribution with its mod. Copy gives the recipient
a separately editable definition with the same provider requirements.
Show which one a workspace uses. Copying a recipe differs from opening
a second live pane and from forking a whole application.

An [ordinary WASI command or HTTP handler](2026-12-17_wasm_components_plan.md#open-an-ordinary-component-in-a-pane)
can supply a run directly (Wasm components D3). Bind a pane to the run
as a source. Opening another view, changing its width or moving it
between windows cannot repeat the invocation. A saved tool can name a
component and input bindings without saving a running instance or authority.
Follow Wasm components D7 to D9 for explicit launch, last close and
Preview 1 adaptation. Restore can reattach to an authorized live run;
otherwise show a stopped view. Closing the last view can leave its run
local without creating a resident job.

| Question | Where to look |
| --- | --- |
| What do I install or build in? | A pack or mod and its declared dependencies, implementation, compatibility and requested capabilities. |
| What does it add? | A contribution. One bundle may declare several. A pane, pane adapter, presentation, servitor and command are different contributions. |
| Who can supply this operation or reading **now**? | An admitted provider with a live offer for this subject. It might be compiled in, loaded or reached through a session. A presentation can come from a reader or a running surface producer. |
| What starts together and how are the parts connected? | The application definition. It names requirements and binds contributions. A saved workspace records one use of it. |

Use [the existing manifest](../../../host/crates/script/document-host/src/mod_loader/loader/types.rs)
for `provides` and `requires` (dependencies) and
[`contributes`](../../../host/crates/script/document-host/src/mod_loader/loader/contributes.rs)
for the user-facing additions. The
[command plan](2026-12-14_command_surfaces_plan.md#c7-package-admission-and-lifecycle)
extends and validates the contribution vocabulary. A dependency name is
neither an offer nor a grant. A remote producer can satisfy a role without
installing the producer's application locally. One application can both
consume a guest and offer a projection of its own under the
[hosting contract](../technical_architecture/2026-12-06_hosting_contract.md).

## What a pane describes

Keep **containment** and **relationships** separate. A window displays a
space. A Workbench pane gives its contents a space in turn. Placement needs
an acyclic tree with one station per mounted pane. Relationships can cross
windows and branches: an Inspector may follow a selection in a different
space. A move changes the first structure. Only a binding that explicitly
depends on placement, such as “focused in my space”, should resolve a new
publisher because of that move.

| Lifetime | Keep | Never infer |
| --- | --- | --- |
| Authored interface | Pane kind and configuration schema, accepted source shape, fixed source or context selector, view recipe, links and placement intent | A grant, an OS handle or subject ownership from the saved layout |
| Saved view | Permitted local state per pane, such as a camera, reading anchor or selection; arrangement by graph and Forme | One global camera, a browser visit or a domain mutation from a presentation change |
| Live binding | Current source incarnation, publisher, admitted offers, target, revision and generation | Permission to act from a label, cached card, matching URL or reused ID |
| Presentation | Station, visible bounds, clipping and current input/accessibility target | Persistent content identity from a tab index, scene hit or texture key |

Use the [command plan's interface graph](2026-12-14_command_surfaces_plan.md#c1a-readings-and-context-bindings)
for authored relationships. Keep it distinct from the domain graph and
the execution graph. A workspace save describes the resolved working
arrangement and local view state; an exported recipe uses portable roles.
Resolve live bindings again when opening either. A projection can be
useful without the host ever receiving the underlying graph.

## How an application uses the workspace

The following is a proposed interface shape, not a second wire protocol.
Keep the existing types where they already carry the distinction.

1. **Register.** Split `PaneDefinition` into the facts about a view and
   the application's registration: provider, command contributions,
   availability, default placement and presentation settings. A registry
   belongs to a workspace or an explicitly shared catalog, not the process.
   Two compositions in one process may install different views.
2. **Resolve.** A `PaneSpec` names identity, kind, source, context binding
   and configuration. Resolve a fixed source or follow `ContextIndex`.
   Keep `Own`, `Follow`, `FocusedInOwnSpace` and `Application` as usable
   bindings. Resolve a view recipe against the current source offers.
   A missing source is not a request for the focused graph.
3. **Present.** The workspace joins the spec with pane-local state and a
   station. Ask the selected producer to present only when needed.
   Translate placement, input and accessibility using the same revision.
   Feed the resulting readings and actions back into the context index.
4. **Act.** A placement or binding edit changes workspace state. A request
   to open a URL goes to a registered application command. An edit to a
   disclosed record goes to its owner with the observed target and revision.
   One interaction can request all three; an accepted placement is not
   evidence of a successful navigation or write.

## Capabilities and done-conditions

### W0. One assembly, independently usable parts

Offer the workspace as embeddable state and operations in `host/`. Its
default assembly coordinates the registry, placement, context index,
source and view lifetimes, and routing. Use the same operations when
an application needs just one of those parts. For example, an Inspector
can resolve a published record without opening a local graph, and a
Workbench can place content without instantiating the standard tools.

| Boundary | Application supplies or selects | Workspace guarantees |
| --- | --- | --- |
| Assembly | Enabled components, producer and view registrations, initial arrangement, settings and command contributions | Validate required capabilities and schemas. Report unavailable combinations before replacing a working setup. |
| Operation | Target and observed binding, typed input or completion; clock and identity services where needed | Resolve once against current context, update the owning state, return observable changes and typed requests for external work. |
| Effect | Storage, transport, renderer, application operation or guest executor, with a scoped result | Revalidate the request and generation. Discard superseded work without addressing the replacement pane. |
| Save and reopen | Store, application data and portable bindings | Supply the workspace portion of the same save. Validate and rebind without becoming a second writer. |

Defaults are replaceable registrations and settings. Allow a host to
choose its catalog, placements, commands, coordination links, projection
recipes, tier rules and retention policy. Configure optional services
independently; omit code for unsupported targets. Changing a registration
never overrides a source's grant or the single-owner checks. The runtime
does not take over an application's main loop, platform services or
domain reducer.

**Done when:** exercise the supplied assembly and a custom composition
against the same registry, binding and placement tests. Replace a view
and a provider through configuration. Use the context and placement parts
independently without linking the full application, a resident or an
unrelated renderer. Reject a missing requirement explicitly. A second
copy of a reducer in the default assembly fails this target.

### W0a. The application is an inspectable graph

**D15.** A person can start with a working control, see what supplies
it, give that part a second use, and continue editing until the result
can open on its own. The running surface, Map, Roster, Inspect and the
project editor are views onto the same application. A person should be
able to leave the canvas for a list or source editor and return to the
same part and draft.

Make this a rule for Graphshell contributions. For each published part,
expose a way to find its definition or contract, occurrences, inputs,
uses, and supported edits. Support the reverse walk from a definition to
the showings it currently supplies. A provider can expose just a typed
boundary. Name that limit where permitted. Native internals, protected
controls and private state need no editable representation.

#### What the canvas can show together

| View | Select a thing | Follow a relationship | Owner of change |
| --- | --- | --- | --- |
| Data | A passage or citation | Source, target, tag, evidence | Its Mere or document owner |
| Presentation | A page showing, scene, field, pane or Forme | Represents, arranged by, projected into | The view or arrangement owner |
| Interface | A control, inspector row, style or shortcut | Reads, invokes, placed in, inherits | Its definition or an explicit override |
| Behavior | A predicate, coupling, script or program | Depends on, transforms, offers an action | The recipe or program owner |
| Access | An admitted app, device or capability | Can read, may request, has been denied where disclosed | The trusted access owner under W4b |
| Execution | An instance, applied force, delivery or outcome | Used this sample, completed this call | The reporting host. Inspect evidence without replay |

These are independently selectable views. They can overlap in one
scene or occupy separate panes. They are distinct from the temporary
spatial layers created by incompatible layout rules. A lens can expose
the two reasons for a row without showing every control in the product.
Changing visibility affects the projection alone.

**Identity.** Keep the issuing owner, stable declaration key and source
revision. Qualify a use by its instance path, a showing by its view and
occurrence, and a reading by its generation and sample. A selected
Almanac row, the query yielding it and two appearances of the row are
different edit targets. Names, coordinates and matching values cannot
substitute for those keys. Link a transient part to a durable ancestor
when possible. A missing key leaves the part inspectable only for its
valid lifetime.

**One graph for navigation, several authorities.** Resolve an authorized
neighborhood on demand. Owners keep their records. Graphshell joins
their published references under W3a and W3b. No global mirror of
documents, grants or private runtime history is required. A graph link
can describe a command without invoking it. Use the authored relation to
find what could happen, an effective binding to see what is connected
now, and an observation to explain what actually happened. An editor
submits a typed change to the selected owner with its expected revision.
The owner checks and reports the outcome.

**The inspector participates.** Put the inspector's count of supporting
citations on the canvas. Choose the same reading and a compact display.
Give its new instance a subject input. Close the inspector. The count
still works because the application refers to a published reading,
independently of the inspector's window or focus. Inspecting that count
can lead back to its binding, or sideways to the original display. For
a single observed count, offer only the disclosed sample until there is
a reusable source. Keep a host-owned way to reopen or reset the editor.

**Done when** a contribution can be located from its live control and
from its declaration, including a disabled and a repeated use. Exercise
both directions by canvas and keyboard. Resolve a styling override,
a field contribution and an application operation to their different
owners. Hide the inspector, revoke a source and replace a provider.
The surviving control must neither keep private material nor silently
acquire a new target. [W8a](#w8a-author-an-application-on-the-canvas)
uses this principle to build a new application.

### W1. Pane identity, composition and placement

**2026-12-20, Turnstone synthesis D59 and D63.** Incipit no longer keeps
a parallel `GraphTree` or its layout and navigation projections. Keep
the outline (`TreeTopology`, `derive_topology`, `ProjectionLens`), saved
arrangements and subgraph references. The resident graph owns its
`SessionSubgraphs` index. Incipit's independent `forme::pressure` policy
accepts presentation IDs and lifecycle states. Per-origin limits precede
the global limit. Only idle warm presentations are candidates for budget
demotion. An explicit origin sweep is a separate operation. This is a
recommendation to the owner, not authority to dispose a producer.

Graphshell owns the shared pane shell for inline focus, scroll, cursor,
layout and mount; Cambium supplies the retained runner and host callbacks.
A cached viewport size must not suppress owner updates at the same size.


Separate the definition of a kind from the application's registration.
Retain source shape, configuration and view schemas, multiplicity,
capabilities, persistence and placement policy. Keep renderer factories
and provider instances out of saved data. Turnstone's `PaneContent` and
`PaneRenderer` enums must not become dependencies of the library.

Use one placement operation for split, stack, float, dock, reparent
and move between windows. Validate the entire destination and old custody
before committing a move. Carry descriptor, local state and the producer
binding together. Reattach the presentation if its host changes. Retain
the source's identity separately from its appearances and from a station.
A duplicate view needs independent identity. A tab is a handle.

**Identity is not activation (D2).** Keep a compact key with the
navigable child. Give the child its identity when it enters the
arrangement, not when a window is created. Transfer it rather than
minting a replacement on tear-out. A second view of the same member has
a different key. A tab handle, preview, ordinary scene mark or document
element does not allocate a child pane. A saved identity is not a live
action token.

Reference shared definitions and existing source records. Allocate
overrides, follow links and view state sparsely. Mount producers and
retained views on demand. A background download, active playback or
unsaved edit may keep work alive by explicit policy, never merely because
a pane exists. Retain the identity and resumable state when evicting an
idle presentation. Update affected bindings rather than walking dormant
siblings on each frame.

**Cost condition:** compare the same saved arrangement with and without
the added identity bookkeeping, at fixed visible content and increasing
dormant counts. Report incremental heap bytes per child including indexes,
serialized bytes, restore time, touched records on a focus change, live
producers, renderers, GPU allocations, subscriptions and idle wakes. A
dormant identity by itself creates zero additional sessions, surfaces,
periodic work or per-frame scans. Force an eager mount to prove the check
fails. Turnstone P11 owns the native and web measurements and budgets.
If the cost condition fails, revisit the representation with Mark before
accepting it; do not silently change tear-out semantics.

**Done when:** nest a Workbench, move a live pane out and back, save and
reopen. Verify one parent, the intended content, bindings, view state,
keyboard focus and accessible actions. Reject placement into a descendant
or an occupied identity without losing the original. Verify a refused move
on a constrained host. Include an active edit, an inactive tab and two
appearances of the same source, not just empty tiles.

### W2. Sources, arrangements and independent views

Preserve the separation already in Turnstone's pools. A local source can
resolve a graph runtime by graph ID and incarnation. A view can bind an
arrangement by graph and Forme. A pane owns its independent view state.
Choose each one explicitly; the active canvas cannot stand in for a
missing binding. The product supplies the journal, save authority and
admitted session. A carried source exposes only what the owner supplies,
which might be a single view with no graph or mutation interface.

**Saved bindings (Turnstone synthesis D62, 2026-12-20).** Use the existing
`LiveViewRecord` for saved views. Keep provider, scope and the live or
historical cursor with the view intent. Show missing, stale and denied
sources separately. A failed historical resolution cannot fall through to
the current head. Preserve old view intent files until a source is known.

**Origin and access are source properties (D3).** Keep origin, live
versus frozen state, disclosure, revision and the current route distinct.
An invited source might also be resident. Require all inputs declared
essential by the selected view. Optional tools advertise only supported actions.
Keep a requested but unavailable view identifiable when access changes.
A frozen scene can support semantic inspection without supporting a
Roster query. A live remote source can support a query without offering
the underlying graph. Never fetch a broader representation to make a
control work without a separate admission.

Use the source's advertised scope, revision, presentation, readings and
actions. Distinguish a missing capability, read-only data, a disconnected
session, revoked authority and an unavailable provider. A live view
cannot silently turn into a writable local graph. Opening a saved version
must not resolve to the latest revision instead.

**Done when:** use two graphs and two views of one graph with distinct
cameras, selections and arrangements. Inspect the intended member after
a focus change. Run with an admitted local owner, a resident, an invited
owner and a frozen disclosure. Limit a guest to one presentation, revoke
an offer, replace the source under the same name and reject a late request.
A frozen disclosure remains navigable without claiming live operations.

### W3. Coordination, commands and navigation

Move the common behavior of `pane_binding`, `ContextIndex`,
`shell_services`, `scope_navigation`, `contributed_surface` and their
action and observation paths out of Turnstone's `App` and `Shell`.
Keep the product's actions, observation payloads, providers and effect
executors there. Adapt Cambium records and actions to the
[command contracts](2026-12-14_command_surfaces_plan.md#contracts-and-phases).
Use Hest's vocabulary. Avoid a competing event bus, command catalog or
history service.

Resolve source, subject and destination independently. Publish focus,
selection, emphasis, filter, camera, reading position, history and edit
target as independently bindable channels. Capture the resolved offer for
a command, check again at dispatch and route the result to the originating
binding. Changing the selection must never silently retarget a draft.
The owner validates writes. Navigation may restore several coordinated
views; Turnstone decides which accepted movements count as visits.

**Done when:** an Inspector follows a page in one window while a control
targets its map in another. Moving the Inspector, switching the active
window and invoking a pointer command on a third subject do not couple
the three unintentionally. Switch A → B → A and reject the original
draft and late completion. Closing one of two publishers of the same
verb leaves the other usable. Exercise keyboard, pointer, accessibility,
automation and an admitted pack through the same resolution path.

### W3a. Inspect relationships and wire panes

**Proposed interaction for D13.** In Turnstone, select **Tides** on Map.
In another pane, **Field notes** shows two passages. Open **Provenance** on a passage.
Follow the citation to its source, or the query back to the selection
driving it. Open **Connections** on Map to see the affected pane. Let the
person pick a relationship itself from either end, a visible line, a
mark or the accessible list. Show the smallest useful neighborhood first.

| Inspect | What to show, when disclosed | Available edit |
| --- | --- | --- |
| A saved citation | Author or source, direction, kind and version. Identify observed, suggested and authored links separately when known | Open evidence or ask the owner to edit the assertion |
| A result or aggregate | Input scope, path, filter, contributors, order and revision | Change the reading, pin a subject or save a query |
| A scene occurrence | Underlying item or derived value, encoding, tier, arrangement and other occurrences | Change presentation or follow the source |
| A position or glow | Anchor, pin, field contribution or temporary Focus rule and its lifetime | Inspect the rule, mute a preview or edit the arrangement |
| A live wire | Publisher, receiver, channel, transform, disclosure, lifetime and current status | Pause, disconnect, rebind or follow the other end |
| A control that can act | Target, effect, invocation policy and current availability | Customize the binding or invoke separately after leaving Inspect |

Draw saved relations as solid strokes, derived paths as a trace, live
connections as directional dashed lines and field coverage as a region.
Pair each with a name and origin. Expose the same relationships as text.
Never present a binding as a fact in the user's graph. Disconnecting a
wire leaves citations intact. Removing a citation can change the result
without changing the wire. Show an unavailable result without inventing
a hidden neighbor or counting private paths.

#### Connect a reading

1. **Inspect → Connections** on the selected subject. In **Customize**,
   drag **Selected subject** to **Field notes → About**, or choose
   **Connect to…** and then the destination. Show compatible input roles
   and explain disabled ones. For a separate app use the host picker.
   Each window shows a labeled endpoint with **Reveal other end**.
   A workspace diagram can bring both ends together.
2. Preview the precise exchange. For example, **Turnstone Map → Knot,
   one selected subject reference or none, until disconnect**. The
   reference itself may be sensitive. Offer the least revealing adequate
   value. Knot resolves its own permitted citations. No passage body,
   browsing trail, private graph handle, signing key or grant travels
   with the reference. If both sides have no common permitted reference,
   refuse the binding. Never fall back to matching titles.
3. Show which rows would change using already admitted examples or
   placeholders. Inspect and preview cause no prompt, subscription, save
   or command. **Apply** validates both ends and requests any necessary
   disclosure approval through the trusted host. Show **Live** only
   after both ends accept. A refusal leaves the old connection in place.
4. Select **Dunes**. The notes change. Its editor, selection and scrolling
   stay independent. **Pause** withdraws the input. **Pin Tides** requests
   an independent, permitted binding instead of preserving a stale sample.
   **Disconnect** restores the pane's independent source. Layout Undo
   restores only the recipe and must resolve current authority afresh.

Use [C6a](2026-12-14_command_surfaces_plan.md#c6a-compose-and-inspect-in-place)
for saved links, live contributions, cardinality, transforms, conflicts
and cycle checks. A selection reference can feed a query parameter. A
percentage cannot feed a distance without a meaningful declared mapping.
An action input requires the separate command path. A user can place
**Save selection** next to a live preview without making a save run on
every change. An authored automation still needs C8 and its own approval.
Hest carries the command vocabulary. The host runs the binding.

**Across processes.** Follow the admission and withdrawal pattern of
[application projection offers](2026-10-30_app_projection_offers.md).
Prove a narrow reading path before expanding that protocol. Check the
actual publisher and recipient programs, their active profiles, source
policy, disclosure scope and generations at subscription and on delivery.
Constrain directions independently. A link to a helper cannot delegate
that link onward. Saved layout describes the requested connection only.
Pairing devices, opening the same mere, importing a layout or reopening
a program under the same label supplies no approval. A different machine
resolves and admits its own endpoints. Cross-app does not require or
automatically enable a network feed.

Bound the update rate and queue. Coalesce superseded selections, preserve
withdrawals and discard late results from earlier generations. On lock of
a protected source, denial, disconnect or removal, stop delivery, clear
dependent previews, results and accessible names, and recompute only from
remaining admitted inputs. Distinguish **No selection**, **No matches**,
**Offline** and **Access ended** where disclosure permits. An app that
already saw a value may have retained it. State the actual disclosure
before approval.

**Done when** the same example works between two panes, across windows,
then between two real app processes. Verify the disclosed payload, the
receiver's independent query and zero commands on preview or delivery.
Reject an implicit feedback loop through a filtered selection. Replace
a provider, revoke the recipient during a pending query, switch personas
and replay an old result. No stale data or new write appears. Test an
unrelated receiver and a separate authoring draft throughout.

### W3b. Follow an influence across owners

**Proposed workspace contract for D14.** Start from a showing, a control, an
observed value, a missing result or one of the connections in W3a.
Offer **Inputs** for the reasons it has this value, and **Uses** for
the disclosed receivers that consumed it. Show a branch at a join and
let the person choose which contribution to follow. Read the path in
either direction. Keep the original direction of delivery on each edge.

Distinguish three kinds of evidence. The graph route finder can establish a
relationship between two subjects. An authored binding explains what
could flow. An observation records what one computation used. A short
path between pages, coincident timestamps, a shared URL or an available
subscription cannot establish that a particular delivery caused a row.

#### What an owner publishes

Reuse the [command surface readings](2026-12-14_command_surfaces_plan.md#c1a-readings-and-context-bindings),
[program instances](2026-12-14_command_surfaces_plan.md#c8-nested-programs-and-their-spaces),
[field observations](2026-10-28_dynamics_grammar_plan.md#inspect-a-crossing)
and W3a's endpoint leases. The following is an illustrative host model.
It describes the information needed for a step. It is neither a public
record of private activity nor a requirement to serialize all fields.

| Part | Identity and provenance |
| --- | --- |
| Stop | Owner, session-scoped subject handle, occurrence or part, instance path, port, reference to the exact observation, return target |
| Hop | Stable relationship or binding within its owner, revision, typed endpoints, original direction, effect kind, scope, disclosure and coverage |
| Evidence | Consumed input references, output reference, transform or predicate revision, source revision, frame, clock and local cursor where relevant |
| Crossing | Publisher and receiver generations, channel, acknowledged delivery correlation and a scoped continuation for the allowed direction |
| Edit offer | Owning provider, operation and schema, editable scope, expected revision, affected uses, preview support and expiry |
| Trail | Root stop, chosen branches, local return stack, sample policy and independently versioned drafts |

Use source-specific evidence. An assertion names a statement and basis.
A query row names the input keys that survived its filter. A physics
step distinguishes requested, sampled and applied responses. A click
or explicit selection is its own cause. A scripted entity can expose a
typed output with its definition revision and the inputs it used. If
the script supplies only an output, the explanation ends there. An
action has an invocation, effect and outcome. Inspection never replays
it. A user can inspect a selection that followed a movement without
claiming the force selected the page. Preserve necessary co-inputs
at joins. If support is partial, show the proven portion only.
A disclosed exclusion can explain a missing row. A missing row alone
cannot establish that a private row exists.

#### Traversal and disclosure

1. Resolve the presented object under the current persona, view and
   generation. Ask its owner for one bounded page of disclosed inputs
   or consumers. Apply disclosure before sorting, counting, paging or
   producing labels. An observer may have the result without its inputs.
2. Join steps through the actual computation. A local owner relates an
   output to the input versions it consumed. For a cross-app hop, match
   publish, receive and use through an owner-approved correlation for that
   binding generation. **Offered**, **delivered** and **used** differ.
   A coalesced selection can be delivered and never used. A declaration
   without evidence belongs under **Configured**.
3. Each Mere resolves its own scoped handles and reference permissions.
   Opening one Mere grants no access to the next. A shared application
   can use two Meres. Two applications can use the same Mere. Check the
   source and destination independently at every crossing. W3a permits
   one approved exchange, never transitive forwarding. If A sends a
   reference to B and B emits a count to C, C cannot thereby inspect
   A's reference or infer any undisclosed branch.
4. Ask for the next disclosed hop through the supplying host. A scoped,
   expiring continuation is bound to the viewer, endpoint generations,
   sample, direction and purpose. It conveys no write authority. Reveal
   a destination by a separate handoff. Check disclosure of the fact
   of a relationship as well as the content. Suppress unauthorized
   nodes, identifiers, values, names, markers, totals and accessible
   text. Where even the existence of a boundary is private, end the
   path at the last disclosed result without a stub.
5. Keep clocks local. Record which sample and revision fed each output.
   A renderer frame, a solver tick and a remote notice cursor are
   incomparable without a recorded bridge. Stop at missing correlation
   rather than stitching in the nearest event. Bound depth, fan-out,
   bytes, time and lookup rate. Detect a repeated owner, port, instance
   and sample on the active path. Link back to the existing stop.
   A previous tick can be a distinct input. Repeated visits elsewhere
   in a diamond should share the same evidence without losing either reason.

A saved recipe is a possible path through W3a. An inspector request may
read its permitted description. It cannot install a provider, acquire
a fresh reading, activate a script, open a Mere, start a subscription
or invoke an action as a side effect. Do not send the entire trail to
the next owner. A provider unable to return structured evidence can
offer a local explanation or a permitted handoff. Missing capabilities
stay unavailable under the [portable application contract](../technical_architecture/2026-12-31_portable_application_components.md).
Hest names operations. Cambium displays a disclosed trail. The host
correlates evidence and routes edits. No new mandatory guest import or
shared cross-app event log is implied.

For example, suppose Review publishes Pilot, then Tides. The receiver
acknowledges both but samples only Tides before recomputing. Following
**Uses** from that Pilot delivery shows a receipt but no use. Following
**Inputs** from the new row leads to Tides. If both publications were of Pilot,
the matching names would still be insufficient to choose one. Use the
receiver's exact delivery reference or end the explanation at its input.

#### Inspect a sample and edit the connection

The proposed defaults keep one trail in the initiating inspector, hold
the selected sample, and review related edits together with separate
outcomes by owner. These interaction choices remain open.

Hold the picked observation by reference while navigating. A held
explanation is a bounded, revocable view over evidence already available
under command-surfaces D5. Detailed capture and replay require their
own authorization. New material does not silently replace earlier
steps. Mark newer input where disclosed. **Live** resolves the current
root and walks the same valid choices while their identities still
match. Stop at a changed branch. Keep the focused control and edit
base stable. An expired sample can be unavailable even though the
definition still exists.

Use an explicit **Customize** at a chosen hop. Resolve a fresh edit
offer for the current definition. The selected observation explains a
past value and cannot be mutated. Show a difference if the definition
changed. Distinguish an occurrence override, a workspace wire, a shared
query, a source assertion and a permission change. Do not silently
widen the chosen scope. When a rule is shared, disclose affected uses
and offer a local override or copy only where supported.

| Target | Owner operation | Leave intact |
| --- | --- | --- |
| Layer influence | Change the exact directed coupling, strength or target set | Peer couplings, the layer and its sources |
| Pane input | Change a published source or the rule selecting one value | Page positions, navigation history and citations |
| Cross-app wire | Pause, disconnect or rebind the typed channel with both endpoints' acceptance | Unrelated subscriptions, application admission and stored facts |
| Query in another Mere | Request an owner-scoped predicate edit or enter that owner's editor | Original notes and assertions |
| Citation or grant | Use the appropriate source operation or W4b's trusted permission review | This trail supplies neither authority nor consent |

**Preview.** Validate schemas, units, selection cardinality, source
and recipient disclosure, dependency cycles and the actual owner scope.
Compile the proposed changes in isolation. Compare affected outputs
using admitted examples or a bounded dry run from the owner. Indicate
which values are exact for the chosen sample, estimated or unavailable.
A new disclosure cannot be tested by first delivering it. Use placeholders
when necessary. Do not prompt, send, subscribe, advance physics, execute
an effectful guest or persist a draft in another app during preview.
A protected owner can display its part locally without returning the
underlying values.

**Review.** Group pending edits by actual write owner and base revision.
Name any dependencies and intermediate disclosures. An input change
that exposes more rows must be safe on its own before committing it.
If only the combined change would be safe, require an owner's atomic
operation or refuse that combination. Never claim atomicity across
independent owners. Two endpoints accepting a new binding under W3a
are one connection operation, distinct from saving an independent query.

**Apply.** Route each reviewed operation with its own correlation,
generation and precondition. Recheck the target, purpose, scope, current
access and both endpoint generations. Await owner acknowledgment.
After each acceptance invalidate affected previews, re-evaluate dependent
drafts and require renewed review when the effect changed. Refusal leaves
unaccepted edits pending where allowed. Preserve prior successes. Show
the exact outcome for each owner. On timeout distinguish unknown outcome
from refusal, reconcile against the owner before retrying, and never
replay a write on reconnect. Undo is a new validated operation by the
same owner. It cannot recall delivered data or restore authority.

**Lifecycle.** On pause or disconnect withdraw that live input according
to W3a. On loss of admission cancel pending requests and scrub dependent
evidence, drafts, history labels, counts, highlights, clipboard offers
and accessible descriptions. Retain only independently permitted
inputs. Do not count a withdrawn source as a negative result. Preserve
a draft across a transient outage only within its disclosure lifetime.
A same-name replacement is a new endpoint. An inspection path that
breaks during editing must not retarget the draft.

**Done when** the [field crossing](2026-10-28_dynamics_grammar_plan.md#inspect-a-crossing)
and a typed reading are traceable through two panes, two separately
admitted Meres and two real app processes. Walk from one used result
in both directions. Test a declared but unused wire, a dropped sample,
fan-in, fan-out, a delayed loop, a missing owner, a disallowed intermediate,
a replacement provider, a stale acknowledgment and a partially accepted
review. Prove the allowed origin and receiver see only their permitted
details. Compare normal, keyboard and accessible traces. Inspect, preview,
cancel and return must leave live state intact and issue no domain
commands or grants.
Turnstone synthesis P5d supplies the example. See
`cambium/design_docs/cambium_docs/implementation_strategy/2026-12-30_inspect_customize_plan.md`
for the shared inspector.

### W4. Projections and configurable data tiers

A source can support document, spatial, table or tiled views in different
combinations. Resolve an admitted reading or query, its scope and revision,
then apply a projection recipe and its tier rules. Give each presenter
only its inputs. Return typed picks and actions through W3. A dataspace
defined over RDF does not require a force-directed view, nor a copy in
every pane.

**Proposed rule shape, not a new wire schema:** named tier, membership
predicate over available readings, representation and detail, permitted
interactions, refresh policy and explicit overlap resolution. Allow any
number of tiers, with settings and reusable recipes. Foreground, background
and focus are one configuration. A tier may narrow an available interaction;
it cannot authorize an unavailable action. Keep tier assignment separate
from window stacking, paint order, keyboard focus and disclosure. Reuse
existing query, [field](2026-10-28_dynamics_grammar_plan.md), settings
and [projection](2026-10-28_projection_grammar_plan.md) machinery. Leave recipe
syntax, conflict policies and product presets open.

**Done when:** switch between three and ten configured tiers over the
same admitted data. Explain membership and conflicting rules, withdraw
a reading, and check the affected views and actions. Re-project a selected
source as a row, document or scene occurrence where supported. Keep the
source and independent state of other panes intact. Two occurrences may
have different presentations. A scene pin follows the engine plan's
occurrence and source rules. Neither re-projection nor an automatic tier
change writes the domain graph.

### W4a. The reservoir on canvas

**Design study.** Open **Home** from Turnstone or Graphshell. Start with
the local mere or the one chosen at pairing. Zoom out to the admitted
meres in the reservoir. Open a project and see its saved views, related
pages, notes and missing material where disclosed. A source chooser
shows **Viewing** and **Saving to** separately. Browsing another mere,
opening a second pane and moving a mark leave the save destination
alone. **Use for storage…** goes to Mere's reviewed handoff under
`mere/design_docs/mere_docs/implementation_strategy/2026-10-28_reservoir_plan.md`
D2. An empty local app can link an existing local replica or create
a mere. With work present it can keep the mere or review a fold.

The canvas is one shared way to explore the data lake. Begin with a
bounded catalog and fetch detail on demand under the current disclosure.
Keep source-qualified addresses across boundaries. A cross-mere link
does not import its target. Resolve only the admitted side if necessary.
A list, outline, search, table and spatial orrery can open the same
address. Hosts may offer a subset. No full graph load, forced layout,
copy of all assets or common storage engine is required to begin.

#### How a graph fills a pane

**Illustrative recipe.** A person places a **Related notes** pane in the
workspace and binds its subject through W3a. Follow the
[projection stack](../research/2026-08-15_projection_grammar_catalog.md#the-projection-stack).

| Step | Tides example |
| --- | --- |
| Authority | Admitted Map subject and scoped note references, with source identities and independent revisions |
| Reading | Follow incoming citations by one hop. Keep notes, deduplicate by source and item, group by notebook and order by date with a stable tie break |
| Encoding | One row per note with a source link. On Map use citation strokes and an aggregate mark per group |
| Arrangement | A list in one pane, anchored groups in a Forme in another. Keep camera and placement per view |
| Scene | Give each occurrence an identity and a path back to the reading. A count records its contributors within disclosure |
| Realization and intent | Draw or speak the same results. A pick returns an occurrence and subject to W3. Editing content takes a separate owner request |

Follow live selection, bind a fixed subject or pin a historical reading
where the owner supports it. Name each input revision when a multi-source
answer has no common snapshot. Preserve a partial result only where the
query explicitly allows optional inputs. Bound traversal, deduplicate
cycles and page results. Make **Provenance** explain an included note
using evidence the person can still see.

A graph can also shape the workspace. For example, let the user choose
**One pane per active project**, with three visible slots and the rest in
a list. Bind a reviewed template to a stable project key. Keep placement
and drafts when rank changes. Pin a project to retain its place. If it
disappears, protect its draft and offer recovery subject to access.
Only the template names slots and operations. An arriving project can
realize the reviewed template inside its assigned region. [W4c](#w4c-let-the-graph-shape-the-application)
extends this to whole tools, bindings and navigation. Data cannot
install code, grant access or rewrite the saved workspace. Author
changes to the region itself in the unlocked Forme draft, preview the
split and apply explicitly. See the Forme draft in
`mere/design_docs/2026-08-23_projection_scenes_and_graph_native_platform.md` §9.11.

#### Forme, tiles and fields

**Turnstone synthesis D130.** Map has a compact footprint, an expanded
layout and an in-place working view. See
`turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md` P5a for
the two-way interaction and the [representation plan](2026-11-14_primitive_representations_plan.md#b5-representations-that-work-on-a-moving-canvas)
for the choice of form and physical boundary.

Preserve the distinction between the document, a view of that document,
the slot it occupies and any field acting in that area. Use one
arrangement owner. Both surfaces preview the same proposal. A personal
change saves when the gesture completes. A named or shared change stays
in its explicit draft through Apply or Discard.

Consider **Tides** open twice, with the introduction on the left and
the chart on the right. A graph query should find one document. The
arrangement editor needs two handles. Switching focus can change which
handle is highlighted without moving either tile or changing the
document's graph position.

| Projection | Identity and example | Effect of interaction |
| --- | --- | --- |
| Contents | Source and document. Tides appears once | Select the document and reveal its visible uses |
| Layout | Forme, view and tile. Each split has a boundary. A stack has one active view and an ordered list of tabs | Select one occurrence. While unlocked, preview a split, stack or divider change in both views |
| Field | Named region, coordinate frame, membership test and optional coupling | Inspect membership or influence. An explicitly bound tray can follow the result |

Keep split axis, order, proportions and tab membership in the arrangement.
Derive cell rectangles from that structure in each presentation. Use
the stable view and tile IDs for an edit, with the current draft revision
and target path. Never infer the tree by sorting graph coordinates. A
narrow window may stack views temporarily without rewriting the saved
split. If a cell is hidden, retain access through the group or tab list.

A **Review** field can be attached to a slot or fixed in the surrounding
canvas. In the first case moving a divider changes the sampled region.
In the second it changes only the view onto that region. Make the frame
inspectable. In a draft, preview changed membership separately from
the live reading. A boundary passing over a stationary node is a layout
change. It must not masquerade as a dragged item or invoke an entry
action. Keep forces, membership, document writes and arrangement edits
separately controlled. The field attachment is a proposal pending the
[dynamics plan's membership work](2026-10-28_dynamics_grammar_plan.md#c2-field-membership-and-entry-action-policy).

**Done when** both Tides views keep separate reading positions through
a focus change. In a named layout drag the right handle to a new stack.
Verify that Discard restores the layout while preserving document edits. Repeat
and use Lock and apply, then undo the one layout change. Resize across
a stationary clip in both coordinate frames. Compare the preview and
the resulting tray, verify zero entry actions, and reject a stale drop
after a concurrent split. No graph member is duplicated.

#### Let a field feed a pane

For overlapping fields, links tagged for review and a result that
feeds another field, use [field composition](2026-10-28_dynamics_grammar_plan.md#c2a-fields-as-composable-spatial-operators).
The pane consumes the final reading. It does not resample the canvas
or derive membership from the visible marks.

Draw a **Review** region in the canvas. Wire its **Members** to a tray,
then compare three questions about a nearby clip.

- **Membership.** Show the selected extent, coordinate space,
  membership test, sample tick and declared cause. For a center-in-region
  test, crossing the boundary changes a live result. Camera pan and zoom
  do not. Distinguish a lasso snapshot from continuing membership.
- **Motion.** Identify the active field, coupling, selector,
  eligibility and measured contribution if available. A clip may be
  attracted from outside. An inside clip may be pinned. Report missing
  measurements honestly. Separate a scalar contour, a category boundary,
  a Forme region and a force. They answer different questions.
- **Focus.** Trace temporary Focus, semantic
  magnification or afterglow to the view. Use source coordinates at the
  declared tick for membership. Visual enlargement alone cannot admit
  a neighbor or turn a faded mark into a current member.

Offer **Keep following**, **Freeze this result** where retention is
allowed, or **Add these items to a collection…** as a reviewed owner
action over the shown IDs and revisions. Preview the difference before
commit. Membership changes by themselves do not author tags or visits.
For a spatial automation, D16 requires the chosen transition and cause
(drag, physics or query change) to match before a separate action request.
Keep simulation time inside the [dynamics owner](2026-10-28_dynamics_grammar_plan.md).
Reject a wire that changes the very selector driving its own membership.

**Done when** two apps present the same allowed source as rows and a
scene. Explain a derived mark, a repeated item and a missing attachment.
Change one citation and see both views update with no pane recreation.
Test ten thousand projects against the slot bound, an unsaved draft on
reorder, a frozen revision, a revoked source and a hidden cross-mere
link. Test an outside attracted item and an inside pinned item, then
pan, change Focus, pause dynamics and replay the sample. Only explicit
collection acceptance writes data. See the
[projection plan](2026-10-28_projection_grammar_plan.md) for the
separate consumer proof for field and derived marks.

### W4b. Inspect permissions on the canvas

**Proposed owner experience.** From Turnstone's **Saving to Field
research**, from a mere in Home or from a note's **Provenance**, choose
**Access**. Keep the starting object and return path. Open a
temporary projection in the trusted owner surface. A product that can
only request this view receives acknowledgment. It cannot scrape the
roster or administer the mere. Follow Mere reservoir D3, D4 and V4a in
`mere/design_docs/mere_docs/implementation_strategy/2026-10-28_reservoir_plan.md`.

#### Read in either direction

Center **Field research** and show **Apps**, **Devices** and **People**
as facets. A line names its operation and direction. Choose a line,
a label or its list row to inspect the same evidence. From an app,
open **Meres**. From a laptop, compare **Local copies** with **Remote access**.
Keep graph invitations scoped to their actual graph. Never advertise a
graph guest as a reader of every graph in a mere.

For a busy reservoir, filter by operation, group by app and expand one
device at a time. Offer a matrix with apps as rows and devices as
columns. A cell opens the very same path. Include a way to inspect
blocks, inherited defaults and expiring permissions. Distinguish a
device with no applicable app from a missing report. Count only
disclosed results and label incomplete coverage. Keep a denied rule
selectable for the owner even when it removed the last live route.

**Example with illustrative evidence**

| Selected relationship | What the owner learns | Available review |
| --- | --- | --- |
| Turnstone on Desktop → Field research | Direct by first-party default. Ambient off. The clip owner accepts new clips. No share authority reported | Change this app's mere rule or inspect its local program approval |
| Knot on Desktop → Field research | Named access in Restricted mode would preserve the open notebook. A wire also receives the current subject | Preview a restriction, stop ambient access or disconnect only the wire |
| Knot on Laptop → Field research | Last reported yesterday. A sealed replica exists. Unlock and current program approval are unknown | See the last confirmation and any policy waiting to be enforced |
| Guest → Tides graph | Read-only invitation via Desktop. A second path may survive withdrawal | Inspect the grantor, expiry, descendants and remaining paths with the invitation owner |

Open **Rules** to see the authority for one operation or the condition
blocking it where disclosed. Show **Dependencies** before editing a
live relationship. The layout may
highlight a path or dim unrelated marks. The underlying graph, position,
Focus effects and field membership cannot add or revoke authority.
A permission view is sensitive. Do not index its labels in the user's
graph, include them in exported layouts or send them over W3a by default.

#### Change one relationship

1. Choose **Manage** on a path or drag an app to the mere to propose a
   connection. The keyboard equivalent is **Add app…**. Dropping,
   deleting a mark or hiding a layer cannot itself change access.
   Separate **Stop showing in the background**, **Block access to this
   mere**, **End invitation**, **Stop replication**, **Withdraw program
   approval** and **Remove device**. Show only supported owner operations.
2. For Knot, choose **This device** or **All devices**. Show the
   exact device names and before/after answers before committing. Show
   the effect on future devices if applicable. In **Restricted**, review
   the named list, including apps which will lose access. Show whether
   any wider approval still needs local confirmation. Removing an
   exception can restore inherited access. Explain that before Apply.
3. For a device removal, show who depends on its delegations. Dramatis
   machine joining D13 permits a separate, equally narrow or narrower
   grant from a remaining machine. Review that with its actual owner.
   Do not silently preserve a dependent grant or widen one. If the
   replacement fails, report that before continuing removal.
4. Present the authoritative result per target. For example, **Desktop
   blocked · Laptop offline, change pending · Tides invitation unchanged**.
   Keep the line visible as a pending or blocked rule. On reconnect,
   replace the old result only with a matching enforcement acknowledgment.
   Offer **Review again** for a changed target. A new grant requires
   current authority even if it reverses a previous decision.

#### How it reaches the owner

Preserve the [panel request](../../../host/ports/mere-resident/src/resident_status.rs)
as a focus-only handoff. Resolve the stable mere ID, persona, optional
graph and current owner again. Refuse an ambiguous domain hint for an
edit. Route a product's request to Djinn's own window or an equivalently
trusted embedded owner. Use a hosted canvas only where its owner can
isolate the review and confirmation from guest content.

Extend the private [owner window contract](../../../host/crates/views/mere-overmap/src/owner_window.rs).
Proposed typed messages carry a scoped query, a bounded page of paths
with evidence and coverage, a change preview, confirmation of that
preview and an outcome. Bind page and preview keys to the owner session,
viewer, target, policy revision, authority generations and expiry.
Resolve descriptions in the trusted owner process. Never reconstruct
an identity by parsing rendered names. Join fresh route decisions and
stored exceptions with the responsible device, replica, invitation,
domain and live reading providers. Preserve restrictions on each source.
App-specific writes are answered by that domain. Device enrollment and
approval belong to Dramatis. An absent provider leaves the corresponding
question unanswered.

Use W4's reading, encoding, arrangement and occurrence pipeline. Keep
scene keys stable per disclosed path and operation. On a policy update,
recompute the affected answers and invalidate stale picks, accessible
names, searches and pending drafts. On lock or persona change, discard
all private rows and links, including offscreen pages. Layout history
may restore the viewpoint only. Reopening access requires a fresh read.

**Done when** the map, matrix and keyboard list agree for two apps on
two devices and a guest on one graph. Demonstrate direct use without
ambient use, sealed replication without readability, an alternate grant
surviving withdrawal and an app-specific block without device removal.
Exercise a stale preview, an offline peer acknowledging later, lock
during confirmation and an untrusted caller requesting the owner panel.
Verify the actual affected routes against V4a. The caller receives no
roster or authority. Inspection alone causes zero policy writes.

### W4c. Let the graph shape the application

**D16–D19, design.** A reading can determine which parts of the application
exist, how they fit together and what they follow. In W4a a new project
can fill a pane. Here a *relationship* can make a whole activity useful
for the first time. Losing that relationship can retire it. The project
definition stays small while different collections give it different
shapes.

#### From a citation to a comparison desk

Take [Citation Desk](#w8a-author-an-application-on-the-canvas) in
Turnstone. Keep the reader open on Almanac. Put a region beside it under
a rule for comparing passages. Keep Tides, Pilot and Harbor in scope.
Run this trial from an empty set of matching citations. Change the tag
on one citation or add or remove that citation. Leave the reader, lens,
provider and application version alone.

| Change in the graph | What the reader gets |
| --- | --- |
| Tides cites Almanac with **verify** | One margin reference. No comparison yet |
| A second passage of Tides cites Almanac with **verify** | Two reasons under one source. Still one margin group |
| Pilot also cites Almanac with **verify** | **Compare** appears for Almanac with Tides and Pilot side by side. A local navigation item opens it |
| Harbor cites Almanac with **verify** | The same desk gains a third source in its switcher. The chosen pair and reading anchors stay put |
| A Pilot passage also cites Beacon with **verify** | A single reference under Beacon. No second desk yet |
| Tides also cites Beacon with **verify** | A Beacon desk becomes available. A compact **Comparisons** list now connects both destinations |
| Pilot withdraws its Almanac citation | Tides and Harbor still qualify. Keep the Almanac desk. Offer a replacement for the missing side without silently changing an active comparison |
| The last qualifying Harbor citation to Almanac leaves | Almanac returns to margin references. Its desk can retire. Beacon and the main reader stay where they were |

The comparison rule counts **distinct citing pages per target**, after
scope and disclosure checks. Reasons count individual assertion keys.
The two readings can change independently. Two tabs showing Pilot, two
links from Tides, or two paths to the same assertion do not supply two
pages. Distinct pages also do not establish independent testimony.

Open Inspect on **Compare**. Follow the target, the rule requiring two
sources, the qualifying groups and the exact citations. Preview removing
one contribution in isolation. Show which link would take a pane away
and which would only change its evidence. Use [W3b](#w3b-follow-an-influence-across-owners)
to follow a contribution all the way to its source. Removing a pane
never edits the citation.

#### Author the rule from an example

Arrange one comparison by hand. Select its readers, shared target,
source switcher and navigation item. Choose **Repeat for…** and point
at the citations feeding it. The draft shows what stays fixed and what
varies. Replace Almanac with **each cited page**, keep the link tag,
and make the two readers take distinct source groups. Keep a control
for choosing the passages within each group.

Preview the proposed structure on the current collection, a single
source, a second target and an empty collection. Highlight every added,
retained, moved and retiring part, including anything outside the chosen
region. Adjust the rule or exclude a result. Saving the rule follows the
personal or project edit path in W8. An application can ship the same
rule. Using the application needs no open authoring session.

| Decision in the example | What the definition specifies |
| --- | --- |
| Input | Current scoped scene, outgoing citation selector, **verify** on the assertion, target and source keys |
| Repeat | One comparison per qualifying target. Within it one source choice per distinct citing page, with passage choices keyed by assertion |
| Condition | At least two source groups for a desk. At least two eligible desks for the index. Never count the index itself |
| Connections | Both readers follow the shared target and their own source selector. Selecting a reason highlights its passage. Navigation addresses the desk by key |
| Layout | A named region in the Forme. Wide shows a pair. Narrow keeps both selections in one switchable reader |
| Limits | At most two mounted readers in the active desk in this example. Other desks can be destinations before a reader is constructed |
| Absence | Ordinary loss of a match, missing evidence, a lost provider and withdrawal of access have different outcomes |

These are choices in a reviewed template. Data can supply parameters
and select among declared alternatives. A document title, tag or
script result cannot nominate arbitrary code, CSS, command IDs or
trusted controls. Readings alone cannot authorize a new cross-app
exchange, grant, checkout, fetch, visit or write. Creating a navigation
destination and navigating there are separate events.

#### Turn workspace history into a rule

From the same selection, **Repeat for…** generalizes a layout around
matching data. **Make command** generalizes the operations the person
chose. [Command surfaces C8a](2026-12-14_command_surfaces_plan.md#c8a-make-a-command-from-history)
covers cross-pane and cross-app examples under command-surfaces
D47–D48. A comparison rule can offer the command inside each desk.
A new match never invokes it.

**D18.** Open **History** on Desk. Pick a saved arrangement and choose
**Repeat for…**. This opens the same draft as starting from the current
desk. No repetition is required. Inspecting an earlier arrangement
leaves the current workspace, undo cursor and browser history alone.

For example, compare two changes you made by hand. On Monday you put
Tides beside Pilot for Almanac. On Thursday you did the same for Beacon.
History can suggest a two-reader template. Inspect the examples together.
Show which parts stayed fixed, which subjects varied and which inputs
are unknown. Two similar splits alone cannot establish whether to repeat
for every cited page, only for citations marked **verify**, or only for
the same pair of readers.

If the bindings survive, follow their recorded revisions to the
qualifying assertions under [W3b](#w3b-follow-an-influence-across-owners).
Otherwise show just the arrangement and let the person choose the
source and condition. Never fill a gap with today's graph and present
it as the reason for an earlier edit. Preview the candidate on a third
target and a counterexample, such as two citations from a single page.
Change the grouping key, tag or region before saving. Only **Enable**
allows automatic changes within the selected region under D17.

**Evidence for a suggestion.** Use already retained and permitted
workspace history. Where the owner can distinguish them, compare
acknowledged manual edits by stable roles and bindings, collapsing one
gesture to one change. Match the arrangement across different subjects
without baking private example values into the template. Show the
supporting changes in History and let the person remove an example or
dismiss the proposal. An inferred pattern may offer a draft only.

- A preview, failed save, generated desk, sync replay, Undo or Redo
  cannot supply a new independent example. Undo can withdraw support.
  Without attribution, keep an earlier layout available for manual
  selection only. A page visit alone gives no evidence of a layout edit.
- Recheck disclosure before showing examples, labels or counts. If
  history expires or is cleared, drop unsupported suggestions. Keep a
  separately saved rule and personal preferences under their own owners.
  Neither depends on retaining the examples. Do not extend the undo
  horizon, arm recording or pool histories across Meres by implication.

#### Structure can follow the shape of the graph

- **Branch.** One continuation gets an ordinary Next action. Two
  successors give that same place a branch chooser with a preview of
  each next passage. A later merge can offer one shared destination.
  Keep the path used for Back. A cycle offers a return to the existing
  stop instead of recursively opening readers.
- **Join.** Two notebooks acquire their first shared subject. A
  comparison view can appear even though neither notebook gained an
  item. Bind the views through that subject and keep each notebook's
  filters local. Two new links between existing items can supply the
  shared subject.
- **Change of kind.** An item gains a dated observation and a location.
  A timeline and a map can now share a selection, provided the required
  readings and viewers are available. Missing coordinates leave the
  timeline usable. A field can present the common subset.
- **Nesting.** Each active project can supply a workspace. Its unresolved
  questions supply trays, and each tray offers only the tools supported
  by its evidence. Open the same definition on a different collection
  and it can have a different set of destinations, tools and connections.

These examples change navigation, layout and behavior without requiring
a different binary or a saved pane per match. The structure itself can
be a reading. For example, list every available comparison on Home.
Read the eligible desk keys, including offscreen desks. Counting painted
tiles would make resizing the window change the underlying answer.

#### Reconcile a change

The following is a proposed host operation. Keep the authored template,
current matches, personal overrides and mounted views distinct.

1. Read a bounded, disclosed change set at a known revision. Use the
   source, incarnation and assertion identity to update its contributions.
   A retargeted citation affects both its old and new groups. Keep
   support from other assertions when one is removed. Apply a complete
   batch before testing thresholds. A remove and reinsert in one batch
   must not close and reopen a desk. Handle a duplicate event once.
   A change to a source label can update the title without changing
   membership.
2. Derive the desired parts and their typed connections. Start with
   facts and query results. Derive desks, then the index, in dependency
   order. Use the same rules for the initial read and subsequent changes.
   A partial page can prove a positive threshold with enough distinct
   witnesses. It cannot prove absence. Obtain a scoped total or complete
   the relevant group before retiring it. Keep the last permitted result
   visibly stale only while the owner allows that use.
3. Match by stable key. For example, within a workspace use the rule
   identity, role, parent key and source-qualified target for a desk.
   A source choice adds the citing page key. A left or right reader
   keeps its own slot identity and records the chosen subject separately.
   Qualify concrete mounts by instance and generation. Keep definition
   revision and evidence cursors as checks, outside the durable identity.
   A rename, re-sort or compatible revision preserves the part. A change
   of grouping key needs an explicit migration or a new match.
4. Merge applicable overrides and manual placements. Validate the
   candidate against the region, Forme constraints, disclosure, current
   offers and budgets. Compute additions, updates, rebindings, moves,
   holds and retirements against the last accepted structure. A compact
   list is an alternative realization of the same eligible destinations.
   If the region is full, offer overflow or a layout preview. Never
   evict unrelated manual work to fit an inferred result.
5. Publish a coherent change to Map, Roster, navigation, keyboard order
   and the accessible tree. Use a placement path that neither focuses a
   reader nor records a visit. Keep scroll, camera, editor composition,
   active selection and pending operations with surviving keys. Release
   obsolete subscriptions and invalidate obsolete picks. Fence late
   replies and callbacks by the actual binding generation. On a gap,
   rebuild from a fresh authorized reading before accepting more deltas.

Use per-origin and global limits for fan-out, depth, evaluation work
and mounted views. Project large groups lazily. A burst of new references
may add many destinations but should not open a window, load a document
or allocate a live reader for every target. Preserve access to omitted
results through bounded navigation. Never report a partial list as a
complete total.

A recipe can combine graphs, but each source keeps its own cursor and
permission checks. A disconnected source is not evidence that its set
became empty. Keep incomplete joins explicit. Reject structural cycles
through nested templates, including one where a pane's existence moves
a field, changing the condition that created the pane. A declared field
sample may drive a rule. Do not write the generated panes back into the
domain query as new members. A person can explicitly author a different
definition using [W8a](#w8a-author-an-application-on-the-canvas).

#### Keep a changing workspace usable

**D17.** Enable the comparison rule on **Desk**. Its tools, panes,
bindings and local navigation can appear and retire there automatically.
Bind this permission to the chosen workspace, region identity and
reviewed rule. An overlap on Map, a copied region or a same-name
replacement cannot extend the boundary. Show the region and the rule
together in Inspect. Offer **Suspend** without deleting the definition.

Check the whole placement change, including indirect effects. A third
source can add a switcher inside Desk. A split that would shrink the
main reader, a shortcut in the global bar or a new window goes to
preview. Offer an in-region stack if the template allows it. If a change
cannot be separated safely, preview the whole change. An enabled rule
cannot enlarge its own region. A locked Forme can realize its declared
alternatives. Editing the arrangement itself still needs the unlocked
draft and explicit Apply.

Show the proposed layout beside the current one, with the originating
relationship and affected placements. Discard leaves current work
untouched. Before Apply, check that the match, region, layout revision
and access still hold. A one-off acceptance does not expand the rule's
future scope. Test the same incoming citation with a roomy Desk, a
narrow Desk and a replaced region. Only the first two can update in
place, and only if the chosen alternative fits.

#### Keep a customization with its subject

**D19.** Stack the two readers for Almanac and leave Beacon side by
side. When Almanac loses its second source, its idle desk can disappear.
If Harbor later provides the second source, the stack returns for
Almanac with today's permitted passages. Keep the user's layout choice
even if the example that inspired it has aged out of History.

Save the explicit difference against the rule, region, subject and
appropriate personal scope. Keep a child override with its own source
key. Never transfer Pilot's passage position to Harbor because it took
the same slot. Resolve the current template first, then restore compatible
choices. Surface a conflict for a removed or incompatible part. **Reset**
clears that override and reveals the current default. A dormant override
requires neither a mounted reader nor a live subscription.

| User choice | When a match leaves and later returns |
| --- | --- |
| Leave it automatic | Remove the idle generated part. Recreate it from the current template when eligible |
| Customize this desk | Keep compatible, permitted changes against its stable key while absent. Restore them for that target only |
| Pin | Keep a place even below the threshold. Show available evidence or an empty state. Do not preserve inaccessible content |
| Exclude here | Suppress the match for this rule and scope until restored. Do not change the source or a second workspace |
| Make independent | Create a manual placement with reviewed bindings. Offer to exclude this match to prevent a duplicate. Later template changes leave the copy alone |
| Edit the template | Preview every affected use, including dormant overrides that require repair. Apply a new revision explicitly |

Follow [command surfaces D37 and D38](2026-12-14_command_surfaces_plan.md#c6d-block-based-panes-and-saved-queries)
when a match leaves during work. Hold an authorized active view in place
until focus has left **and** the edit has settled, in either order. The
index counts eligible, unsuppressed desks. A pin or held shell alone
cannot qualify a target. If the match returns during a hold, update
that instance once. A refused save leaves its draft available while
permitted. Reopening a retained placement resolves the current subject
and provider afresh.

**Revocation takes precedence.** Immediately withdraw disallowed content
and dependent labels, counts, controls, highlights, accessible text and
derived relationships. Cancel pending reads. Recompute from what is
still admitted. A pin, a draft, a cached suggestion and Undo cannot
reveal a withdrawn subject. Only independently authorized recovery may
retain user work. Restore focus to a safe surviving control when needed.
An unrelated record with a familiar title never picks up old edits.

**Done when** reproduce every row of the citation example in both
entries of W8a. Compare incremental and fresh results after additions,
removals, retargeting, replay of a batch and an interrupted subscription.
Verify identical eligible keys and connections for the same admitted
inputs on two devices despite different layouts. Test a repeated source,
two Meres with equal local IDs, an incomplete page, replacement of a
provider and withdrawal during editing. Exercise both orders of focus
and acknowledgment, a return during a hold, an exclusion, an independent
copy and a pinned desk. Confirm no phantom visits, activation, automatic
writes, leaked labels or changes to unrelated panes. Check a graph larger
than the mounting budget and a feedback cycle through a field.

Build the same draft from one chosen example and from two attributed
changes. Reject an inference based only on a visit or a generated view.
Clear the source history during review. Verify that suggestions lose
unsupported evidence, that the saved rule still works and that only
Almanac recovers its stack. Test a new second source, a different
subject with the same title, a template change, Reset and revocation.

### W5. Shared views and extension hosts

Extract reusable view models, presenters and interactions from both
Turnstone trees. Attach tools to the resolved source, not to the native
`App` or the imported `GraphshellApp`. Extend `host/crates/views`, Incipit,
Platen, the script hosts and `graphshell-host` in their existing roles.
Use Cambium for controls and Scenograph for general placement and picks.

| Shared surface | Input to require from the application or producer |
| --- | --- |
| Map, Overview, Resource neighborhood, Roster, Inspect, Arrange | Admitted readings, relationships, query and arrangement offers, presentation recipes and action targets |
| Workbench and content mounts | Compatible producer, source binding, content lifecycle and commands; the application chooses the reading treatment |
| History and memory views, Overmap, Settings and Transcript | Access and lineage rows, settings and interaction contributions. The application decides what to retain, expose, open or recover. |
| Contributed pane, mod, command pack or block | Typed registration, admitted operations, readiness, suspension and loss. Keep the concrete editor and the product's install, consent and execution policies with their owners. |

**Done when:** the standard views compile and operate without Turnstone
types or an editable reference app. Exercise the views through the existing resident or another
non-browser host with its own catalog and through Turnstone. Remove and restore a contributor while its pane is saved. Keep
the binding identifiable and unavailable until readmitted; old actions
and handles stay invalid. Avoid requiring optional script, resident or
browser services for local workspace use.

### W6. Portable adoption and checks

Expose saved workspace data to the application's existing save operation.
Validate containment, graph and arrangement references, source schemas,
links, view versions and identity mappings before adopting any of it.
Rebuild placement for the available windows and renew each admission.
Distinguish an absent producer from a corrupt save. Keep application
storage, recovery and migrations at the product boundary.

**Done when:** replay the workspace suite on native and browser Wasm.
Include two independent views, nested placement, cross-window links, a
missing provider, a stale completion, a revoked action and an interrupted
restore. Force duplicate placement, an invalid link and a host dependency
in the contract root and show that the checks catch them. Exercise normal
feature combinations without depending on the old port. The product's
release tests remain in Turnstone. Passing a library test cannot close a
desktop, web, Companion or site viewer obligation.

### W7. Run an authored application

A Graphshell application is a named, versioned composition that can be
opened, inspected and run. The definition is a required input, not a
workspace theme loaded after a product has already assembled itself.
It may be bundled with its providers. It is not a new Wasm world or a
special mod with the power to construct a private workspace.

**One entry path (D6–D7).** A host supplies the selected definition,
requested entry, platform services, provider inventory, policy and local
bindings to the same library runner. A branded executable may choose the
definition and bundle compatible providers. A general host may select
them at open. Keep host adapters for native and web. Neither adapter
owns a second path for composing its preferred application. The runner
knows the contracts, never the name Turnstone.

**Definition and instance.** Reuse the roots and typed references of
[C7 portable environments](2026-12-14_command_surfaces_plan.md#c7-package-admission-and-lifecycle).
A layout answers where to put things. An application additionally says
how to start, which roles to fill and what its operations mean together.
Keep the following data distinct, even when the same editor shows it all.
These are responsibilities of existing records and proposed extensions,
not a file format or another mod loader.

| Record | Contents | Lifetime |
| --- | --- | --- |
| Application root | Stable application ID, definition revision, compatible host contracts, named entry points with typed inputs and workspace roots | Versioned product definition |
| Requirements | Role IDs, compatible contracts and versions, required or optional per entry, selected contributions, declared alternatives and unavailable behavior | Versioned references, not a second copy of provider manifests |
| Interface graph | Pane and tool definitions, arrangement templates, local binding slots, projections, tier rules, coordination links, command bindings and scoped defaults | Authored definitions addressable by stable key |
| Effective application | Selected definition revision plus applicable personal, application, view and device settings, with provenance | Derived locally. Clearing an override reveals its current parent. |
| Running instance | Bound source and provider generations, admitted offers, current workspace and in-flight invocations | Local to this run. W6 restores only eligible state, then binds again. |

**Inspect before activation.** Read the root and referenced declarations
as data before invoking an application factory, loading a guest or running
a startup command. Make the entry points, sources, demands, workflows,
dependencies and missing roles inspectable in this state. Check versions,
references, types, mandatory roles, prohibited cycles and reserved surfaces.
A compiled-in provider can declare its contract without starting it.

**Activation.** Admit and instantiate the selected providers only after
preflight. Match their actual offers against the declarations before
publishing the workspace. Resolve the requested entry, adopt any eligible
saved state, then dispatch only its declared startup work. Use
[target admission](../../../host/crates/script/mod-targets/src/lib.rs)
and the actual host inventory. A manifest entry or a planned target is
not availability. Do not change suppliers across a permission boundary
on failure. A missing optional role stays visible and repairable. A
missing requirement blocks its dependent entry with a reason. A bad
update leaves the last working definition usable. A cold start without
a valid definition reaches host recovery, not an invisible duplicate
application.

Resolve live offers again on use. Replacing a provider retires its old
bindings, callbacks and subscriptions. Reject obsolete results and preserve
drafts. Reloading the interface must not replay startup effects or apply a
completed edit twice. Use existing migration and custody rules for the
data being opened. Changes to definitions do not migrate domain data by
implication.

**Workflow dispatch (D4, command-surfaces D26–D27).** Use [C2](2026-12-14_command_surfaces_plan.md#c2-presets-composition-and-completion)
and [C8](2026-12-14_command_surfaces_plan.md#c8-nested-programs-and-their-spaces)
for typed commands and programs. The runner selects an admitted offer,
captures the target and invocation identity, and passes the request to
the owner. The owner validates it, performs any effects and reports an
outcome. A deferred operation stays pending until correlated completion.
Only a validated result may feed the next step. Keep refusal, cancellation,
stale binding and unavailable provider distinct. A failed later step
cannot silently undo an earlier external effect. Make partial progress
and any safe retry explicit. A recomputed view is not a trigger.

Use one dispatch path for a shipped binding, a user replacement and a
program invoking the same operation. Preserve who actually invoked it,
confirmation requirements and per-step authority. Declarative startup
does not confer user activation. Keep primary navigation, trust and
permission surfaces, caption controls and recovery with the host under
command-surfaces D19–D20.

**Contrast with a mod.** A project can depend on a mod that offers
a viewer, a parser or an application command. Replacing that provider
with a compatible one changes the implementation. Editing which pane
uses the viewer and which command opens it changes the application.
Neither change requires the other. Do not start a root mod to discover
the workspace or treat the application as a fourth component world.

#### Revision selection belongs to the host instance

**Extension to the existing W7 runtime, not a second loader.** Keep
[Incipit](../../../host/crates/incipit/src/application.rs) usable with
`application` alone. `Definition::read` checks structure, references and
typed steps without providers. `prepare` checks a particular entry against
admitted offers. It can fail at the first required role. Add an inspectable
report over the same checks that explains every blocked entry and optional
tool without having to construct a successful `Prepared`. Distinguish
declarations from admitted live offers. Inspection cannot start a provider,
acquire a profile, run a workflow or grant access.

Under [stack-components D10 and P7](2026-12-29_stack_components_plan.md),
save the required package, interface, version and function with the role,
plus any schema or format identity its WIT types leave ambiguous. Incipit's
current version and input/output names alone cannot prove the match. Reject
the wrong operation or format even when the shapes agree. Resolve the
provider and live grant at activation. A replacement changes the generation
and invalidates old tickets, not the saved workflow. This applies even
when a fixed group of components is linked at build time.

Separate the following values when passing an application between owners.
These are proposed responsibilities, not additional persisted copies.

| Value | Supplied by | What it identifies |
| --- | --- | --- |
| Project selection | Source owner | Stable project, root within it, exact committed revision or working snapshot, and source locators for declarations. A packaged definition can supply the snapshot without a checkout. |
| Definition | Incipit | Application ID, declared revision, entry, workspace and typed roles. An authored revision number is not a content check: two edits can both say `revision = 1`. |
| Prepared activation | Host with Incipit | Exact content identity including referenced inputs, selected entry, current settings and binding generations. Recheck these at activation. |
| Running instance | Workspace owner | Instance and activation generation, real provider generations, pending operations and eligible live state. Two instances of the same revision remain independent. |

Open from bundled bytes, an explicitly selected project, or an admitted
read-only revision through the same entry path. Read one coherent snapshot
and validate that snapshot, not a path reopened later. Keep file access,
Git, personal storage and window services outside the portable runner.
Use the [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md):
a projection route shows a project and accepts intents; opening it does
not transfer checkout authority.

Prepare a candidate beside the current instance. Compare by stable IDs,
preserve compatible pane identities, unsaved work and overrides, and
explain incompatible bindings before switching. Activate the checked
candidate together or keep the working instance. Follow
[command-surfaces D27](2026-12-14_command_surfaces_plan.md#c8-nested-programs-and-their-spaces):
route new calls to the new definition. Retire superseded UI subscriptions
but keep the completion path for an admitted earlier run while its original
bindings remain valid. Unloading a provider invalidates that binding even
if its program is pinned. Scope Incipit's `Ticket` to its originating activation:
never reuse an invocation key across still-deliverable requests. Even a
matching app ID, declared revision, step and provider generation cannot
make a late reply valid in another instance. Keep completed effects visible
to their owner. A refresh does not repeat the entry or an external effect.

**Which revision runs (D10).**

| Context | What changes when source changes? | What makes it active? |
| --- | --- | --- |
| Installed | The existing revision stays pinned. Show an available update separately. | Explicit install or upgrade of a reviewed revision. Retain the prior working selection for recovery. |
| Project preview | Show the proposed interface and diagnostics using isolated inputs. | Preview never replaces the running instance. |
| Linked development session | Show the selected project's changes and validation results. Keep the last working revision on failure. | Apply a checked snapshot, or enable validated reload for this link. Neither changes the installation. |

Scope reload to the link, not a process-wide watch. Coalesce file
notifications, reject stale candidates and expose the difference between
files on disk and an unsaved buffer. A changed permission request still
requires the usual admission. A saved or recovered project may be an
input to a linked session, never an instruction to install it.

**Done when:** run one revision in a branded host and a general host
with equivalent providers, grants, settings and inputs. Compare resolved
roles, entry, workspace, commands, targets and observable outcomes, not
pixel identity. Change a binding and a multi-step workflow in the
definition alone; both hosts follow the change. With a different provider
inventory, explain exactly which requirements fail and which views still
work. Reject an invalid root before invoking any app-specific code.
Exercise a pending operation, revocation, late completion and failed
reload. Detect a planted host-only default, an undeclared contribution
and a startup effect replay. Opening the definition for inspection must
work even if none of its executable dependencies can run.

### W8. Author, inspect, fork and distribute a working application

**Inspect the application from inside itself.** Expose the interface
graph as a workspace source. In the same tools, trace a visible object to
its definition, contribution, selected provider and effective setting.
Keep authored edges separate from live readings. Inspect without firing
the object, freeze the editing target by identity and revision, and
preview in an isolated draft. An editor can describe and rearrange itself;
reject a feedback cycle through its own binding. Apply only after validating
the candidate graph. Keep undo and the host's disable/reset path available
even if the edited tool disappears.

[Command surfaces C3, C6a and C7](2026-12-14_command_surfaces_plan.md#c3-library-settings-and-binding-resolution)
own scopes, editing and export. [Composable interfaces](2026-12-14_command_surfaces_plan.md#c6e-composable-interfaces)
specifies how a person inspects and customizes the parts in a pane.
Preserve the owner of every definition.
Reopening a project changed elsewhere surfaces a conflict instead of
overwriting it. A release carries selected definitions and dependency
references. Review local slots, missing providers and authority requests
when opening it. A fork cannot inherit the original's grants, profile,
installed identity, trust indications or publisher authority.

| Editing choice | Write target | Result |
| --- | --- | --- |
| Customize my installation | The selected settings layer or personal definition in Mere | An override relative to a stable definition ID, reversible without changing the shipped project |
| Open the application project | Explicitly opened, writable, tracked TOML and assets, checked against the revision read | A reviewable source change. The visual editor and text editor operate on the same definitions. |
| Fork | A new project identity with recorded ancestry and a chosen set of portable dependencies | An independently editable application; bind private inputs and request permissions afresh |

Inspect must work on the definition itself as well as the running
instance. Use the standard panes: Roster lists declarations, Map shows
relationships and Inspect follows one binding from authored intent to
its live target or reason for refusal. Switching from a control to its
definition must not invoke it. These are views of the same application,
not separately maintained introspection data.

Use the existing project change tracking for declarative sources too.
Opening or editing a definition should not require a Rust compiler.
Validate and package a specific revision with its reachable definitions,
assets, compatible provider requirements and migrations. Code changes
still use the corresponding native, component or script build and review
path. Keep the compiled or packaged representation derived. Do not create
three writable copies in TOML, Mere and the loaded workspace.

On upgrade, reapply compatible overrides by stable key. Surface conflicts
and unavailable dependencies for repair. Preserve unsaved work and
the prior usable revision if validation or rebinding fails. A preview
cannot grant capabilities or fire the live workflow being edited.

#### Edit the source behind the running view

Use the same project in Roster, Map, Inspect and the source editor.
Join a control to its declaration by stable key, and retain the source
file, field and revision for the edit. Show the authored value, overriding
layer, effective value, selected offer and current showing separately.
An unavailable declaration remains inspectable. A saved project view uses
the existing [LiveViewRecord](../../../host/crates/graphshell/graphshell-host/src/live_view.rs)
with provider, scope and live or historical cursor. Resolving a historical
cursor cannot silently open the working tree.

- **Customize** writes the selected personal layer. **Edit project**
  opens the owning source. **Fork** creates independent identity and
  ancestry. Distinguish a second checkout of the same project from a fork.
- Visual and text edits share one working buffer per opened source.
  Preserve comments, formatting and unrelated keys when patching TOML.
  Invalid text remains editable with diagnostics. Preview uses the
  candidate in isolation; it cannot invoke the control under inspection.
- **Save** compares actual file bytes and expected absence under the
  source owner's write guard. Reconcile external changes before replacing
  anything. A normalized line diff or the last successful build cannot
  establish that guard. A successful save is different from selecting a
  running revision, recording a Git commit or distributing a release.
- Keep Git status, history and comparisons beside ordinary project edits.
  Compare the selected base, staged changes, working files and unsaved
  buffer separately. Use the project's file owner for guarded changes and
  the Git owner for explicit repository operations. An unbound project
  can still be inspected with the material it discloses.

The shared project adapter reports sources, revisions, comparisons,
write guards and changes. Reuse the mod authoring machinery where it
applies, without inheriting its compiler requirement or its `last-good/`
file set. Delegate private recovery to the contract in
`mere/design_docs/mere_docs/implementation_strategy/2026-11-05_domain_adoption_plan.md`
(D9–D12). Keep checkout handles local and credentials with their owner.
The Graphshell resident can register the domain through
[`DomainRegistration`](../../../host/ports/mere-resident/src/domain_registry.rs).
Opening a bundled application still works without a resident or Git.

#### Share an application revision

Use [C7's export and admission rules](2026-12-14_command_surfaces_plan.md#c7-package-admission-and-lifecycle)
and the retained-input checks in
`mere/design_docs/mere_docs/implementation_strategy/2026-11-05_domain_adoption_plan.md`.
Keep separate operations for inspecting, opening, forking and installing.
Importing an edition does not select it for future launches. D10 keeps
the installation pinned even when a newer edition is available.

**Application codicil and companion bundle (D11–D12).** Give a portable application
its own typed codicil root, distinct from the graph-selection payload.
Freeze the reviewed source, definitions, reachable child revisions, assets,
requirements and migrations. Keep sufficient source to open and fork the
edition without its checkout. Opening is read-only. Forking gives the
editable project a new identity and records its ancestry. A fork cannot
inherit the original publisher's endorsement.

Distinguish the content, the evidence of its origin, and what carries
it. A definition can travel alone; an offline delivery can include
compatible provider packages alongside it. Verify those packages through
their own owners and check availability per target and entry. A bundled
binary is not an admitted offer. Keep native installation and updates
on established channels under [long runs D90](2026-11-28_long_runs_plan.md).
The imported definition cannot replace the host or add a trusted source.

**Acceptance.** From a fresh profile inspect without launching, open a
fork without the original checkout, and compare its definitions. Reject
a missing embedded program, changed asset, undisclosed extra member and
an inadmissible startup request. A missing external provider leaves an
explanation, not a corrupt archive. Replacing the provider must not restore
an old grant. Activate the new edition explicitly. Fail a candidate
upgrade and recover with the original edition and compatible overrides.

**Joint check with W7.** Link one instance and pin another. Change an
in-scope file externally without bumping the declared revision. Check
manual and automatic reload, an invalid intermediate file, lost access,
and a late completion from before activation. Only the linked instance
may change. Opening another project in the same checkout must not enroll
its files. Demonstrate recovery of an authored change on a second device
using Mere's paired recovery checks. The real browser case belongs to
`turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md` P7/P12.

**Done when:** use the running application to trace and edit a command
and its view. Recover from hiding the editing surface. Cancel one preview
and apply another; reload with a local override, upgrade the base and
clear the override. Edit the project from a second editor and detect the
conflict. Fork, package and open the fork on a clean host. Inspect the
export for private subjects, intent tokens, profile data and credentials.
Remove a provider and recover it without rewriting the definition.
Verify a project-only change works with the same executable.

### W8a. Author an application on the canvas

**Design for D15.** Continue the citation desk from
`turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md` P5b.
The person is already using the thing they want to build. Keep the
working browser available throughout. The choices about extraction,
spatial editing and the two entry points below are proposals.

#### A working desk becomes an application

1. **Customize.** In Turnstone, two fields on Map, Desk and Lens,
   intersect by page. Follow outgoing citations tagged **verify**.
   Sources groups the targets. Inspect **Almanac** and place its
   **Reasons** count beside the reference tile. Save the placement
   for this workspace. Changing Lens updates the count. The installed
   Turnstone definition stays put.
2. **Show on Map.** From the count, reveal the rule and its inputs.
   The ordinary pages remain visible. The inspector highlights only
   the selected path. Open **Both** to change its join key. Select
   **verify** to edit the predicate or follow an actual citation to
   inspect its tag. These edits have different owners. Keep a list
   of the same parts and connections available throughout.
3. **Make a tool.** Select the two fields, intersection, citation
   rule, grouped results, count and reference tile. Name the group
   **Citation Desk**. Fold it to a single working object with an input
   for a scene and an optional output for the selected source. Expose
   the tag and join key as controls. Give a second instance a different
   scene. Expanding either shows the same definition with that instance's
   bindings. Removing one leaves the other intact.
4. **Make application.** Open the group’s boundary in a draft. Keep
   the scene input for a tool in Turnstone. Add a way to start from a
   collection when opened independently. Place Sources and the reader
   in a split and let the count collapse into the header when narrow.
   Name the default entry, its input, its starting arrangement and the
   behavior when a role is missing. No need to bring along the address
   bar, profile, browsing history or every Turnstone pane.
5. **Try it.** Preview in place with a fixture and a separate instance.
   Move the lens, change the join, open a source, then return to the
   same canvas selection. Compare both entries with equivalent inputs.
   Keep diagnostics on the offending edge. Changing a control in
   a trial changes that instance. **Use as default** is a separate edit
   to the project draft. An unavailable reader leaves the list usable.
6. **Save project.** Choose a writable project and review its new
   identity, sources, requirements and defaults. W8 governs the write,
   launching a checked revision, optional linked development and sharing
   the edition. Turnstone keeps its original tool until explicitly
   rebound. Opening the new app from a launcher no longer requires a
   running Turnstone or the original project checkout if compatible
   providers and a packaged definition are available.

The change from tool to application is the addition of a launch contract.
A reusable tool relies on its caller for context. An application can
describe how to obtain that context from an admitted input, which view
to open and which roles must be present. It can still have a tool entry.
A whole-project **Fork** remains available for a new browser. A personal
edit, making a tool, and creating an application each have their own
explicit save target. A person may also start with an empty project
and place the same published parts directly from the library.

#### Edit the working parts directly

Open the group on Map. Keep the working tiles where they are. Selecting
a wire shows its port names, sample and role in the definition. Dragging
from an output onto empty space lists compatible operations and views.
Choosing one inserts that part and previews its input. For an existing
wire, offer **Insert** with the upstream and downstream types fixed.
If either port fails to match, the old wire stays connected. Use the
same choices in the connection list. Only the draft changes.

For example, start with all citations. Insert **Filter** on the wire
from outgoing citations to grouped targets. Pick the tag on the
individual assertion, enter **verify**, then expose that literal as
a named input. Drag the input onto the working header to create a
picker. Set a default and a label in Inspect. The picker and the
source editor now refer to the same parameter. The field can accept
another source later. A user's temporary selection belongs to the
instance.

```text
Illustrative wiring inside Citation Desk

scene → Desk.pages ─┐
scene → Lens.pages ─┴→ Both → Outgoing → Filter → Group by target → Sources
                                          ↑              │             │
                              Tag picker ─┘              │             └→ Reader
                                                         └→ Reasons per row
```

**Sources** repeats one row template for each admitted target. **Reasons**
counts the qualifying assertion keys for that target. A new citation
can create a row without adding a node to the project definition. Bind
the reader to the selected target, never the row number. Reordering
the list keeps the same subject. An explicit action on a reason must
resolve that citation again before writing. [W4c](#w4c-let-the-graph-shape-the-application)
uses the same groups to decide when a comparison desk should exist.

From the template, use **Show uses** to see which occurrences would
change. Edit the template once to change every row, or detach a local
presentation where the owner offers that operation. Keep selection and
draft focus when the previewed template hides the control being edited.
The host can reopen the source at the same key even when the candidate
interface fails to render.

#### Draw the boundary

A lasso proposes members. Resolve selected occurrences to definitions
and list the proposed members before copying anything. A page inside
the lasso may be an example displayed by a view. A hidden predicate
outside it may be essential. Follow declared dependencies from the
selected roots, including inactive branches, assets, child programs and
required styles. Use W3b observations to explain the choices. A sample
run alone can miss the empty and failure branches.

Show each crossing at the edge of the group. Let the person follow
either end, change its disposition and see the result in place.

| Crossing in Citation Desk | Choice in this draft | What exists at the next launch |
| --- | --- | --- |
| Desk and Lens depend on Coast | Expose a scene input, with a collection adapter for independent use | Local source binding and coordinate frame |
| The tag picker inherits a personal rule | Include the reviewed literal **verify** as an editable default | A parameter, with no dependency on the person's settings |
| The count came from Inspect | Include the count display and its reading recipe once | Each instance reads its own results |
| Sources opens a reader | Require a compatible viewing contract only for the reader | The list still opens if the optional tool is absent |
| Selection feeds another app | Publish an optional output and leave it disconnected | No receiver, subscription or grant |
| A script or viewer comes from a provider | Reference its compatible operation and reviewed version | Resolve an admitted provider under W7 |
| An example shows private notes | Leave the examples behind | An unbound input, empty view or explicit sample fixture |

Include portable definitions only with the right to reuse them. Give
copies local keys, remap internal references together, retain shared
dependencies once and record permitted ancestry. A referenced component
keeps its identity and version constraints. Explain which uses follow
a new revision and which stay pinned. Make inbound data a typed input
or include an eligible producer. Make outbound uses optional outputs or
leave them outside. Dropping a required edge blocks the affected entry
until repaired. Never attach a hidden consumer to the new instance.

Run the checks again after each edit and before activation. Expand
nested dependencies for cycle and type checks. Revalidate source
revisions, port direction, cardinality, units, effects, disclosure,
reserved parts and required roles. A revision change while the boundary
is open calls for a fresh comparison. Avoid leaking even the name of a
private neighbor. A provider can report an unsatisfied requirement
without identifying its private implementation. Block export when
necessary. Inspect the materialized package as well as the visible list
for stray references, thumbnails, current inputs, credentials and grants.

#### Three meanings of position

| Edit | Stored meaning | Observable result |
| --- | --- | --- |
| Move the **Both** operator beside the tag picker in the diagram | Authoring view position | Easier to read. Membership and the running layout stay fixed |
| Choose **Use as layout** on a region of working views | A Forme with stable slots, split and stack intent, constraints and variants | Sources and the reader open side by side or stack when narrow |
| Bind a lens to a scene and drag it in the running view | Instance geometry in the declared frame, read by an explicit field rule | Membership changes at the admitted sample. The authored default stays fixed |

Show the affected target during the gesture. A region used for
layout can also be a working field when both bindings are present.
Use the [dynamics grammar](2026-10-28_dynamics_grammar_plan.md) for the
sample, coupling and response. A spatial rule can change a reading
without editing the definition. A layout change can affect membership
only through a declared dependency on that layout. Controls for ordered
slots, field bounds, port selection and connections must work without
dragging. Neither an overlap nor a redraw authorizes a write.

#### Try the same input twice

Use the two Tides occurrences from P5b. Only its introduction is in
Desk. Only its record is in Lens. Pilot is in both. One citation each
from Pilot and Tides points to Almanac with **verify**. A second Tides
citation to Almanac lacks the tag.

| Trial | Pages admitted | Almanac row |
| --- | --- | --- |
| Both by page | Pilot, Tides | Two reasons |
| Both by occurrence | Pilot | One reason |
| Move Lens off Pilot and keep the record inside, by occurrence | None | Absent |
| Change back to page with the same positions | Tides | One reason |

The row keeps its identity after the first change. Inspect its reasons to
see which citation dropped out. The open reference tile may still show
a previously opened page after the row leaves. Loss of permission has
different behavior under W3b. For independent opening, arrange the
collection in a local scene. Expect identical results only when the
occurrences, coordinates, assertions, frame and rules agree.

Keep a trial separate from an admitted run. Structural inspection
requires no provider. Preview uses fixtures and supported dry runs.
An action such as **Mark verified** previews the exact citation and
requested change. A real invocation needs a separate explicit action
and current owner approval. Removing the control, canceling a draft
or undoing an arrangement cannot reverse a completed source edit.

#### How much of this can run today

This illustrative launch definition uses Incipit's current schema 1.
The role names are examples. A test inventory can supply the matching
offers and exercise both routes. It models the startup contracts only.

```toml
schema = 1
id = "citation-desk"
revision = 1

[workspaces.main]
root = "desk"
tools = ["reader"]

[entries.embed]
workspace = "main"
input = "scene"
steps = ["desk"]
output = "view"

[entries.open]
workspace = "main"
input = "collection"
steps = ["arrange", "desk"]
output = "view"

[roles.arrange]
version = 1
input = "collection"
output = "scene"

[roles.desk]
version = 1
input = "scene"
output = "view"

[roles.reader]
version = 1
input = "subject"
output = "pane"
```

Incipit can read these entries, check compatible roles and dispatch the
linear steps. Each launch supplies its own inventory and invocation
identity. The root and steps are required for the chosen entry.
Removing **arrange** blocks **open** alone. Removing **desk** blocks
both. Removing **reader** leaves both entries available.

**Still needed.** The example cannot encode the desk's query, ports,
spatial rules, Forme, parameters, component identities or source maps.
Do not hide that graph in opaque settings or hard-code it in a provider
named after the app. Use W7's versioned project snapshot to reference
those typed declarations. Resolve a stable key and field back to the
same guarded buffer for both canvas and text edits. Use
[command surfaces C8](2026-12-14_command_surfaces_plan.md#c8-nested-programs-and-their-spaces)
for the executable subgraph and the
[portable component contract](../technical_architecture/2026-12-31_portable_application_components.md)
for role selection. A reusable provider must run a change of tag,
wiring or layout from the definition alone.

**Done when** a person can make the desk in a running Turnstone, close
its original inspector, edit the resulting tool, package the project
and open it on a clean compatible host. Walk back from the independent
count to its authored rule. Change the tag in source and the join key
in the diagram. Verify both edits survive reopening in either editor
without changing unrelated source. Run the table through both entries with
two independent instances. Exercise a missing reader, missing adapter,
stale reply, shared child, hidden required branch, invalid cycle,
unauthorized action, narrow screen and keyboard-only edit. Verify
Cancel, recovery and upgrading a pinned copy. A prototype that copies a workspace snapshot,
depends on the original window or includes private fixtures fails.

## Findings

- 2026-12-31, W4c. [Platen's Forme session](../../../host/crates/platen/platen/src/workspace/session.rs)
  bounds saved Undo and Redo at 32 layouts each. A layout captures
  arrangement, geometry and bounds. A dirty Apply prepares an undo
  entry. A matching successful save publishes it. See the
  [history tests](../../../host/crates/platen/platen/src/workspace/session/tests.rs).
  The [graph journal](../../../host/crates/incipit/graph/src/graph/journal.rs)
  can supply graph snapshots at retained cursors. The layout alone
  lacks the evidence to infer a citation predicate or an edit's cause.
  Pattern review and dormant desk overrides remain design work.
- 2026-12-31, W4c. [Incipit's link rows](../../../host/crates/incipit/src/roster.rs)
  keep assertion IDs alongside source and target. Platen's
  [workspace reconciliation](../../../host/crates/platen/platen/src/workspace/model.rs)
  prunes views of absent graph members. Its
  [placement path](../../../host/crates/platen/platen/src/workspace/model/views.rs)
  sets reading focus and can record a visit. Calling that path on each
  match would turn a background change into navigation. Reuse
  [repeated view and limit checks](../../../host/crates/platen/platen/src/workspace/model/tests.rs)
  and [Incipit's pressure policy](../../../host/crates/incipit/src/forme/pressure.rs).
  The keyed rule evaluation and passive placement above remain design work.
- 2026-12-31, W0a and W8a. [Incipit's reader and runner](../../../host/crates/incipit/src/application.rs)
  accept named entries sharing a workspace. Each entry has a nonempty
  linear list of steps. The root and those steps must bind. A missing
  tool goes in the [preflight report](../../../host/crates/incipit/src/application/tests.rs).
  `turnstone/application/turnstone.toml` uses `turnstone.graph` as its
  workspace root and `turnstone.resolve` as the start step. The
  [arrangement model](../../../host/crates/incipit/src/forme/arrangement.rs)
  has tile intents, groups and split or stack relations. Schema 1
  rejects unknown fields and has no authoring graph or Forme reference.
- 2026-12-31, W3b. [Connection answers](../../../host/crates/graphshell/graphshell-host/src/connection_answer/mod.rs)
  use graph routes. [Projection work](../../../host/crates/graphshell/graphshell-door/src/projection_offer.rs)
  carries a viewer, session and work ID. The [resident](../../../host/ports/mere-resident/src/door/projection_offers.rs)
  checks permitted viewers and tracks withdrawal and generation.
  [Hest outcomes](../../../crates/hest/src/invocation.rs) distinguish
  success, refusal and stale input. None of these alone proves which
  delivered value another owner consumed. A disclosure-aware trace
  and scoped edit offers remain design work.
- 2026-12-31, W4a. Platen's [geometry](../../../host/crates/platen/platen/src/workspace/model.rs)
  emits the active view of each stack. Its [document region](../../../host/crates/platen/platen/src/workspace/model/views.rs)
  chooses one visible cell per document, favoring the focused view.
  The [repeated reading test](../../../host/crates/platen/platen/src/workspace/model/tests.rs)
  checks two visible cells and one source cell after a split. The
  [drop proposal](../../../host/crates/platen/platen/src/workspace/session/preview.rs)
  uses view geometry. Cartography's [Forme region](../../../host/crates/canvas/cartography/src/canvas/forme_region.rs)
  rejects duplicate member keys. Keep a view's handle separate from
  the document key when projecting the editing overlay.

- 2026-12-31, W4b. The [resident panel query](../../../host/ports/mere-resident/src/resident_mere/owner_panel.rs)
  lists currently permitted direct and ambient routes and can read the
  selected graph's co-op guest. It filters out a fully blocked app.
  [Djinn](../../../host/ports/mere-resident/src/bin/djinn/owner_window.rs)
  formats rows as strings for the [panel host](../../../host/ports/mere-panel/src/main.rs)
  and [access panel](../../../host/crates/views/mere-view/src/access_panel.rs).
  Available and unavailable lists already differ. The panel needs
  structured, scoped answers for editing. [MereRoutes](../../../host/ports/mere-resident/src/resident_mere.rs)
  records and publishes a decision for a mere and app. Its denial covers
  both routes. It cannot express a machine exception. The
  [replication path](../../../host/ports/mere-resident/src/resident_mere/domain_replication.rs)
  uses a separate protected replica and scoped place. A device holding
  material cannot stand in for a program's current permission.

- 2026-12-30, W3a. `turnstone/src/pane_binding.rs` has active, named
  pane and pinned subjects. The [provider](../../../host/crates/graphshell/graphshell-door/src/projection_provider.rs)
  and [viewer tests](../../../host/ports/mere-resident/tests/all/app_projection_offers.rs)
  separate offering, viewer permission and withdrawal. They do not by
  themselves publish arbitrary controls between apps.
- 2026-12-30, W4a. [Live views](../../../host/crates/graphshell/graphshell-host/src/live_view.rs)
  keep scope and cursor. The [overmap](../../../host/crates/views/mere-overmap/src/lib.rs)
  checks the session and acknowledged position. [Field inspection](../../../host/crates/graphshell/graphshell-host/src/field_inspection.rs)
  distinguishes selector membership and rebuild eligibility. Cartography's
  [similarity field](../../../host/crates/canvas/cartography/src/canvas/field_bridge.rs)
  and [camera test](../../../host/crates/canvas/cartography/src/canvas/field_runtime_tests.rs)
  give the first comparison for the tray. A selector alone cannot prove
  that a particular force moved an item.

- 2026-12-20: [Incipit's application tests](../../../host/crates/incipit/src/application/tests.rs)
  cover incompatible roles, provider replacement and pending completion.
  The caller supplies the invocation number. The definition's numeric
  revision does not distinguish two working copies. D10 needs both a
  checked source snapshot and a host-local activation identity.

- 2026-12-20: Turnstone synthesis D69 separates clip retention from optional insertion in Knot. The host's `clip::write_clip_node` copies a body into the graph. Preserve its source link and preview behavior when projecting the retained clip address, rather than copying the body. Retire the old writer only after that path can reopen the same retained clip without authoring enabled.

- 2026-12-20: [Incipit application](../../../host/crates/incipit/src/application.rs) keeps the project separate from the current provider inventory and per-invocation state. The `application` feature needs neither a native shell nor a renderer. Feed only offers the host admits; parsing a definition cannot confer provider access.

- 2026-12-19: The [loader](../../../host/crates/script/document-host/src/mod_loader/loader/types.rs)
  distinguishes Native, Wasm and Lua; the [mod project kind](../../../host/crates/script/mod-host/src/kind.rs)
  selects a document script, parser or viewer component world. These are
  different axes. [Target admission](../../../host/crates/script/mod-targets/src/lib.rs)
  distinguishes allowed, planned and refused. Compiling a web host does
  not prove it can run a given guest.
- 2026-12-19: [`app-core`](../../../host/crates/script/app-host/src/lib.rs)
  carries action requests to a host sink. It does not declare the product,
  open its workspace or own its permissions. Command surfaces C7 already
  covers portable environments. Reuse that definition graph and its
  lifecycle checks rather than building a second extension system.

Checked on 2026-12-19 against Turnstone `a733a05b` and Graphshell `4e46e03a`.

- `turnstone/src/workbench_tiling.rs::CellPlacement` holds
  a list of member UUIDs and an active index. `turnstone/src/shell/renderers.rs`
  stores retained renderers separately; `turnstone/src/shell/content_pool.rs`
  distinguishes a node from a Reader appearance. These are useful boundaries
  for D2, not measurements of its cost.

- Turnstone already separates intent, live state and placement.
  `turnstone/src/panes/blueprint.rs` has `PaneSpec`, `PaneRecord` and
  `SpaceBlueprint`. The last describes **one OS window**. A space within a
  pane and a window are not yet interchangeable. The registry mixes reusable
  facts with Turnstone's renderer enum, legacy content factories and 22
  built-in registrations. Runtime kinds register separately.
- `turnstone/src/app/runtime_pool.rs` separates graph runtimes, pane-local
  views and arrangements. The graph pool still contains a compatibility
  cursor, a journal and a canvas fitted to a particular host. Both Map and
  Read can name the same Forme (`turnstone/src/panes/legacy_bridge.rs`).
  [Platen](../../../host/crates/platen/platen/src/tree_projection.rs) already
  maps arrangement members to tiles. Cambium's Workbench takes opaque tile
  identities and emits placement events.
- `turnstone/src/panes/workspace.rs::transfer_to` transfers payload, descriptor
  and view state together. `turnstone/src/app/pane_arms/app_tear_out_tile.rs`
  closes a member and mints an outer ID instead. Turnstone's `PaneId(u64)`,
  Incipit's [UUID pane identity](../../../host/crates/incipit/graph/src/pane.rs)
  and Cambium's tile key have different scopes. Equal numeric values are
  insufficient evidence that two records name the same pane.
- `turnstone/src/panes/blueprint/context.rs` already publishes records and
  actions. `turnstone/src/shell/shell_surface_plan.rs` verifies the source,
  admission and target again on submission. The reusable part is still tied
  to Turnstone's Inspector and concrete renderers.
- [Incipit](../../../host/crates/incipit/src/lib.rs) already supplies Forme,
  navigation, roster and trail vocabulary. [Graphshell host](../../../host/crates/graphshell/graphshell-host/src/lib.rs)
  already supplies admission, inspection, goal traversal and session services.
  The old editable port adds another application controller in
  `turnstone/ports/graphshell/src/{app,web_tree}.rs`. None of those owners
  by itself provides the common workspace described here.

## Progress

- 2027-01-01, W4c. Linked the two ways to author from History. A rule
  creates eligible placements. A command needs its own invocation.
- 2026-12-31, W4c. Recorded D18 and D19. Specified example selection
  in History, review of suggested rules and per-subject customization
  through disappearance and return. Design only.
- 2026-12-31, W4c. Recorded D17 and specified how to preview changes
  outside the region chosen for an enabled rule.
- 2026-12-31, W4c. Recorded D16 and designed how related records can
  create, change and retire tools while preserving independent work.
- 2026-12-31, W0a and W8a. Recorded D15 and designed the path from
  a working part in Turnstone to a reusable tool and a launchable app.
  The canvas editor and portable graph remain design work.
- 2026-12-31: W3b specifies tracing used inputs across layers, panes,
  Meres and apps, with separate review and owner outcomes. Design only.
- 2026-12-31: connected W4a to Turnstone D130 and primitive
  representations B5. Distinguished personal edits from named drafts.
- 2026-12-31: aligned W3a and W4 with Cambium inspect-customize D1.
  Added the Forme correspondence study under W4a. No new field behavior
  is implied by the existing two-view layout support.
- 2026-12-31: added W4b, the owner canvas, evidence paths, scoped change
  preview and enforcement checks. The existing app list remains read-only.
- 2026-12-30: recorded D13. Added W3a and W4a for relationship inspection,
  cross-app readings, the reservoir and field-driven panes. Design only.
- 2026-12-21: W1, W2, W6. Platen [binds repeated views to one document](../../../host/crates/platen/platen/src/workbench/views.rs)
  and [stages personal saves separately from draft edits](../../../host/crates/platen/platen/src/workspace/session.rs).
  [Shared limits](../../../host/crates/platen/platen/src/limits.rs) cover edits,
  restore and saved history. Deep trees use a checked preorder representation
  to fit the JSON reader without disabling its nesting check. See the
  [host guide](../../../host/crates/platen/platen/README.md#saving-placement-and-reading-state).
  Product integration, writer custody and cross-host interaction checks remain open.

- 2026-12-21: W1. Platen's [outer pane workspace](../../../host/crates/platen/platen/src/panes.rs)
  validates the host’s content kind and keeps pane payload, descriptor and view
  state together across Cambium placement changes and transfers. It works
  independently of the document renderer and Forme editor. The host still
  validates its own descriptor schema. Nested child identity, mounting and
  the cost check remain open.

- 2026-12-20: W7 supports TOML application roots, typed linear programs, entry-specific required roles, optional tools with refusal reasons, version checks and completion tickets. Recheck provider generations before dispatch and on completion. Dynamic installation, project editing, non-linear workflows and last-good upgrade handling remain open.

- 2026-12-19: D1–D3 recorded and the library and product responsibilities
  mapped. W0–W6 are open. D2's cost condition has not been measured.
- 2026-12-19: D4–D7 add the application definition, common runner and
  authoring contract. W7 and W8 are open. Turnstone owns its application
  project and the cross-host browser checks.
