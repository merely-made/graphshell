# Document parts in Map and Co-op

**Status (2026-12-24):** plan. D1–D12 ruled. The proposed contracts and
acceptance tests below describe work to build.

**What a person can do.** Expand a document where it sits in Map, open any
part it exposes, and expand again. Select across documents. Link a passage to
a figure in another document, read either in context, and collapse both
parents without losing the relationship. A collaborator looking at a different
arrangement can point to the same passage. This has to work with the source
application absent for a deposited selection.

| Gesture | What changes | What others see |
| --- | --- | --- |
| Expand, select or rearrange | This view of the document | Nothing until a shared arrangement is applied |
| Link, tag or annotate a part | An association to an exact target; the content can remain unkept | The association if made in a shared collection on a disclosed target |
| Pull out of a bounded document, or choose Clip | A private clip with a return reference, grouped in a set for multiple selections | Nothing until contribution is confirmed |
| Confirm a contribution | An admitted live view or a deposited selection | Only what the preview disclosed to that audience |
| Point | A temporary indication on an already shared target | A pointer resolved in each recipient's layout; following is optional |

## Decisions

- **D1. Document parts across formats, including Co-op (Mark, 2026-12-24).**
  “expand a page in the map into its constituent elements and interact with
  those in much the same way we interact with pages, including in co-op?”
  “i want the capability to be general to documents, not just web pages.”
  Outcome: new. The shared contract belongs to Graphshell. A web page is
  one source of parts. Turnstone exercises the contract alongside a host
  without browser services.

  Links: area The stack · draws on pane-workspace D3, command-surfaces D10 · plans document-parts P1 · summary Expand and act on document parts across formats in Map and invited Co-op.

- **D2. Common roles and native detail (Mark, 2026-12-24).** “Common roles plus native detail (Recommended). Search for a figure or passage across formats, and still inspect a PDF region, DOM element, or cell on its own terms.”
  Outcome: refines D1. Readers publish native kinds and the roles they
  can support. A part may play several roles. Preserve unknown kinds and
  distinguish declared roles from inferred ones.

  Links: area The stack · amends document-parts D1 · plans document-parts P1 · summary Query across formats by common roles without flattening native parts.

- **D3. Pulling out is clipping (Mark, 2026-12-24).** “i would say the pulling out is the clipping. you presumably would be able to clip by element, screencap/crop, or highlight. it should leave a reference, but be considered associated resource data from where it came from, no?”
  Outcome: refines D1. Keep the material and associate the clip with its
  source resource, edition and selection. It has its own identity and can
  be found from its source independently of where it is placed. Highlight
  here means clipping a selected range, not a transient change of emphasis.

  Links: area The stack · amends document-parts D1 · plans document-parts P3 · summary Pulling out an element, screenshot, crop or highlight makes a retained clip linked to its source.

- **D4. Fixed and following references (Mark, 2026-12-24).** “Offer fixed and following references (Recommended). Follow a native identity when available, flag uncertain matches for review, and keep quotations fixed.”
  Outcome: refines D3. A following reference can show current source
  content beside the capture. It cannot change which edition was quoted.

  Links: area The stack · amends document-parts D3 · plans document-parts P3 · summary Follow a stable native identity separately from fixed quotations and review uncertain matches.

- **D5. Contributions to one shared collection (Mark, 2026-12-24).** “A shared collection with contributions from every permitted participant (Recommended). Each can bring selected parts; the session owner governs the shared graph.”
  Outcome: refines D1. Participants control what they contribute. The
  collection owner admits graph edits. Source authorship stays distinct
  from selection, contribution and annotation authorship.

  Links: area The stack · amends document-parts D1 · plans document-parts P4 · summary Every permitted participant can bring parts from their own documents into an owner-governed collection.

- **D6. One term: set (Mark, 2026-12-24).** “i suppose a compound clip is a set, such that you could group already clipped content into a set too. we only need one term for 'em. but 1's good”
  Option 1 grouped the selections by source edition. Outcome: refines D3.
  One pull makes one clip per edition, with individually addressable
  selections. Show the selections together as a set. Existing clips can
  be grouped the same way. Membership is separate from ownership.

  Links: area The stack · amends document-parts D3 · plans document-parts P3 · summary Use sets for multiple selections and existing clips, retaining one capture per source edition.

- **D7. Visual evidence (Mark, 2026-12-24).** “Original-resolution pixels plus private links to corresponding parts where known (Recommended). Share pixels by default; add text or structure explicitly.”
  Outcome: refines D3. Preserve the captured pixels at their original
  resolution. Their targets can be incomplete or unavailable.

  Links: area The stack · amends document-parts D3 · plans document-parts P3 · summary Keep original pixels and private part links; disclose text or structure only by choice.

- **D8. Preview before contributing (Mark, 2026-12-24).** “Show a contribution preview at the shared destination (Recommended). Confirm the selected material, source credit and audience; on cancellation keep the clip private.”
  Outcome: refines D3 and D5. A drop completes the private clip. Publishing
  requires confirmation of what will travel and who will receive it.

  Links: area The stack · amends document-parts D3, document-parts D5 · plans document-parts P4 · summary Preview material, credit and audience; cancelling a contribution keeps the private clip.

- **D9. Availability per contribution (Mark, 2026-12-24).** “Offer both per contribution (Recommended). Distinguish a live view from a deposited copy, with visible retention and export terms.”
  Outcome: refines D5. A deposit is an approved selection in the collection's
  custody. A live contribution remains dependent on an available provider.

  Links: area The stack · amends document-parts D5 · plans document-parts P4 · summary Offer a live view or a deposited selection with explicit retention and export terms.

- **D10. Both Map presentations (Mark, 2026-12-24).** “3, in the manner that we should support both emblems and favicons, or nodes and snapshot cards as nodes, or snapshot cards as context cards for nodes and other context cards... flexibility is good! 3”
  Option 3 offered a bounded area or mixed-in parts per view, with explicit
  Clip in mixed mode. Outcome: refines D1 and applies primitive-representations
  D12–D13. How parts are placed and how each is drawn are independent.

  Links: area The stack · draws on primitive-representations D12, primitive-representations D13 · amends document-parts D1 · plans document-parts P2 · summary Allow bounded and mixed expansions per view, independently of node and context card presentation.

- **D11. An association need not keep a copy (Mark, 2026-12-24).** “Record the association to the exact part (Recommended). Keep or pulling out additionally saves its contents; show when only a reference remains.”
  Outcome: refines D3. A link, tag or annotation can outlive the readable
  material. Identify this as a reference rather than claiming a kept copy.

  Links: area The stack · amends document-parts D3 · plans document-parts P2 · summary Store exact part references on association and retain material on Keep or pull-out.

- **D12. Point and follow (Mark, 2026-12-24).** “Share deliberate pointing and optional following (Recommended). Ordinary selections stay private; Point identifies the part across layouts.”
  Outcome: refines D5. Transmit the disclosed target of a deliberate Point;
  a participant decides whether to follow.

  Links: area The stack · amends document-parts D5 · plans document-parts P5 · summary Keep selections private and share deliberate points across layouts with optional following.

## Existing contracts that carry over

- [Pane workspace W2–W5](2026-12-19_pane_workspace_plan.md#w2-sources-arrangements-and-independent-views)
  separates the source, arrangement and view. A member can be shown twice.
  [Command surfaces C1a](2026-12-14_command_surfaces_plan.md#c1a-readings-and-context-bindings)
  separates the command, subject and destination. An old offer cannot be
  replayed against a replacement pane or source.
- [Primitive representations D12–D13](2026-11-14_primitive_representations_plan.md#decisions)
  let a card represent a node or supply context beside it. Context can
  itself be a scene. D10 applies that choice to document parts.
- `mere/design_docs/2026-08-12_family_composition_thesis_brief.md` §8 and
  CP1–CP4: a selector alone does not make a clip. A retained selection can
  have private backing. Sharing it discloses only the approved selection
  and dependencies. A supported source edit queued while disconnected
  requires review on return. The selection and the native document retain
  their own owners.
- `mere/design_docs/mere_docs/implementation_strategy/2026-12-12_document_checkpoints_plan.md`
  governs working copies, saved baselines, historical evidence and exports.
  Reuse those editions. A graph revision identifies graph state; it cannot
  substitute for a particular document revision.
- `turnstone/design_docs/2026-12-01_graphshell_synthesis_plan.md` D59, D69,
  D74, D93–D97: use the session subgraph index for authored memberships. Keep
  and Insert are independent uses of one selection. Preserve current reader,
  Map selection and camera separately. A focus change never reveals a target
  by itself.
- The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
  governs admission, resources, notices, resume and mounts. A view grants
  neither source transfer nor execution. Personal device sync is distinct
  from an invitation.

## Proposed contract

A **part** is something a reader can identify within a particular edition.
A **selection** can name several parts, part of one, or a range cutting
across them. An **appearance** is where a view shows the subject. A **clip**
is retained material with its own identity and source association. A **set**
collects selected parts or clips. A document can itself occur as a part of
another document.

| Record | Required meaning |
| --- | --- |
| Edition | Source owner and resource, exact revision or capture, representation (supplied, observed, working or saved), interpretation profile and version. A live-only handle expires with its generation. |
| Part | Edition, owner-issued local key, native kind, common roles and their evidence, available readings, optional label and native identity across revisions. Key uniqueness is within that edition and profile. |
| Relationship | Typed endpoints, direction, origin and evidence. Containment carries sibling order. Inclusion names the source and its occurrence. References, provenance, layout, observation and user assertions remain distinct. |
| Selector | Versioned scheme, representation and units, ordered spans or regions, contextual evidence and coverage. Preserve native selectors through round trips. |
| Target | Whole resource, part, or composite selection. A saved reference records the binding rule and last exact resolution. A quote names fixed evidence even when that evidence is unavailable. |
| Set | Set ID, member references to clips or parts within clips, and optional authored order. Preserve source order separately. Moving or ungrouping a member does not change its capture. |
| Appearance | View, occurrence path and target; arrangement, visibility, expansion and any pin. Two placements can cite one part. Device coordinates and temporary hit keys never identify the subject. |

A reader advertises which readings, selectors and actions it can supply.
The host asks for roots, children or relations under a specified edition,
reading and continuation. Each answer identifies its revision, ordered
members, edges, coverage and continuation or end. Resolve a saved target
to exact, changed candidate, ambiguous, missing, unavailable or refused.
A stale reply cannot fill a new expansion. Allow search over parts that are
not drawn and report the portion searched. Keep the cache rebuildable.

Keep content order, native structure, physical layout, referenced resources,
semantic links and observed activity independently selectable. A source
layout is one arrangement. Store its coordinate space, viewport or page,
and mapping to parts. A part can have zero or many visible fragments and
a generated fragment may have no source part. Preserve that distinction
when a person rearranges the view or the reader reflows.

**Role mapping.** Publish common roles such as passage, heading, figure,
caption, table, cell, reference and media segment together with the
reader's qualified kind and evidence. An image is not necessarily a figure.
A page rectangle is not proof of a caption. A query for figures can cross
formats; Inspect can still show the precise native object, page and region.
Keep the mapping version with saved results. Include unclassified parts in
the structure reading. A partial search says which readings were available.

**Host binding.** Use the existing selection source and target kind/ID to
resolve a whole resource, part or range through the admitted provider.
Keep rich descriptors with that owner. Keep a separate occurrence key for
painting and picking. Resolve action offers anew at dispatch against the
source, edition, destination and binding generation. Persist neither an
array index into an offer nor a live document handle. A new reader must
be able to add a native selector and mapped roles without adding format
branches to Cartography, Roster or the Co-op carrier.

## Phases and done-conditions

These are feature boundaries. P1 supplies the common target used by P2–P5;
P6 checks their combined behavior.

### P1. Readers publish meaningful parts

Graphshell's contract root describes readings, selection and offers without a
dependency on an application, the browser engine or Mere. The host workspace
binds the graph and routes commands. Inker and the owning readers translate
their own data. Keep the native representation authoritative. Require each
registered reader to declare what it can expose, including unavailable
capabilities and any partial coverage.

| Reader family | Parts and selectors the contract has to express | Negative control or edge case |
| --- | --- | --- |
| Text, Markdown, Djot, Knot, Gemini, menus and feeds | Blocks, inline spans, nested lists, entries, embeds, source ranges, fragment and native authoring IDs | Included section twice, nested quote, edited heading, identical link text in different entries |
| Web and structured markup | Supplied and observed trees, Fleece blocks, attributes, tables, figures, links, media, boxes, resource references and observed requests | Script-mutated content, missing frame access, synthetic block, hidden control, one element split across lines |
| Paginated and fixed-layout documents, including PDF | Document, page, reading order where known, text runs, figures and page-space regions | Rotated crop, scan with no text layer, conflicting reading orders |
| Tables, workbooks and structured records | Sheet or collection, keys, rows, columns, cells, ranges, values, references and formulas where supplied | Reordered rows, merged cells, hidden sheet, formula with unavailable inputs |
| Images, diagrams, audio and video | Layers or objects where supplied, spatial regions, tracks, channels, intervals and annotations with explicit coordinate system or timebase | Crop, variable frame timing, transcript drift, note shared without its recording |
| Source code, compound and graph-native documents | Symbols, sections, members, named relations, attachments, inclusions and embedded documents | Same source included twice, cycles, opaque or missing child reader |

**Done when:** each family has a real producer and a round-trip test with
native selections. Check every registered reader against its advertised
abilities. A missing reader gives an identifiable whole document and an
explicit limitation, not a fabricated tree or a passing family test.
Opening a static reading over supplied bytes makes zero additional network
requests and runs zero document code. Observe an already live document
separately. Never fetch an include, submit a form, evaluate a formula or
launch a player merely to expand it. A non-browser host can publish and
use parts through the same contract.

### P2. Expand in the same Map

Cartography and Incipit resolve each pick, keyboard action, accessibility
action and Roster selection to a subject and an occurrence. Extend the
existing selection, fold and arrangement paths. A projected part needs a
usable action target even before anyone keeps or links it. Do not create
visits, tabs, synced memberships or one persistent surface per parsed part.
A node bearing an authored nested graph is distinct from a reader exposing a
derived graph. Collapse is curation, not deletion.

| View choice | How expansion works | What counts as clipping |
| --- | --- | --- |
| Bounded | Keep the parent as the handle of an area with its own arrangement and local coordinates. Links may cross the boundary. | Drop a part outside that area onto an accepting destination, or use Clip. Show the drop result before release. |
| Mixed | Place parts among other Map items. Trace them back to their source even when unrelated items sit between siblings. | Use explicit Clip. An ordinary move is arrangement, however far the part moves. |

Both views address the same subjects. Changing presentation preserves
links, captures and native order. Separately choose the mark: emblem,
favicon when available, snapshot card as the node, or a card beside a node
or another context card. Keep the card's subject distinct from the thing
it accompanies. A preview is not a retained capture. Opening context must
not recurse automatically.

- Expand in place, recursively. Let the user choose readings, detail,
  filters and arrangement. Recreate the source arrangement when geometry
  is available. Offer outline, table and spatial views over the same IDs.
  Label reduced coverage. Bound traversal by requested scope, available
  memory, depth and work; leave a resumable boundary. Stop cycles on the
  current path while allowing a second occurrence under another parent.
- Select a range in Read and reveal the same target in Map, or the reverse.
  Reveal is an action. Keep keyboard focus, current document, camera and
  other people's selections independent. Inspect identifies the source,
  edition, role, native kind, evidence and granted actions.
- Move, pin, group, filter and arrange appearances. Keep a pulled-out clip
  visible after collapse. Summarize links crossing the collapsed boundary
  with counts and direction. Reopen onto the original endpoints. Count
  assertions once regardless of the number of appearances.
- Run Open, Copy, Follow link, Link, Tag, Annotate, Keep, Insert, Share and
  supported edits through the same offers as whole documents. Show which
  members of a mixed selection support an action before applying it.
  A link, tag or annotation on an unkept part stores its exact target
  without copying its contents. Show **Reference only** when the material
  has not been kept. Keep document order separate from Map positions.

**Done when:** show one document bounded and mixed simultaneously. Switch
between an emblem, favicon, snapshot node and two levels of context cards.
Check the target under the pointer and via keyboard after each change.
Moving in mixed mode produces zero clips; Clip and a bounded pull-out each
produce one for a single selection. Tag an unkept part, remove the source
and verify the tag still names an exact reference without a readable copy.
In one view, select nested parts and whole resources together, link
to another format, collapse either side, inspect the crossing links and
reopen. Verify selection and hit targets after zoom, reflow, duplicate
appearances, undo, keyboard navigation and restart. Expansion alone makes
zero content writes. A stale menu or retired occurrence cannot act on its
replacement.

### P3. Clip, cite and return to the source

Hosts distinguish moving an appearance from taking material out under D10.
Provide Clip without dragging as well. Cancelling before drop leaves the
source and collection untouched. Cancelling the subsequent Co-op preview
leaves the clip with its maker.

| Input | Capture and return target |
| --- | --- |
| Element or other native part | Exact edition, native key or structural selector, selected content and required dependencies. Expand the clip itself where its profile supports parts. |
| Highlight | Ordered ranges, units and normalization, exact selection and available context, including discontinuous and cross-block selections. Keep disjoint passages distinct from continuous quotation. |
| Screenshot or crop | Actual captured pixels, page or frame, coordinate space, transform, bounds and scale at that observation. Distinguish original from thumbnail. A crop cannot be recreated by rendering a newer edition. |

For multiple selections, partition by source edition, not URL. Two passages
from edition A and a figure from B yield two retained clips and a set.
The passages can be addressed separately within A. Adding an older clip
changes membership only. The same material can belong to several sets.
Keep explicit selection order even when it interleaves editions. Point
out failed captures by member; never report the whole set as retained if
some members failed.

For a crop, preserve the original-resolution result before generating a
thumbnail. Intersect the capture with available part geometry and keep the
correspondence private. A partial overlap is not a selection of the whole
element. Export the cropped pixels by default, excluding underlying text,
structure, uncropped pixels and source image metadata. Separately approve
any additional disclosed material. Check partially obscured text, multiple
overlapping items, image-only input and a crop wider than 1,024 pixels.

Gather and the owning adapter assemble selected content. Eidetic holds the
clip and any permitted private backing. Mere records the clip resource and
attributed source association. Index in both directions: **Clips from here**
from the source, **Show in source** from the clip. The source resource is
the subject even if the tile navigates away. The same selection can feed a
note without making Insert mandatory. Reusing a clip creates another
appearance or citation. Taking a subclip deliberately creates lineage.

Check the originating generation at capture and again at attachment. Use a
request identity to avoid duplicating a clip on retry. Expose retention and
graph attachment failures separately. If retention succeeded and attachment
failed, retry the association against the intended graph only. A successful
reference alone is not a successful pull-out. Undo placement, unlink,
withdraw a contribution and delete retained material are distinct actions.

Make fixed and following bindings visible. Use a native identity only with
its owner's continuity guarantee. If the reader has only text, a path or a
position, present match evidence for review. Keep the prior target when
the passage moved ambiguously, split, vanished or became inaccessible.
Compare versions side by side. Reattaching a following reference never
rewrites a historical quote. Edits to an owned document go through its
native editor and version policy. Editing a copy preserves derivation.

**Done when:** pull out by all three methods, regroup already kept clips,
verify the original capture IDs and pixels, close the source, restart
offline and read the kept material. Find it from the source again, including
after navigation and a second appearance. Test an identical repeated quote,
non-ASCII ranges in different units, mixed sources, crop at non-unit scale,
stale capture, unavailable bytes, failed graph write and replay. Change the
document and check both following and fixed references.

### P4. Contribute to an invited collection

Evolve Graphshell's Co-op owner, guest and Turnstone's invited view together.
Negotiate support for parts and actions. Keep a document expansion a bounded
reading rather than sending one Add per element. Serve only admitted
presentation resources. An explicit selected-copy transfer uses the clip
owner's export and import contract separately from the view. A legacy peer
can use supported whole-document actions; refuse an unsupported part action
rather than applying it to the containing document.

- Replace the single invitation slot with participant-specific grants,
  expiry and revocation. Distinguish reading, pointing, contributing,
  annotating, arranging, editing, retaining and exporting. Access to the
  collection never implies access to a contributor's private document.
- Identify each contribution by collection, contributor, contribution ID,
  disclosed target and edition, permitted readings, credit, availability
  and terms. Map a private source to a disclosed ID. Check labels, thumbnails,
  links, surrounding text, embedded resources, local paths and locator data
  for unintended disclosure. Redact hidden endpoints and counts. Refuse
  dependencies outside the approved set. Preview what others can see.
  A point, link or annotation cannot extend the disclosed set. To reach
  a private endpoint, contribute that part separately.
- Route commands to the session owner with participant, request ID,
  collection, observed epoch and revision, target edition and operation.
  Revalidate the grant and target before applying the edit. Attribute each
  accepted change. A retry returns the prior outcome; a competing change
  gets a visible conflict and refresh. Source edits require a separate
  offer from the source owner. Derive the actor from the admitted session,
  never from a name in the command.
- Publish reading changes through notices and resume. Serve large permitted
  resources in bounded chunks, checking access again on each request.
  Invalidate retired offers and apply cache policy on loss of access.
  Withdrawal can end future access; it cannot recall an exported copy.

**Contribution transaction.** A drop on the shared destination first
completes local retention. Preview the actual selection or set members,
approved dependencies, credit, audience, live or deposited mode, retention
and export terms. Bind confirmation to that inventory, audience and graph
revision. Recheck at commit. A changed audience, stale revision or changed
material requires a fresh preview. Cancellation creates zero shared
records, bytes or notices. A refused contribution leaves the local clip
usable. Do not include excluded set members in the shared membership list.

| Choice | What the collection gets | When the contributor is offline |
| --- | --- | --- |
| Live view | A scoped reference and the right to request the disclosed reading. Cache only as permitted. | Keep the discussion. Identify the material as unavailable or show a permitted cached observation with its age. |
| Deposited copy | A verified package of approved parts and dependencies with attribution. Acknowledge deposit only after durable acceptance. | Reopen the selection from collection custody without the contributor, original application or a request to the source. |

Changing a live view to a deposit is another disclosure. A guest's right
to export remains separate. A later source edit cannot change a deposit.

**Done when:** an owner and two independently invited participants contribute
from different formats. One participant has no access to the other's original.
Test read-only access, a stale edit, duplicate delivery, capability mismatch,
revocation during a transfer, offline reopening and independent removal of
one guest. Inspect the actual disclosed inventory and received resources:
a planted private sibling, control value and private backing must be absent.
Cancel before confirmation and verify the private clip is still present.
Change the audience mid-preview and verify zero publication.
Check the expected outcome when a contributor leaves for each supported
contribution mode.

### P5. Work together without forcing a common view

Share links, annotations, tags, groups and explicitly applied arrangements
on the collection. Keep individual expansion, navigation and camera local.
Only Point broadcasts attention. Send the participant, scoped target,
edition, optional range, spatial region or interval, and expiry. Use
document coordinates or time units rather than screen coordinates. Do not
send a live selection stream or persist points as graph edits. Resolve the
point in another layout, mark a collapsed ancestor when needed, and offer
Reveal or Follow. Follow tracks the person's deliberate points, not their
private navigation. A person who stops following keeps control of their
view. Expire presence on disconnect. Never broadcast private selections or
excerpts to fill gaps in another participant's access.

**Done when:** selecting, hovering, copying and moving the camera emit zero
presence events. A reader points at a paragraph; another participant identifies
it in an outline and a third sees the collapsed document. Reflow the source,
follow and stop, move to another edition, revoke one participant and reconnect.
Verify independent cameras and selections, visible attribution, undo of a
shared edit without erasing someone else's annotation, and absence of stale
presence after restart. Resuming the collection must not replay a source edit.

### P6. Integration and scale

Run the same scenarios with local, resident and invited sources on native
and browser hosts. Use real document producers, an independent non-browser
consumer and distinct peer identities. Check both UI behavior and the
underlying records, including zero unintended fetches, writes and disclosures.
Exercise text-to-region, cell-to-passage and time-to-figure links, with
one end unavailable and with the original producer stopped.

Retain the existing [large Map gates](2026-12-23_large_maps_plan.md#done-conditions)
and the gates in `turnstone/design_docs/2026-12-23_large_graphs_plan.md`.
Measure available, projected, retained and disclosed counts separately. Compare
a deeply nested document, a wide table and many repeated inclusions at
10,000 and 100,000 available parts, then vary how many are visible. Record
cold expansion, frame time, input latency, retained memory, bytes served,
cancellation and collapse. Expose work and memory settings. Discard late
results after switching editions. Compare incremental results with a
fresh read after every kind of edit.

**Done when:** existing Map budgets still hold, a collapsed document does
not allocate a Map item or grant per part, and paging, cancellation and
reopening preserve identity and ordering. The same cross-format selection
must survive the full trip from source to Map, clip, contribution, guest
annotation and return to the exact source. Record native, browser, same-host
and physical-peer evidence separately.

## Findings

Source inspection, 2026-12-24:

- [Chirograph selection](../../../crates/chirograph/src/selections.rs#L4)
  has a source and targets with kind and ID. [Canvas](../../../host/crates/canvas/cartography/src/canvas.rs#L344)
  tracks selected node keys. [FoldProjection](../../../host/crates/canvas/cartography/src/canvas/fold_projection.rs#L70)
  already counts internal and crossing relations for existing nodes. The
  missing link is a resolvable part target in those interactions.
- [Co-op](../../../host/crates/graphshell/graphshell-host/src/coop/mod.rs#L189)
  permits one active guest per graph. Its [edit contract](../../../host/crates/graphshell/graphshell-host/src/coop/mod.rs#L456)
  knows Add and Rename. Add refuses at 256 nodes. This is an edit limit,
  not a limit on reading a document. `turnstone/src/graph_coop/worker.rs`
  builds the guest's records and address cards in `guest_reading`.
- `inker/crates/inker/inker/src/document.rs` has 15 Block variants,
  including tables, feed entries and nested quotes. Its navigation and
  block provenance use indices. Those indices alone do not survive edits.
  `genet/components/shared/layout-dom/lib.rs` exposes tree traversal.
  `genet/components/buckram/src/box_tree.rs` maps nodes to multiple boxes.
  `genet/components/fleece/src/lib.rs` extracts anchored blocks.
  `turnstone/src/swatch_pane/neighborhood.rs` already distinguishes the
  observed representation from the source response for a passage.
- `eidetic/crates/eidetic-core/src/clip_profile.rs` distinguishes parts,
  anchors, one clip source and private backing. In
  `inker/crates/gather/src/portable_clip.rs`, selected export follows
  dependencies; validation rejects parts carrying a schema today. Do not
  assume arbitrary native payloads round-trip. Gather's
  `inker/crates/gather/src/clip/visual.rs` bounds the crop at 1,024 pixels on a
  side. A thumbnail alone cannot pass an original-resolution test.

## Progress

- 2026-12-24: recorded the scope, eleven design answers, owner boundaries
  and proposed tests. Implementation is open.
