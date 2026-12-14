# Mere in desktop title bars

**Status (2026-12-13):** Compass history cues implemented in Cambium.

## Decisions

- **D1. Two histories (Mark, 2026-12-13).** Refines Turnstone user-agent taxonomy D19: "Single chevron for page history, accent double chevron for Trail, mirrored on Forward." A host with one history can keep its ordinary destination labels. A host with both supplies the next step's kind separately from its title. Keep Up/Down structural.
  Links: area navigation · draws on turnstone:user-agent-taxonomy D19 · summary distinguish page and Trail steps in the compass

- **D2. Compass position (Mark, 2026-12-13).** New. "Left of the owning row, after native controls or app mark. Move Knot and Woodshed; keep the owner graph’s compass in its graph row." Keep the same order for keyboard and pointer, including when a toolbar is docked below the document. This is a placement rule for existing compasses, not a requirement to add one.
  Links: area navigation · summary compass leads its owning row after native controls or branding

- **D3. Window and navigation order (Mark, 2026-12-13).** Refines D2 across the desktop apps. “Keep the app mark left, after any traffic lights, then compass → omnibar → actions → native buttons where present. Hide the mark first under pressure.” Apply the order to the slots a host owns, including an independent graph or workspace row. Keep window controls in the frame when navigation moves.
  Links: area navigation · summary preserve the platform controls and prioritize navigation over branding

- **D4. Action and location pressure (Mark, 2026-12-13).** New. “Use icons throughout, with hover/focus labels and accessible names. Fold actions into a labeled overflow menu as space runs out.” Keep one row. “Collapse the omnibar to a search/address button that opens the full-width editor. Preserve a visible warning for insecure pages.”
  Links: area navigation · summary preserve labeled access to commands and an editable address at narrow widths

## Responsive row

Done when the app mark yields before commands, commands remain reachable by name, navigation and native hit targets remain separate, and narrow address editing retains the same text, selection and trust information. Application actions retain their command IDs and targets when their presentation changes. A title without navigation can elide, but must leave its action and caption groups intact.

Future direction, not a shipped setting: assign commands to positions by stable ID, keep personal order independent of temporary overflow, and allow navigation to dock at any edge. A catalog browser should expose more than a flat list. The grouping model is open.

## Compass phase

Done when the same button changes shape, theme color, tooltip and accessible name with its target in either direction. Disabled buttons must lose the cue. A document titled "Previous page" must still be identifiable as a Trail destination.

## Rulings, 2026-12-05

Refines the shared desktop title bar and the reservoir's existing access rules. Mark chose a compact panel for the focused pane, a link to the full Mere view, and a persistent button on local-only screens so the person can still browse their meres. The panel belongs to the owner. The calling app supplies focus and receives no list of people or applications.

## Behavior and ownership

The title row offers **Mere** beside the app's existing actions. A local file, a device journal and an unbound pane show **No active mere**. A resident-backed pane identifies its actual domain and, when known, its graph session. A planned domain or an app name cannot establish that a screen is backed by a mere. **Browse meres** opens the owner's catalog. Opening the panel is a read and must not ensure a mere, attach a writer, start a sharing listener or issue an invitation.

Djinn owns the catalog and the live application route policy. The owner view distinguishes explicit and ambient access for each domain. People with access through a graph invitation are identified for that graph alone. Effective access accounts for expiration, revocation and custody; a failed or unsupported read displays an unavailable state. Invitation material, catalog entries and access lists stay on the owner side. The existing resident status route has an unpinned application label and must not return this data.

A pane supplies the domain, the persona-bound mere ID from its catalog card, and the attached session ID if known. A domain name alone cannot select a roster: two personas can each have a mere named `notes`. Catalog selections and full-view requests carry the same identity check. Launching Turnstone uses its existing grant; opening the owner window does not grant Turnstone access.

**Refinement, 2026-12-05:** The full view belongs in Djinn. Selecting a mere
in the catalog or opening the full view from the access panel embeds the
shared read-only graph GUI. The owner may select a saved session and inspect
a record without granting Turnstone access. **Open in Turnstone** is a
separate action subject to Turnstone's direct grant. A missing session or a
lost custody check clears the old graph rather than substituting another.

The desktop graph in Djinn, Turnstone’s resident pane, Knot and Cleromancy
uses the Cartography canvas that renders Turnstone’s front graph. Fit and pan
are pane-local; a wheel over the graph zooms at the pointer, including on a
scrolling page. Selecting a node or following a relation dispatches through
the embedding app’s existing action handler. Djinn can inspect any disclosed
record, but the view has no edit or save route. The Turnstone handoff names
the persona-bound mere, session and selected node. Both ends verify the
destination; neither a stale record nor a different persona falls back to a
different graph.

### Graph navigation and search scope

The owner graph is the surface. The omnibar shows the current mere and session;
Cambium’s compass distinguishes Back/Forward from Up/Down. Up shows the mere’s
sessions as navigable graph nodes. The top-right menu holds layout, fit, access
and the separate Turnstone handoff. Typing searches this graph first, including
disclosed record fields. “All accessible sources” searches existing readable
local sessions and available replicas. Selecting a result goes to its own
mere, session and record; Back restores the prior record and camera. Only
address coordinates belong in navigation history, never the record contents.

A query must not leave the device merely because the owner widened the scope.
An online-only reservoir requires a separate explicit search directed to that
reservoir and a current grant. Its owner must enable a read-only search
service; running Djinn or holding a replica does not enable it. An app’s
grant, an ambient route, or the ability
to dial a peer is not a read grant for the owner window.

**Refinement, 2026-12-06:** Pairing remains device enrollment. An owner issues
a separate read invitation for each mere, to a reader's attested search
contact. The reader imports the invitation in **Search invitations**. Neither
import nor typing dials a peer. **Search [reservoir]** is a distinct action;
it searches only invited meres at that reservoir. Opening a hit keeps its
issuing source in the compass history. The invitation cannot edit records,
enumerate the reservoir, or give Turnstone access. Disabling the listener,
withdrawing the invitation, expiry, and loss of custody deny further reads.
Search contact and invitation files carry public attestations, not signing keys.

## Done conditions

- Open Mere from Cleromancy, Knot, Turnstone, Signalman, Woodshed, Hocket and Redshank. Keyboard and pointer both reach it alongside the native caption controls.
- Change the active pane or graph and inspect again. The panel shows the new selection and drops the previous selection's permissions.
- From a local-only screen, browse the owner's existing meres and open a selected full Mere view.
- Compare explicit, ambient, read, and edit grants. Revoke the grant, expire an invitation, lock the vault and disconnect the resident. Previously visible entries clear when the owner can no longer verify them.
- Check that the caller receives only the result of opening the panel and that neither opening nor refreshing it mutates the graph.

## Findings

- 2026-12-13: The command and hint styles added four lengths and two colours. All 408 names were unique, but the token test still expected 402.
- 2026-12-13: `host/crates/cambium/cambium/src/scope_navigation.rs` used the same arrow for each destination. The Mere owner window already leads `graph-nav-row` with the compass in `host/ports/mere-panel/src/navigation.rs`; that row belongs to the graph, not the calling application.

## Progress

- 2026-12-13: Replaced the fixed total with coverage of every declared sheet. The title-bar test checks all six names, their kinds and their expanded CSS references.
- 2026-12-13: Added typed page and Trail targets, a theme token for the Trail mark, and focus, label and disabled-state coverage. Hosts with ordinary visit labels keep the single chevron.
