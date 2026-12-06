# Mere in desktop title bars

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

## Done conditions

- Open Mere from Cleromancy, Knot, Turnstone, Signalman, Woodshed, Hocket and Redshank. Keyboard and pointer both reach it alongside the native caption controls.
- Change the active pane or graph and inspect again. The panel shows the new selection and drops the previous selection's permissions.
- From a local-only screen, browse the owner's existing meres and open a selected full Mere view.
- Compare explicit, ambient, read, and edit grants. Revoke the grant, expire an invitation, lock the vault and disconnect the resident. Previously visible entries clear when the owner can no longer verify them.
- Check that the caller receives only the result of opening the panel and that neither opening nor refreshing it mutates the graph.
