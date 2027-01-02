# Personal Meres in applications

**Status: in progress, 2027-01-02.** Verify the private mesh on physical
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

- **D22. New and existing invitations (Mark, 2027-01-01).** Refines D4 and D7. “Keep existing session invitations valid. For new Mere shares, choose items explicitly and offer “share this entire session” separately.”

  Links: area The stack · draws on personal-meres D4, personal-meres D7 · plans personal-meres · summary Share selected items by choice without narrowing existing session grants.

- **D23. Dependencies (Mark, 2027-01-01).** Refines D14 and D15. “Show required dependencies and their audience together. Leave optional material out unless selected, and refuse an item the owner cannot copy safely.”

  Links: area The stack · draws on personal-meres D14, personal-meres D15 · plans personal-meres · summary An import requires an owner-approved set of records.

- **D24. Item proposals (Mark, 2027-01-01).** Applies D5 and D22. “Start item shares read-only. Allow separately approved proposals through the owning app. Keep full-session editor invitations distinct.”

  Links: area The stack · draws on personal-meres D5, personal-meres D22 · plans personal-meres · summary Separate reading from proposing, and both from editor access.

- **D25. Destination Maps (Mark, 2027-01-01).** Applies D18 and D23. “Create a separate Map for each reviewed source Map, preserving the group with fresh identities and no inherited invitations.”

  Links: area The stack · draws on personal-meres D18, personal-meres D23 · plans personal-meres · summary Preserve the grouping without inheriting invites.

- **D26. Radio journals (Mark, 2027-01-01).** Refines D1 for Signalman. “Keep each confirmation independent. Name the radio, selected Mere and older and future text sharing explicitly, and leave replication to owner controls.”

  Links: area The stack · draws on personal-meres D1 · plans personal-meres · summary Confirm each radio and Mere separately.

- **D27. Import review (Mark, 2027-01-01).** Refines D14. “Keep one import review in the trusted Mere window. Ask each installed owner for its copy plan and let that owner write. Show what’s unavailable.”

  Links: area The stack · draws on personal-meres D14, personal-meres D15 · plans personal-meres · summary Separate the trusted audience review from an owner’s native read, validation and write.

- **D28. Import owners (Mark, 2027-01-01).** Applies D1. “Cover the eight apps plus private projects. Keep community membership and authority out of imports.”

  Links: area The stack · draws on personal-meres D1, personal-meres D27 · plans personal-meres · summary Include private projects and keep community authority at its source.

- **D29. Starting history (Mark, 2027-01-01).** Refines D21. “Start a new history at the reviewed version. Preserve the content and required dependencies, with a private source-version receipt.”

  Links: area The stack · draws on personal-meres D21, personal-meres D23 · plans personal-meres · summary Keep a private version receipt rather than inheriting the old history.

- **D30. Physical Co-op (Mark, 2027-01-01).** Applies D6 and D24. “Run two real native viewers on separate machines with an item invitation. Verify cursor, selection, independent viewport following, a reviewed proposal, withdrawal, reconnect and restart, plus a full-session control.”

  Links: area The stack · draws on personal-meres D6, personal-meres D22, personal-meres D24 · plans personal-meres · summary Verify invited views on a live link with a separate session control.

- **D31. Project material (Mark, 2027-01-01).** Refines D23 and D29. “Copy the reference and required bodies. Offer each complete captured draft separately, naming its staged, disk and unsaved material. Refuse incomplete captures. Leave checkouts untouched.”

  Links: area The stack · draws on personal-meres D23, personal-meres D29 · plans personal-meres · summary Copy immutable project records and explicitly included, verified captures only.

- **D32. Personal subjects (Mark, 2027-01-01).** Applies D15 and D29. “Create a fresh local contact with the reviewed label by default. Allow an explicit choice of an authorized destination subject. Keep proofs and permissions behind.”

  Links: area The stack · draws on personal-meres D15, personal-meres D29 · plans personal-meres · summary Never infer subject identity from a matching name.

- **D33. Notebook copies (Mark, 2027-01-01).** Applies D18 and D29. “Copy the saved title and source exactly, including embedded addresses. Keep signed relations and evidence with the original. Offer verified common-graph links separately.”

  Links: area The stack · draws on personal-meres D18, personal-meres D29 · plans personal-meres · summary A new note carries its saved content, not a former writer's authority.

- **D34. Campaign save (Mark, 2027-01-02).** Refines personal-meres D29. “One playable copy at the selected verified save. Keep the other branches and invitations at the source. (Recommended)”

  Links: area The stack · draws on personal-meres D29 · plans personal-meres · summary One selected version starts a playable campaign.

- **D35. Message archive (Mark, 2027-01-02).** Refines personal-meres D29. “Let me select sent, received or unsent material, with voice and contact details as inert records. Never send it or merge live contacts. (Recommended)”

  Links: area The stack · draws on personal-meres D29 · plans personal-meres · summary The archive cannot send or reconfigure a recipient.

- **D36. Copied consultation (Mark, 2027-01-02).** Refines personal-meres D29. “A fresh consultation that preserves the time, exact draw and immutable evidence, without reusing its request token. (Recommended)”

  Links: area The stack · draws on personal-meres D29 · plans personal-meres · summary The new occasion has its own identity, not a replay of an old request.

- **D37. Consultation inputs (Mark, 2027-01-02).** Refines personal-meres D23. “Show and require approval for the necessary inputs. Leave reflections and optional context out unless chosen. Never create personal facts automatically. (Recommended)”

  Links: area The stack · draws on personal-meres D23 · plans personal-meres · summary Only selected evidence and context enter the receiving consultation.

- **D38. Audio region (Mark, 2027-01-02).** Refines personal-meres D23. “Verify and copy only the required passage. Offer linked takes individually. Leave sibling takes and device setups behind. (Recommended)”

  Links: area The stack · draws on personal-meres D23 · plans personal-meres · summary Copy a verified excerpt and only the chosen takes.

- **D39. Practice kind (Mark, 2027-01-02).** Refines personal-meres D29. “Keep its kind. Add a working Set as inactive and a saved Set as a new saved entry. (Recommended)”

  Links: area The stack · draws on personal-meres D29 · plans personal-meres · summary A copy does not replace the active practice.

- **D40. Private listening notes (Mark, 2027-01-02).** Refines personal-meres D15. “Only when explicitly selected and the destination audience is provably the same or narrower. Otherwise require changing it in Redshank first. (Recommended)”

  Links: area The stack · draws on personal-meres D15 · plans personal-meres · summary Require proof before moving private words to another library.

- **D41. Episode sources (Mark, 2027-01-02).** Refines personal-meres D23. “Require explicit transfer and verification of playable bytes. Copy URLs without subscribing or fetching. Offer transcripts and notes separately. (Recommended)”

  Links: area The stack · draws on personal-meres D23 · plans personal-meres · summary Move verified audio or the URL, never an unusable device handle.

- **D42. Empty seats (Mark, 2027-01-02).** Refines personal-meres D34. “Keep unoccupied seats and in-game labels needed for play. Remove identities, grants, sharing and control on the copy only. (Recommended)”

  Links: area The stack · draws on personal-meres D34 · plans personal-meres · summary A seat is a game record, not an invitation.

- **D43. Device media (Mark, 2027-01-02).** Refines mere:reservoir D11. “Keep the files sealed locally now. On explicit sync, transfer the referenced bodies under the destination’s rules, preserving item identities. Block incomplete histories and explain why. (Recommended)”

  Links: area The stack · draws on mere:reservoir D11 · plans personal-meres · summary Sync only verified media without changing owner record identity.

- **D44. Media on demand (Mark, 2027-01-02).** Refines personal-meres D43. “Keep that behavior. Verify each original before publishing the history, fetch and verify files on open, and distinguish remote files from offline copies. (Recommended)”

  Links: area The stack · draws on personal-meres D43 · plans personal-meres · summary Verify before publication and fetch verified bytes on demand.

- **D45. Recoverable sessions (Mark, 2027-01-02).** Refines personal-meres D43. “Include them as trashed, disclose this before enabling sync, and exclude unreferenced files. (Recommended)”

  Links: area The stack · draws on personal-meres D43 · plans personal-meres · summary Keep Trash status and disclose its files before opting in.

- **D46. Older readers (Mark, 2027-01-02).** Refines personal-meres D43. “Allow capable devices to sync. Use a versioned record that older readers refuse rather than displaying a broken history. Keep unaffected histories compatible. (Recommended)”

  Links: area The stack · draws on personal-meres D43 · plans personal-meres · summary Keep plain history compatible and refuse unsupported media bindings.

- **D47. Legacy recordings (Mark, 2027-01-02).** Refines personal-meres D43. “Keep that history local and identify the missing recordings. Offer to make reviewed portable copies of the selected passages through Woodshed, preserving the originals. (Recommended)”

  Links: area The stack · draws on personal-meres D43 · plans personal-meres · summary Name the missing material in Woodshed and offer only reviewed passages.

- **D48. Required destination (Mark, 2027-01-02).** Applies personal-meres D27. “Show the destination journal in review. Use the sole journal if there is one, offer a choice when there are several, and allow a new journal. (Recommended)”

  Links: area The stack · draws on personal-meres D27 · plans personal-meres · summary Owners can require a destination choice before approval.

- **D49. Destination identity (Mark, 2027-01-02).** Refines personal-meres D21 and D48. “Recognize the same copy in A whether it was automatic or selected. Allow a separately reviewed copy into B or a new journal. (Recommended)”

  Links: area The stack · draws on personal-meres D21, personal-meres D48 · plans personal-meres · summary Match the confirmed destination session, not the choice used to reach it.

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

### Reviewed owner imports and live Co-op

The trusted owner window compares two explicitly selected, open Meres of
the current persona. Require admission to both and a current, owner-issued
comparison. Bind a pending request to the admitted connection. Resolve
every optional choice again before approval. Refuse changed content,
unknown audiences, stale approvals and unavailable owners. Require owner
validation and durable read-back, then store private evidence outside
both public graphs. A lost reply is not permission to replay a command.
Check fresh identity, repeated and later versions, preservation of the
original, reopen, and required and optional bodies for each adapter.
Where a Mere holds several histories, match an earlier copy only in its
confirmed session. Check both an automatic choice later made explicit and
a freshly created journal later selected by name. Retain the exact
destination precondition for every write, including a link-only review.

The [owner interface](../../../host/ports/mere-resident/src/resident_reservoir/imports.rs)
carries labels, a selected version, optional keys, required disclosures,
an opaque destination precondition and (when available) a graph endpoint.
It does not carry the document, a device credential or a preapproved write.
The resident dispatches only to the admitted provider that supplied the
comparison. The two resident-owned domains use the same review with an
in-process domain client. The public owner route remains read-only. Show
installed owners without an active service as unavailable. A plan that
requires an unavailable history or a locked body is not actionable.

Exercise D30 over the same physical network as the personal mesh with
two **different** disposable people. Confirm private selection, separate
viewport consent, filtered records and live state, explicit owner review,
verified admission after reconnect, withdrawal and a newly issued whole
session. Check the durable graph in another process while there is live
state to lose. Record real presentation separately from protocol tests.
Repeat the mesh and prior failed resident agreements on the published
P6a repair.

An owner may return a comparison with choices but without a destination
precondition. Show its choices and withhold approval, links and installation
until a fresh comparison names a destination. Older desks already reject
an empty destination. A finished review still requires an exact recheck.

### Device media on explicit sync

Count files referenced by validated records, not everything in the local
media directory. Verify each sealed source against the owning store and
recheck custody before making a mesh copy. Replacing a transport address
inside a project also changes its revision. Instead, preserve the original
record and bind its existing reference to the new sealed transport inside
the protected domain history. Refuse an incomplete or unrecognized set
before publishing it. A retry after interruption must recover without
duplicating a line or substituting a different version. Test missing and
corrupt bodies, an unrelated staged file, the wrong Mere, multiple owners,
restart and a second device obtaining the exact bytes from the history.

Include recoverable sessions as trashed and name this scope before opt-in.
An earlier reader must reject an affected line from its first operation.
Make original, cached and remote availability distinct. When a device-only
recording blocks the history, the trusted window directs the user to the
Woodshed owner to identify the affected Sets and review portable excerpts.
Neither the diagnostic nor a link gives another app the old recording.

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

- 2027-01-02. A destination option can disappear when one session remains.
  The [receipt](../../../host/ports/mere-resident/src/resident_reservoir/copies/native/install.rs)
  now records the session confirmed by the owner after reopening the copy.
  A scoped comparison excludes only the nominated selector from content
  matching. The picker and revision are still part of approval. Graph links
  require a unique endpoint in that session; the receipt does not require a
  public node. Older unscoped receipts still match unscoped reviews.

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
- 2027-01-01. [Source](../../../host/ports/mere-panel/src/source.rs)
  mounts the Genet file owner under `mere-panel --source <file>`. The
  comparison is byte exact, including invalid UTF-8. A local test on Linux
  checked out-of-range edits, stale reuse after undo, redo, explicit save
  and refusal after another writer changed the file. Ortet did not gain a
  graph dependency.
- 2027-01-01. [Scoped Co-op](../../../host/crates/graphshell/graphshell-host/src/coop/shared_view.rs)
  supports read-only node sets and owner-reviewed title proposals. A
  selected invitation exposes only selected nodes and relations between
  them. Session parts and the author list stay outside that view. Live
  cursor, selection and top row have distinct controls in the
  [shared viewer](../../../host/crates/views/mere-places/src/shared.rs).
  These values expire and are not journaled. The Linux restart test
  checked that the item grant survived and presence did not.
- 2027-01-01. In the trusted Mere window, Import copies compares the
  source and destination of one Map at a time. [The owner](../../../host/ports/mere-resident/src/resident_mere/copies.rs)
  imports selected page addresses and titles into a new Map. Its private
  receipt identifies the source version and the confirmed destination.
  Links are a separate write after read-back. The [test](../../../host/ports/mere-resident/src/resident_mere/tests/common_graph/imports.rs)
  checked audience changes, grouping, link endpoints, repeated versions
  and an independent later source edit. Graph owners with a private
  validator, kept logs or opaque dependencies require their own copy
  operations. The viewer cannot treat those as collections of URLs.
- 2027-01-01. Reran 26 Co-op, five common graph and one file-owner tests
  on Linux. The browser tab reads a separate projection, without the
  owner's live room. The first headed source window lacked the panel
  theme. Reused that theme, then used keyboard and pointer input in a
  virtual display to replace 43 bytes, undo, redo and explicitly save.
  The file stayed intact until Save. The picker and copy window captures
  used synthetic owner frames, not a second physical Co-op session.
- 2027-01-01. [Two native viewers](../../../host/crates/graphshell/graphshell-host/tests/coop_viewers.rs)
  on O-PC and Y-PC passed the [physical Co-op run](../../../host/scripts/coop_fleet.py).
  Six invited nodes, a seventh excluded, pending review without a write,
  independent viewport following, live cursor and selection, withdrawal,
  reconnect and restarting the owner in another process were exercised.
  The saved rename and item grant survived; an unapproved proposal and
  presence did not. A retired grant could not inherit the subsequent
  full-session editor invitation. These are native shared controls driven
  by a test host, not the packaged Turnstone UI. Y-PC used software GL
  after the Intel shader compiler crashed. A Windows SSH session on Z-PC
  had no usable presentation surface. Only synthetic profiles were used.
- 2027-01-01. Repeated the native Co-op check **after** stack-components
  D32 (Graphshell `0fb222138`), including distinction between whole-session
  readers and item grants. Both viewers reached all 15 checkpoints and
  exited cleanly. Windows also passed 12 top-level resident integrations.
  The [physical mesh test](../../../host/ports/mere-resident/src/sync/personal_meres_fleet.rs)
  had treated a node UUID as a unique cross-store lookup. Two distinct
  Meres legitimately contained that UUID. Require a unique session in
  the named store and check both endpoint identities in either result
  order. O-PC dialled T-PC and both passed restricted disclosure,
  bidirectional edits, disconnection, concurrent offline policies, narrower
  access after restart, revocation and shutdown. The opposite listener
  direction did not establish the expected path. No personal mesh was
  enrolled or reconfigured.
- 2027-01-01. The [trusted reviewer](../../../host/ports/mere-resident/src/resident_reservoir/copies/native.rs)
  now asks the connected owner for the saved version and optional material.
  Each approval binds the destination, owner connection and selection.
  Recheck the two routes, home policies, search invitations and whole-session
  readers during the call. Prior confirmations live outside the graph.
  A later link-only review can use an independently confirmed destination
  without making a second copy. Sealed notes supply no endpoint by title.
  The [admission test](../../../host/ports/mere-resident/src/resident_reservoir/live/import_tests.rs)
  checks that a second admitted instance cannot answer or authorize
  another instance’s job. The [facts tests](../../../host/ports/mere-resident/src/resident_reservoir/copies/native/builtin/tests.rs)
  keep namesakes separate and require explicit subject choice.
- 2027-01-01. The [project import test](../../../host/ports/mere-resident/src/sync/project_import_tests.rs)
  exercises the actual recovery fixture and trusted review. It checks the
  pinned dependency, opt-in staged, disk and unsaved material, refusal of
  unread paths, repeat recognition and byte-identical checkouts across
  the import. The test exposed a missing media route on a device-only
  destination. [Local media](../../../host/ports/mere-resident/src/resident_mere/local_media.rs)
  now uses the same owner protocol, with sealed storage scoped to the
  Mere and vault, and verifies length and content on read. It can reopen
  bodies without enrolling the device. At this checkpoint the carry
  path still left such histories local. D43 resolves the transfer rule.
- 2027-01-02. [Validated media slots](../../../host/ports/mere-resident/src/sync/domain_graph/references.rs)
  name the files in practice, recorder, listening, conversation, campaign
  and private project records. Verify files before writing the history.
  [The transfer](../../../host/ports/mere-resident/src/resident_mere/causal_endpoint/promotion.rs)
  seals the bytes again under the destination domain. It does not rewrite
  a project revision, campaign, journal or item. A protected edit binds
  the original reference to the mesh locator; check the writer, scope,
  record slot, length and content. Rebuild this index from accepted
  operations after restart. A matching file on disk alone proves nothing.
  [The paired-resident check](../../../host/ports/mere-resident/src/sync/domain_transfer_tests.rs)
  covers damaged media, owner status, identity, refusing unrelated files
  and altered addresses, and a second resident opening the cached bytes
  after restart.

- 2027-01-02. The [physical check](../../../host/scripts/personal_meres_fleet.py)
  passed twice between Y-PC (Linux) and O-PC (Windows), once with each
  device holding the original. Each run used a fresh disposable persona
  and a direct keyed LAN connection initiated by O-PC. The receiving resident
  reported a remote file, fetched and verified the 310,000-byte synthetic
  body from the other device, refused an altered address and reopened the
  cached body after both residents restarted. The private target stayed
  restricted. A return edit, link withdrawal, narrower policy after offline
  changes and revocation all crossed the devices. The controller carried
  enrollment and barriers, not the file. This uses a test validator for the
  music slot. It does not qualify every application. The reverse dial
  and both directions between O-PC and Z-PC did not complete keying.
- 2027-01-02. When a reader opened the new Mere before the history
  arrived, the next edit could keep the reader’s empty session and
  retire the original by UUID order. The
  [session list](../../../host/ports/mere-resident/src/resident_mere/causal_endpoint/history.rs)
  now omits the untouched automatic starter of an additional Mere
  while a live authored session exists. An edited starter, deliberate
  sessions and the underlying history are preserved. Both physical
  reruns checked the exact store, session and node after restart. A
  [regression test](../../../host/ports/mere-resident/src/sync/domain_home_tests.rs)
  forces the extra mint irrespective of arrival order. A reader overtaken
  during a graph download can ask for one new authorized snapshot and
  discard the stale download. This never repeats an edit.

- 2027-01-02. Added session-specific review and confirmation to the native
  owner mailbox. A new history needs its own review and names its actual
  session only after installation.
