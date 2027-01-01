# Personal Meres in applications

**Status: in progress, 2027-01-01.** Verify the private mesh on physical
devices and bind the common graph and reviewed authoring tools to product
surfaces. Applies reservoir D5–D14 in
`mere/design_docs/mere_docs/implementation_strategy/2026-10-28_reservoir_plan.md`
and [common authoring D8–D12](2026-12-29_common_authoring_plan.md#decisions).
This is integration, not another storage or editing protocol.

## Decisions

- **D1. Applications (Mark, 2027-01-01).** Applies Mere domain adoption D8. “Include all eight, the Mere viewer and Ortet where applicable. Keep Ringdown on Woodshed’s store and preserve community boundaries. (Recommended)”

  Links: area The stack · draws on mere:domain-adoption D8 · plans personal-meres · summary Integrate current data owners without inventing new stores.

- **D2. Opening and creating (Mark, 2027-01-01).** Refines reservoir D8. “Offer a choice when opening or creating, remember it with the item or workspace, and let users set a per-app default for that persona and device. (Recommended)”

  Links: area The stack · draws on mere:reservoir D8 · plans personal-meres · summary A remembered address wins over later changes to the default.

- **D3. Permitted graph (Mark, 2027-01-01).** Applies reservoir D6 and D7. “Start at the current item and let people expand into the whole graph that app may read, using a shared viewer. Keep permissions and sync in owner controls. (Recommended)”

  Links: area The stack · draws on mere:reservoir D6, mere:reservoir D7 · plans personal-meres · summary Project what this app may read.

- **D4. Explicit access (Mark, 2027-01-01).** Refines D3. On joining a shared place: “basically accessing your own meres is the same exercise, except you are also the grantee and the granter”

  Links: area The stack · draws on personal-meres D3 · plans personal-meres · summary Following an address and being allowed to view it are different operations.

- **D5. Live owners (Mark, 2027-01-01).** Refines common authoring D12. “Also support handoff to other running apps for joint edits, with each receiving owner confirming its part and reporting back.”

  Links: area The stack · draws on common-authoring D12 · plans personal-meres · summary Coordinate the participating applications without claiming a distributed commit.

- **D6. Presence (Mark, 2027-01-01).** Refines D4. “Join the invited view first. Offer opt-in live cursors and selections in the shared viewer, with following someone’s viewport a separate choice. Never store presence in the graph. (Recommended)”

  Links: area The stack · draws on personal-meres D4 · plans personal-meres · summary Live presence is optional, ephemeral and separate from following.

- **D7. Shared material (Mark, 2027-01-01).** Refines D4 and common authoring D8. “you don't get every node, just the nodes that someone makes available to you explicitly.” Mark chose: “Require explicit permission from the sharing owner for tool use and the local user’s joint approval. Otherwise keep it view-only for the tool. (Recommended)”

  Links: area The stack · draws on personal-meres D4, common-authoring D8 · plans personal-meres · summary An invitation alone never grants guest access.

- **D8. Draft authority (Mark, 2027-01-01).** Applies D5. “Have the receiving app offer a bounded view of its current draft, confirm the exact proposed edits there and use normal undo. Save stays explicit. (Recommended)”

  Links: area The stack · draws on personal-meres D5 · plans personal-meres · summary Only the receiving owner may change the offered draft.

- **D9. Portable reading (Mark, 2027-01-01).** Applies D3. “Show the permitted graph context, and an owner-supplied portable read-only view when available. Offer a capable editor separately. (Recommended)”

  Links: area The stack · draws on personal-meres D3 · plans personal-meres · summary Keep native editor ability independent from readability.

- **D10. Hocket (Mark, 2027-01-01).** Applies D2. “Switch the library, keep the project bound to its original Mere and label where it saves. Prompt about unsaved work only when replacing the project. (Recommended)”

  Links: area The stack · draws on personal-meres D2 · plans personal-meres · summary Browsing never retargets an existing save.

- **D11. Offline recall (Mark, 2027-01-01).** Applies D2. “Remember its exact persona and Mere locally, and allow that owner’s already-authorized offline data there. Recheck before reconnecting or uploading; never fall back to another home. (Recommended)”

  Links: area The stack · draws on personal-meres D2 · plans personal-meres · summary Scope offline material to the original address.

- **D12. Cross-domain reading (Mark, 2027-01-01).** Refines D4. “Grant individual items for this session by default, with an explicit option to browse an entire permitted domain. Keep the grant read-only. (Recommended)”

  Links: area The stack · draws on personal-meres D4 · plans personal-meres · summary A domain-wide read requires an explicit grant.

- **D13. Local handoff (Mark, 2027-01-01).** Refines D5. “Offer explicitly shared live targets on this device. Use Co-op for remote material; don’t enumerate other devices’ unsaved drafts. (Recommended)”

  Links: area The stack · draws on personal-meres D5 · plans personal-meres · summary Discover only offers made by local owners.

- **D14. Use together and import (Mark, 2027-01-01).** Refines reservoir D2. “Offer “Use together” for one combined view, plus a reviewed owner-by-owner import for people who want copies in another Mere. Keep the source intact. (Recommended)”

  Links: area The stack · draws on mere:reservoir D2, personal-meres D3 · plans personal-meres · summary Browse without moving records, or explicitly import with each owner.

- **D15. Import audience (Mark, 2027-01-01).** Applies D14. “Preview the destination audience and sync changes. Require explicit approval for any widening, and block owners that cannot establish the audience. (Recommended)”

  Links: area The stack · draws on personal-meres D14 · plans personal-meres · summary Block uncertain disclosure and require separate review of new readers.

- **D16. Offers (Mark, 2027-01-01).** Applies D13. “The owner selects material and starts a one-use offer. Show just that offer to eligible local apps until it is used, revoked or the editor changes. (Recommended)”

  Links: area The stack · draws on personal-meres D13 · plans personal-meres · summary Local discovery reveals the available offer, not other drafts.

- **D17. Grant picker (Mark, 2027-01-01).** Refines personal-meres D12. “Open the trusted Mere viewer to choose the item or permitted domain. Return just that temporary read grant to the requesting app. (Recommended)”

  Links: area The stack · draws on personal-meres D12, personal-meres D4 · plans personal-meres · summary Choose before disclosure in the trusted viewer.

- **D18. Copying links (Mark, 2027-01-01).** Refines personal-meres D14 and D15. “Create fresh identities. Offer links between confirmed copies in review. Keep other links at the source unless explicitly included as cross-Mere references. (Recommended)”

  Links: area The stack · draws on personal-meres D14, personal-meres D15 · plans personal-meres · summary Map only confirmed copies and review links separately.

- **D19. Notebook histories (Mark, 2027-01-01).** Applies personal-meres D2. “Keep each open draft and clip destination bound to its original Mere. Let people open another notebook alongside it through its owning provider. (Recommended)”

  Links: area The stack · draws on personal-meres D2, mere:reservoir D8 · plans personal-meres · summary Open notebooks side by side without redirecting drafts.

- **D20. Source window (Mark, 2027-01-01).** Applies personal-meres D1 and D8. “Put the source window and its offer, comparison, undo and Save in Graphshell using Ortet’s existing file owner. Keep raw Ortet independent. (Recommended)”

  Links: area The stack · draws on personal-meres D1, personal-meres D8 · plans personal-meres · summary Graphshell hosts Ortet’s byte owner without adding Mere to Ortet.

- **D21. Repeated copies (Mark, 2027-01-01).** Refines personal-meres D18. “Recognize the same confirmed source version where the owner has evidence. Offer an explicit new copy for a later version, keeping previous imports untouched. (Recommended)”

  Links: area The stack · draws on personal-meres D18, personal-meres D14 · plans personal-meres · summary A new version never silently overwrites a prior import.

## Phases and done-conditions

### Physical mesh

Two separately rooted processes on different machines use the listed-device
transport, real private routes, a disposable identity and synthetic records.
The controller may relay test enrollment and rendezvous material, barriers
and verification results, never application data. Require an active direct
path to the other machine. Confirm a preexisting record crosses only after
opt-in, retains its reference and can be edited by its owner on both
machines. A source link must arrive without its local-only target. Require
a restricted stub, independent access checks, withdrawal, a durable reopen
and a conflict resolved by the owner. Record which transports and validators
actually ran. A same-machine pass is not physical evidence.

### Application storage and graph

Use the admitted application, the resident persona and the chosen home for
all record, body and link work. Keep old default addresses and application
authority. Reopening a selection cannot redirect to another home when a
grant, validator, persona or connection disappears. Exercise separated
stores, restart, missing access and restricted links through product routes.

### Joint tools

Bind product actions to the shared request, invocation-local grants,
per-run disclosure and independent review. Exercise stale input, lost
confirmation and declined prerequisites. Distinguish working state from
durable completion and report product-specific acceptance by surface.
Keep ordinary commands and independent single-role tools intact.

## Findings

- 2027-01-01. [The resident history check](../../../host/ports/mere-resident/src/sync/domain_home_tests.rs)
  exercises two software devices. [The kept-version harness](../../../host/ports/mere-resident/src/sync/document_history/tests/fleet.rs)
  also checks the address of a live physical path.
- 2027-01-01. [Attached](../../../host/ports/domain-store/src/attached.rs)
  can bind a persona and home for its workers. Its ordinary join and open
  still select the default partition. Applications must explicitly carry a
  different choice. A default-domain grant is not an additional-home grant.

## Progress

- 2027-01-01. Identified the existing pairing, selection and application
  owner boundaries. Browser notebook ownership is shared with Turnstone's
  notebook work, not a second browser store.

- 2027-01-01. Ran the [two-machine controller](../../../host/scripts/personal_meres_fleet.py)
  with disposable identities on Windows and Linux. Both verified the direct
  authenticated path, initial record identity, return edit, restricted
  cross-home target, disconnection, independent policy choices, narrower
  access on restart, revocation of an open connection and clean shutdown.
  A Windows pair exchanged enrollment documents but did not establish the
  expected direct path in either direction. This is not evidence that every
  peer is reachable. The two successful machines' ordinary device directories
  separately reported unconfigured personal sync. Pairing was left alone.
- 2027-01-01. Added the [shared viewer](../../../host/crates/views/mere-places/src/lib.rs),
  [application binding](../../../host/ports/domain-store/src/places.rs),
  [workspace choices](../../../host/ports/mere-resident/src/resident_reservoir/choices.rs)
  and [one-use offers](../../../host/ports/mere-resident/src/resident_reservoir/live.rs).
  A live owner still confirms both disclosure and exact draft changes.
  Exercised the local application door, including a spent offer. Product
  mounts, invocation review and invitations require separate checks.
- 2027-01-01. Added the [joint controller](../../../host/ports/domain-store/src/places/joint.rs)
  and [combined view](../../../host/ports/domain-store/src/places/combined.rs).
  Linux exercised the actual two-owner mailbox with bounded text and
  arrangement offers and the joint Wasm component. The test owners checked
  both offers before the first apply. This checks protocol delivery, not
  saving in a product. The combined view is a new read of each home,
  deduplicated by full references; it cannot supply a write stamp.
- 2027-01-01. [Held histories](../../../host/crates/graphshell/graphshell-door/src/log_door/held.rs)
  can request a selected partition. A connection loss rechecks the persona
  and enrollment rather than reopening a bare domain route.
- 2027-01-01. The [temporary read](../../../host/ports/mere-resident/src/resident_reservoir/picker.rs)
  is tied to one application connection. The candidate list goes to the
  trusted owner window only. Linux ran the [application-door test](../../../host/ports/mere-resident/src/resident_mere/tests/common_graph/picker.rs)
  including a changed choice, separate connections, hidden target, item
  and domain grants and live denial. Both owner and resident window
  binaries compiled; this does not establish a headed window pass.
