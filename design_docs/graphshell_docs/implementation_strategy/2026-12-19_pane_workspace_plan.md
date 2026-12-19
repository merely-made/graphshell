# The Graphshell pane workspace

**Status: plan, 2026-12-19.** The pieces below exist in several
owners. The combined workspace has not shipped. W0–W6 name capabilities
and checks, not a build order.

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
review is recorded in Turnstone as graphshell-synthesis D44.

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

## Boundaries

This work belongs in the **host** workspace. Extend the existing owners
rather than putting application state in the contract root. A headless
endpoint, relay or client must still work without constructing a pane.
Cambium may consume contracts; it must never depend on this host code.

| Owner | Responsibility |
| --- | --- |
| Mere and each source owner | Domain facts, RDF and queries, authoritative revisions, disclosure and acceptance of writes. A local graph, a document and a carried projection need different adapters. |
| Graphshell | Bind a pane to a source and projection, resolve what it follows, coordinate views, route commands and preserve the relationships when placement changes. Use Incipit for semantic arrangements and Platen for their tiled projection. |
| Cambium | Window and surface lifecycle, docking and split mechanics, control layout, event delivery, focus traversal, IME and accessibility. Receives a placement and returns interaction events. |
| Genet and Scenograph | Document layout and presentation, and scene layout and presentation respectively. The host supplies content slots. Graphshell's Cartography supplies graph-specific inputs. See the [engine plan](../../scenograph_docs/implementation_strategy/2026-12-19_scenograph_engine_plan.md). |
| Application | Choose the sources, tools, initial arrangements, settings, command meanings and access policies. Supply platform services. An application can use a subset of the tools. |

The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
still governs guests. A pane is a local context, not a protocol session.
A retained Cambium subtree and a projection over a carrier can both occupy
a pane. Whether one mounting contract can implement the other remains open
there. Nesting a Workbench does not re-export a guest or delegate a grant.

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

### W1. Pane identity, composition and placement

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
| Trail, Overmap, Settings and Transcript | Access and lineage rows, settings and interaction contributions. The application decides what to retain, expose, open or recover. |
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

## Findings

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

- 2026-12-19: D1–D3 recorded and the library and product responsibilities
  mapped. W0–W6 are open. D2's cost condition has not been measured.
