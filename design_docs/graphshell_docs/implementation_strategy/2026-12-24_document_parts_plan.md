# Document parts in Map and Co-op

**Status (2026-12-27):** D1–D31 ruled. [Implementation handoff](#implementation-handoff)
in progress. See Progress for verified behavior. Acceptance criteria are
not claims of shipped behavior.

**What a person can do.** Expand a document where it sits in Map, open any
part it exposes, and expand again. Select across documents. Link a passage to
a figure in another document, read either in context, and collapse both
parents without losing the relationship. A collaborator looking at a different
arrangement can point to the same passage. This has to work with the source
application absent for a deposited selection.

| Gesture | What changes | What others see |
| --- | --- | --- |
| Expand, select or rearrange | This view of the document | Nothing until a shared arrangement is applied |
| Link, tag or annotate a part | Target the part by default or choose **This use** for one inclusion; the content can remain unkept | The association if made in a shared collection on a disclosed target |
| Pull out of a bounded document, or choose Clip | A private clip with a return reference, grouped in a set for multiple selections | Nothing until contribution is confirmed |
| Confirm a contribution | An admitted live view or a deposited selection | The reviewed version for the approved audience. A later invitation alone reveals nothing from it. |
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

Mark, 2026-12-26: “yeah, let's go with your recommendations on all four.”
The accepted answers to questions 12–15 follow in order.

- **D13. Part or this use (Mark, 2026-12-26).** “Offer both (Recommended). Target the underlying part by default, with “this use” for a particular inclusion in a document. Moving a Map card changes neither.”
  Outcome: refines D11. A use belongs to the containing document. A view
  can show the same use twice without creating another link target.

  Links: area The stack · amends document-parts D11 · plans document-parts P2 · summary Target the part by default or one inclusion explicitly, independently of Map placement.

- **D14. Readable deposits (Mark, 2026-12-26).** “A readable, addressable selection (Recommended). Include approved content, part IDs, order and links so guests can expand, point and annotate offline. Native editing still needs its reader.”
  Outcome: refines D9. A deposit carries its own readable structure within
  the approved selection. A pixels-only crop is itself addressable. It
  does not grant the text or structure behind those pixels.

  Links: area The stack · draws on document-parts D2, document-parts D7 · amends document-parts D9 · plans document-parts P4 · summary Guests can use approved parts offline without the source reader; native edits still require it.

- **D15. Live delivery, reviewed revisions (Mark, 2026-12-26).** “Share the reviewed version until the contributor approves an update (Recommended). Live means served by the contributor. Show that a newer version is available.”
  Outcome: refines D4, D8 and D9. Following a changing source privately
  never refreshes a contribution. Review each replacement before serving it.

  Links: area The stack · amends document-parts D4, document-parts D8, document-parts D9 · plans document-parts P4 · summary Live delivery serves the approved revision until the contributor reviews and approves an update.

- **D16. Later guests (Mark, 2026-12-26).** “Contributor approval plus collection admission (Recommended). The owner invites the guest; the contributor approves access to their earlier material, individually or in a batch.”
  Outcome: refines D5 and D8. Require both decisions for prior material
  in either mode. A batch enumerates the approved contributions and
  guests. It grants neither future revisions nor another person's work.

  Links: area The stack · draws on mere:document-checkpoints D14 · amends document-parts D5, document-parts D8 · plans document-parts P4 · summary Collection admission and each contributor's approval are both required for later access to earlier contributions.

- **D17. Invitation migration (Mark, 2026-12-26).** “Preserve old grants; opt into the six new permissions per person (Recommended). Existing guests gain nothing automatically. Only Editors may contribute, annotate or arrange.”
  Outcome: refines D5. Keep the signed Reader or Editor ceiling. Treat
  every absent permission as off, including on reopening a saved guest.

  Links: area The stack · amends document-parts D5 · plans document-parts P4 · summary Preserve existing invite rights and grant six additional permissions explicitly per participant.

- **D18. Reader rights (Mark, 2026-12-26).** “Yes, by explicit permission (Recommended). Permit Point, Retain and Export independently for Readers; both the owner’s grant and the contributor’s terms must allow the action.”
  Outcome: refines D9 and D17. Collection custody is separate from
  permission to retain or export a copy.

  Links: area The stack · amends document-parts D9, document-parts D17 · plans document-parts P4 · summary Allow Readers to point, retain and export only by independent grant within contributor terms.

- **D19. Browser participation (Mark, 2026-12-26).** “1 + 2 as a throwaway identity, not a deliberately retained identity?”
  Outcome: refines D17. A browser can act through its admitted resident
  within that session's scope, or join as an independent temporary guest.
  Separate invitations, grants, approvals and attribution apply. Switching
  cannot transfer an earlier guest's permissions or contributions.

  Links: area The stack · amends document-parts D17 · plans document-parts P4 · summary Offer scoped resident participation and independently admitted temporary browser guests.

- **D20. Guest lifetime (Mark, 2026-12-26).** “offer 2 with a persistent storage request on open, default to 1 if rejected?”
  Outcome: refines D19. Offer continuity across reloads at guest open.
  Request persistence only on acceptance. Use tab session storage for
  temporary credentials when approved and available. Rejection or failure
  leaves an in-memory guest. Identify the active lifetime and allow explicit
  forgetting. Storage permission is not collection admission.

  Links: area The stack · amends document-parts D19 · plans document-parts P4 · summary Offer temporary guest continuity through reloads with a storage request and memory-only fallback.

- **D21. Temporary deposits (Mark, 2026-12-26).** “Allow deposits with a warning (Recommended). Keep earlier attribution and freeze each approved audience when the identity ends. Live delivery stops.”
  Outcome: refines D9, D16 and D19. Losing the temporary identity ends its
  ability to approve revisions or new recipients. The owner may still narrow
  access. A deposit does not become a live contribution or an owner grant.

  Links: area The stack · amends document-parts D9, document-parts D16, document-parts D19 · plans document-parts P4 · summary Warn that temporary deposits retain attribution and cannot gain recipients once their contributor identity ends.

- **D22. Map keyboard shortcut (Mark, 2026-12-26).** “yeah, P on both and F4 as a native alias.”
  Outcome: refines D10. In Map, P opens parts for the focused document on
  native and browser hosts. F4 stays an alias on native. Text entry and
  modified application shortcuts retain their normal behavior.

  Links: area The stack · amends document-parts D10 · plans document-parts P2 · summary Use P for document parts on both Maps and keep F4 as a native alias.

- **D23. Insert in a browser (Mark, 2026-12-26).** “Offer both a private editable note in the current personal graph and insertion through an available authorized native editor. Keep exact citations in either case. (Recommended)”
  Outcome: refines D3 and D11. Insert chooses an editing destination.
  Record the quoted edition and extent separately from editable prose.
  A Co-op grant does not authorize a resident editor or publish the note.

  Links: area The stack · amends document-parts D3, document-parts D11 · plans document-parts P3 · summary Insert exact citations in an editable private graph note or through an authorized native editor.

- **D24. Video clips (Mark, 2026-12-26).** “Use available platform codecs: installed FFmpeg on desktop, browser media codecs in the tab. Show availability per file and refuse an unsafe or unsupported cut. (Recommended)”
  Outcome: refines D3 and D7. Keep the selected track and time interval.
  Reject a cut that would disclose any other material. Codec availability
  does not authorize a network fetch or delegation to another device.

  Links: area The stack · amends document-parts D3, document-parts D7 · plans document-parts P3 · summary Use installed platform codecs for safe video selections with per-file availability.

- **D25. One-use local editor pairing (Mark, 2026-12-26).** “One-use local pairing (Recommended). An open Knot note offers a short-lived invitation. Review the quote and destination in Turnstone before insertion. Both apps must be on the same machine.”
  Outcome: refines D23. The invitation names one editor admission. Decline,
  expiry, use or a change of destination ends it. Never derive editor
  authority from an invitation to a shared collection.

  Links: area The stack · amends document-parts D23 · plans document-parts P3 · summary Review one locally paired insertion against the open native note.

Mark, 2026-12-27: “yeah, let's go with your recommendations on both.”
The two accepted recommendations from the handoff follow in order.

- **D26. Exact original address in Knot (Mark, 2026-12-27).** “I recommend preserving the complete original part address in a versioned citation URI.”
  Outcome: refines D23 and D25. Use the existing V2 evidence URI. Preserve
  edition, part, inclusion path and original selectors separately from
  positions in the retained quote. Refuse an address over 8 KiB rather
  than abbreviating it or dropping any part of the target.

  Links: area The stack · amends document-parts D23, document-parts D25 · plans document-parts P3 · summary Reopen exact source targets from versioned Knot evidence URIs.

- **D27. Detached private records (Mark, 2026-12-27).** “I recommend extending Graphshell’s journal to preserve detached references independently of their source pages.”
  Outcome: refines D11 and D14. Journal private associations and the
  origins of retained guest selections in the personal graph. Removing
  a source page must neither remove its references nor retain its text.
  Reopening a private origin confers no permission to publish a draft.

  Links: area The stack · amends document-parts D11, document-parts D14 · plans document-parts P2, document-parts P4 · summary Journal private references and retained guest origins independently of surface membership.

- **D28. Exact selection in Read (Mark, 2026-12-27).** “Reveal natively where possible, otherwise show the exact selection in a labeled Read view with a return to Map. Don’t start playback or fetch missing bytes.”
  Outcome: refines D2. Distinguish showing a selection in isolation
  from a native reveal in context. When bytes are unavailable keep the
  address and report the limitation. The return names the same edition,
  occurrence and extent.

  Links: area The stack · amends document-parts D2 · plans document-parts P2 · summary Prefer native reveal and otherwise give the exact selection its own labeled Read view.

- **D29. Paint the actual selection (Mark, 2026-12-27).** “Fix the three paints in Genet, add the regression test and refresh native and browser resolutions.”
  Outcome: applies D28. Use premultiplied color at the shared scene
  boundary and check the rendered selection in the browser in addition
  to the reported address.

  Links: area The stack · draws on document-parts D28 · plans document-parts P2 · summary Verify visible text selection on both updated Genet consumers.

- **D30. Adaptive Map detail (Mark, 2026-12-27).** “Also offer adaptive detail. Let users trade distant icons for simpler marks on crowded Maps, while keeping each target selectable and preserving full detail for focus.”
  Outcome: refines D10. Adapt what is drawn, not the set of addresses,
  the chosen presentation, the graph, or what another person sees.
  Preserve each pick target and the focused representation. Measure
  full and adaptive detail separately against the same Map budgets.

  Links: area The stack · amends document-parts D10 · plans document-parts P6 · summary Offer simpler distant marks on crowded Maps while retaining full detail at focus.

- **D31. Detail per Map (Mark, 2026-12-27).** “Per Map, with a saved default (Recommended). Add the default alongside GPU Map in Pandect and a browser-local preference; each view can override it without changing another person’s Map.”
  Outcome: refines D30. A view can return to the default. The setting
  belongs to the local application, not a contribution, arrangement
  or Point. Old preferences retain their existing level of detail.

  Links: area The stack · amends document-parts D30 · plans document-parts P6 · summary Store a private default and permit local overrides per Map.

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
  by itself. D101 and D104 withhold visits until a guest view needs them,
  then omit person and device. A clip or Point must not carry visit history.
  D122–D123 put page-keeping controls in Memory and kept-page search in a
  separate Omnibar lane. Keep these distinct from searching document parts.
- The [hosting contract](../technical_architecture/2026-12-06_hosting_contract.md)
  governs admission, resources, notices, resume and mounts. A view grants
  neither source transfer nor execution. Personal device sync is distinct
  from an invitation.

## Proposed contract

A **part** is something a reader can identify within a particular edition.
A **use** is one inclusion of that part in a document. An **appearance**
is where a view shows the subject. A **selection** can name several parts,
part of one, or a range cutting across them. A **clip** is retained material
with its own identity and source association. A **set** collects selected
parts or clips. A document can itself occur as a part of another document.

| Record | Required meaning |
| --- | --- |
| Edition | Source owner and resource, exact revision or capture, representation (supplied, observed, working or saved), interpretation profile and version. A live-only handle expires with its generation. |
| Part | Edition, owner-issued local key, native kind, common roles and their evidence, available readings, optional label and native identity across revisions. Key uniqueness is within that edition and profile. |
| Relationship | Typed endpoints, direction, origin and evidence. Containment carries sibling order. Inclusion names the source and its occurrence. References, provenance, layout, observation and user assertions remain distinct. |
| Selector | Versioned scheme, representation and units, ordered spans or regions, contextual evidence and coverage. Preserve native selectors through round trips. |
| Use | Containing edition, reader-issued inclusion key or path of inclusion edges, and included part. Nested uses distinguish the full path in the document, independently of the view. |
| Target | Whole resource, part (default), specific use, or composite selection. Bind each member separately. A saved reference records the binding rule and last exact resolution. A quote names fixed evidence even when that evidence is unavailable. |
| Set | Set ID, member references to clips or parts within clips, and optional authored order. Preserve source order separately. Moving or ungrouping a member does not change its capture. |
| Appearance | View, placement key and target; arrangement, visibility, expansion and any pin. Two placements can cite one part. Device coordinates and temporary hit keys never identify the subject. |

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
Keep rich descriptors with that owner. Keep a separate appearance key for
painting and picking. Never infer a document inclusion from a Map path.
If a use cannot be identified, explain why **This use** is unavailable.
An unresolved saved use stays unresolved rather than widening to the part.
Resolve action offers anew at dispatch against the source, edition,
destination and binding generation. Persist neither an array index into
an offer nor a live document handle. A new reader must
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
- For a reused part, show **Part** and **This use** at association time
  and name the scope in Inspect. Resolve the same target for links, tags,
  annotations, return references and Point. A pointing event can name
  a use only when that inclusion is disclosed.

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

Include the same figure twice and draw the second use in two views. A
part annotation appears at both uses. A **This use** annotation on the
second appears at both of its placements and never at the first use.
Move, fold, reflow and reopen. Remove the second inclusion in a new
edition: the fixed record still names it and a following reference cannot
silently attach to the first.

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

Preserve any **This use** qualifier in the clip's private return target.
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
  Migrate old invites with all six new rights off. Require an Editor for
  Contribute, Annotate and Arrange. For Point, Retain and Export test both
  roles, each right alone, and each direction of disagreement between
  contributor terms and collection grant. Deny on either refusal.
  Preserve joined-machine invitation checks. Distinguish the machine
  signing an invitation, the person admitted and the contributor who
  approves disclosure, even if one person fills several roles.
- Identify each contribution by collection, contributor, contribution ID,
  reviewed revision, disclosed target and edition, permitted readings,
  credit, availability and terms. Map a private source to a disclosed ID.
  Check labels, thumbnails, links, surrounding text, embedded resources,
  local paths and locator data for unintended disclosure. Redact hidden
  endpoints and counts. Refuse dependencies outside the approved set.
  Preview what others can see.
  A point, link or annotation cannot extend the disclosed set. To reach
  a private endpoint, contribute that part separately.
- Route commands to the session owner with participant, request ID,
  collection, observed epoch and revision, target edition and operation.
  Revalidate the grant and target before applying the edit. Attribute each
  accepted change. An authorized retry returns the prior outcome. Show
  conflicts and refresh. Source edits require a separate offer from the
  source owner. Derive the actor from the admitted session,
  never from a name in the command.
- Publish reading changes through notices and resume. Serve large permitted
  resources in bounded chunks, checking access again on each request.
  Invalidate retired offers and apply cache policy on loss of access.
  Withdrawal can end future access; it cannot recall an exported copy.

**Contribution transaction.** A drop on the shared destination first
completes local retention. Build the outward record from approved fields,
not by dropping payloads from a private record. Preview the actual selection
or set members, dependencies, metadata, credit, audience, delivery mode,
retention and export terms. Bind confirmation to that inventory, contribution
revision, audience, terms and graph revision. Recheck at commit. A changed
audience, stale revision or changed material requires a fresh preview.
Cancellation creates zero shared records, bytes or notices. A refusal
leaves the local clip usable. Omit excluded members from shared set lists.

| Choice | What the collection gets | When the contributor is offline |
| --- | --- | --- |
| Live view | A scoped reference to the reviewed revision served by the contributor. Cache only as permitted. | Keep the discussion. Identify the material as unavailable or show a permitted cached observation with its age. |
| Deposited copy | A verified, independently readable selection with attribution. Acknowledge deposit only after durable acceptance. | Reopen the selection from collection custody without the contributor, original application or a request to the source. |

**Readable deposit (D14).** Carry a versioned reading with scoped part and
use IDs, approved content and dependencies, roles, units, order, internal
links, credit and terms. Rebase selectors and order onto the disclosed
material. Every internal endpoint must resolve inside it. A guest must
be able to expand, read, resolve a Point and anchor an annotation without
the native reader. Verify this before acknowledging the deposit. For a
pixels-only crop, use the cropped image's own coordinates. A thumbnail or
opaque reference cannot stand in for the selected content. Native editing
requires the source reader and a separate grant.

**Live updates (D15).** Bind each request, chunk, cache entry and notice
to the admitted contribution revision. When a newer reading is available,
show **Newer version available** without sending its contents, title,
selectors or change description. Continue serving the reviewed version
or report it unavailable. Replacement requires a fresh contributor preview
and confirmation. Keep prior quotes and annotations bound to their original
targets. Changing to a deposit is another disclosure. A guest's right to
export remains separate. A later source edit cannot change a deposit.

**Audience (D16).** Evaluate access per person and action. Require current
collection admission **and** contributor approval for that person, collection,
contribution and reviewed revision, subject to its terms. Store the approval
separately from the invitation. A batch lists exact grants. Filter before
computing guest search results, counts, links, thumbnails, discussions,
notices or Point recipients. Recheck on resume, retry and resource reads.
A prior success must not return a now-forbidden result. Losing access stops
future delivery, not possession of a copy already exported.

**Done when:** an owner and two independently invited participants contribute
from different formats. One participant has no access to the other's original.
Test read-only access, a stale edit, duplicate delivery, capability mismatch,
revocation during a transfer, offline reopening and independent removal of
one guest. Inspect the actual disclosed inventory and received resources:
a planted private sibling, control value and private backing must be absent.
Cancel before confirmation and verify the private clip is still present.
Change the audience mid-preview and verify zero publication.
Also pass the [metadata disclosure test](#metadata-disclosure-test) and
these checks:

- Stop the source and native reader. Reopen a deposit from collection
  custody. With a permitted local copy, disconnect the guest as well:
  expand, read in order, follow an internal link, resolve a point locally
  and anchor an attributed annotation. Recheck authority before submitting
  it on reconnect. A disconnected Point never becomes queued presence.
- Edit a live source from A to B. Before approval, peers receive only the
  availability indication and can still request A. Take A offline: apply
  its cache terms or show unavailable. Cancel an update, then approve B
  and verify a late A reply cannot replace B or retarget a quote.
- Admit a later guest after two contributors have shared material. Check
  both modes. Admission alone reveals nothing from those contributions.
  Grant one contributor's named items in a batch and withhold the other's.
  Grant one more individually. Revoke admission while approvals remain;
  retry a read and resume after a stale reply. Verify the other guests'
  access is unchanged.

#### Metadata disclosure test

Add `selected_parts_do_not_disclose_sibling_metadata` beside the dependency
test in `inker/crates/gather/tests/portable_clip.rs`. Exercise the same
fixture through Turnstone export and both invited delivery modes.

1. Keep passages A and B from one edition in **one clip**. Approve A, its
   required asset, an internal link and explicit credit. Give B and the
   private backing unique markers. Put distinct private markers in the
   clip label, anchor/context (including the suffix of A), tags,
   `source_evidence`, source path and IDs, a crossing link and a thumbnail.
2. Compare the confirmed preview with the serialized and decoded package,
   admitted graph records, resources actually served, guest search and
   Point results, resumed view, permitted cache and reopened deposit. Assert
   the exact approved fields, endpoints, counts and order. Read A, resolve
   its asset and link, and verify the approved attribution. Expose neither
   a marker nor the existence of B. Inspect decoded images as well as text.
   Repeat for a pixels-only crop with hidden text and private geometry.
3. **Broken control:** keep payload bytes and selected part IDs identical.
   Restore one private metadata field at a time to an otherwise valid
   outward record. The disclosure check must fail for each field even
   though the dependency test still passes. Removing all credit must
   also fail. Check the original private record remains intact.

### P5. Work together without forcing a common view

Share links, annotations, tags, groups and explicitly applied arrangements
on the collection. Keep individual expansion, navigation and camera local.
Only Point broadcasts attention. Send the participant, scoped target,
reviewed revision, edition, optional disclosed use, range, spatial region
or interval, and expiry. Use document coordinates or time units rather
than screen coordinates. Do not send a live selection stream or persist
points as graph edits. Resolve the point in another layout, mark a
collapsed ancestor when needed, and offer Reveal or Follow.
Follow tracks the person's deliberate points, not their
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

## Implementation handoff

**Assignment.** Implement [D1–D31](#decisions) across P1–P6. “i want the
capability to be general to documents, not just web pages.” Carry a selection
from a real reader through both Map presentations, clipping, contribution
and a guest's annotation back to the exact source. The [findings](#findings)
describe the starting code, not an implementation of these contracts.

**Boundaries to preserve.** “the pulling out is the clipping” (D3);
“a compound clip is a set” (D6). “Target the underlying part by default”
(D13). “Ordinary selections stay private” (D12). “Live means served by the
contributor” (D15). “Native editing still needs its reader” (D14). “The
owner invites the guest; the contributor approves access to their earlier
material, individually or in a batch” (D16).

| Owner and entry points | Work and acceptance |
| --- | --- |
| Graphshell contract root: [Chirograph](../../../crates/chirograph/src/selections.rs) selections and command contracts | P1–P2: bind edition, part, use and range independently of appearance. Resolve, page, cancel and revalidate at dispatch. Exercise a non-browser host. |
| Inker and owning readers, Genet's LayoutDom, Fleece and Buckram, Turnstone's supplied and observed readings | P1: cover all six reader families and every registered capability. Preserve native selectors and role evidence. Prove expansion of supplied data is inert. |
| Graphshell host: [Incipit offers](../../../host/crates/incipit/src/application.rs#L46), [Cartography](../../../host/crates/canvas/cartography/src/canvas.rs), folds, Roster and arrangements; Turnstone Read and Map | P2–P3: support bounded and mixed views, accessible actions, crossing links and both target scopes. Verify repeated inclusions, duplicate placements and stale offers. |
| Inker Gather, Eidetic clip profile, Mere source associations and Turnstone retained clips | P3–P4: capture all three ways, preserve original pixels, partition by edition and index both ways. Replace the fixed export root for selections. Pass the [metadata test](#metadata-disclosure-test) through to the guest. |
| Graphshell [Co-op](../../../host/crates/graphshell/graphshell-host/src/coop/mod.rs) and [remote client](../../../crates/graphshell-client/src/remote.rs), Turnstone invited view | P4–P5: extend participant grants, contribution review, scoped readings, notices, resume and Point. Test two contributors, a later guest, independent revocations, offline deposit use and reviewed live updates. |
| Integrating hosts | P6: run the whole trip, including unavailable providers and negative controls. Check existing Map budgets at 10,000 and 100,000 parts. Report native, browser, same-host and physical-peer results separately. |

**Verification.** Extend the existing suites. These commands select the
current regression tests; passing them alone does not cover the proposed
behavior. Run the relevant reader and Turnstone integration suites too.

```text
# Inker root
cargo test -p mere-gather --features portable-clip --test portable_clip
# Graphshell root
cargo test --manifest-path host/Cargo.toml -p graphshell-host --features coop --lib coop::
cargo test -p graphshell-client --features pump --lib remote::
```

**Return when** each P1–P6 done-condition has evidence. Identify the
revisions tested, held pins or approved changes, passing checks, broken
controls that failed as expected and screenshots of visible changes.
Distinguish unverified paths. Check current work and resolved dependencies
before editing. Preserve concurrent changes. Each lane has the same
three-task cap including background jobs.

### Handoff after the native and browser Read checks

Carry out D1–D31 against the P1–P6 done-conditions above. See the
[host checks](../../archive_docs/receipts/2026-12-24_document_parts_plan_receipts.md)
for what ran, including failed controls. Preserve “P on both and F4 as
a native alias” (D22), per-file video checks and refusal of unsafe cuts
(D24), and one-use local review rather than direct editor access (D25).
Existing guests gain nothing automatically. Losing a temporary identity
freezes its earlier deposits' audiences (D17–D21).

**Checks on D26–D27.** Do not infer success from matching text or from
an in-memory graph. Check the reopened evidence and the replayed graph.
For **My source** on a received annotation, recheck the admitted item,
contributor, association, revision and disclosed bytes. Use the private
return addresses in pull order. Two quotations with identical wording
can name different inclusions. A return action never authorizes the
recipient to open the contributor's original. Verify the source entry
and the reviewed item separately.

Keep the adjacent-panel, retained-first, original-pixel, regroup, retry
and offline controls. Recheck the following in the actual interfaces:

- **Readers and Map.** “Reveal natively where possible, otherwise show
  the exact selection in a labeled Read view with a return to Map.
  Don’t start playback or fetch missing bytes.” Keep D29's visible
  paint check. The CSV drives on both hosts and the browser text drive
  do not verify all native selectors. Check changes of edition, repeated
  uses and crossings in both presentations. Check region and interval
  returns in the actual hosts, including the missing-bytes path.
- **Clipping and Co-op.** “Keep exact citations in either case.”
  “Ordinary selections stay private.” Keep the D26 original address and
  D27 offline origin separate from the approved guest address. Verify
  one set from different formats all the way through contribution,
  an annotation and return to each original, including with a producer
  down. Check native and browser hosts, then distinct machines. The
  two-machine HTML text plus pixels deposit and separate CSV Live update
  are different tests. Preserve the metadata test and its broken controls.
- **Scale.** “Let users trade distant icons for simpler marks on crowded
  Maps, while keeping each target selectable and preserving full detail
  for focus.” “Per Map, with a saved default.” Keep the local preference
  separate from a shared arrangement. Compare the same 10,000-page grid
  closed and expanded with 10,000 and 100,000 parts. Recheck both drawing
  paths, detail levels, pan and incremental edits against the unchanged
  budgets above. Include the full P6 workload and memory checks. Verify
  the actual resolved renderer before comparing results: Graphshell's
  mounted-scene changes landed after the adaptive measurements.

**Open decisions:** none outstanding. Return new design alternatives
to Mark with evidence. Keep performance failures distinct from passes
of the tests that collect the timings.

## Findings

Source review, 2026-12-26. Graphshell `17a439675` is 42 commits past the
original plan (`75be2d6a1`). Compared Turnstone `58b86b71`, Inker `a758360`,
Genet `cf039572038`, Eidetic `e9ecb37` and Mere `4a0c661b2`. Turnstone's
local resolution used Mere `ed1c6a28f`; the intervening changes were
documentation. These are review points, not pins or runtime results.

- [Chirograph selection](../../../crates/chirograph/src/selections.rs#L4)
  has a source and targets with kind and ID. [Canvas](../../../host/crates/canvas/cartography/src/canvas.rs#L345)
  tracks selected node keys. [FoldProjection](../../../host/crates/canvas/cartography/src/canvas/fold_projection.rs#L70)
  already counts internal and crossing relations for existing nodes. The
  missing link is a resolvable part target in those interactions.
- **Changed:** a listed machine can issue or accept invitations. The
  [joined-machine test](../../../host/ports/mere-resident/src/resident_mere/tests/joined_invitations/asked.rs#L123)
  checks consent per invitation, not per command. Preserve that distinction
  when adding contributor approval. The [remote client test](../../../crates/graphshell-client/src/remote/tests.rs#L577)
  covers a notice arriving before a stale answer. Extend that case to
  recheck access on resume.
- **At review:** multi-guest contributions were missing. [Co-op](../../../host/crates/graphshell/graphshell-host/src/coop/mod.rs)
  permitted one active guest per graph. Its [edit contract](../../../host/crates/graphshell/graphshell-host/src/coop/mod.rs)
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
- **Disclosure gap at review:** `turnstone/src/retained_clip/export.rs`
  requests `body` and serializes the package. Gather's `export_selected_clip`
  filters parts and payloads but carries forward clip-level anchors, tags
  and source evidence. In `inker/crates/gather/tests/portable_clip.rs`,
  `selected_dependency_closure_is_bounded_and_does_not_traverse_backing`
  uses empty anchors and tags and null evidence. Its payload assertions
  cannot establish metadata isolation. This is not an observed guest leak.

Implementation findings, 2026-12-26:

- The [reading and target types](../../../crates/chirograph/src/document.rs)
  and [document window](../../../host/crates/canvas/cartography/src/document_map.rs)
  are reusable independently of Turnstone. The window limits projection,
  not the cost of parsing a whole supplied document. Do not derive a
  frame budget from the number of visible parts.
- The supplied path in `turnstone/src/shell/document_parts/reader.rs`
  must distinguish a held response, a local file, a data URI and a missing
  resource. A graph record can expand successfully without containing the
  document. Assert a native row and cell, not just the toolbar. The browser
  also needs the registered face named in the document label style; hit
  targets can remain active while all their text is missing.
- The [collection](../../../host/crates/graphshell/graphshell-host/src/coop/parts.rs)
  and [tab bridge](../../../host/crates/graphshell/graphshell-host/src/coop/tabs.rs)
  are separate from personal sync. A retained selection must retain the
  guest, scope and contribution identity needed to recover it offline.
  See `turnstone/src/graph_coop/worker/documents/offline.rs`. A deposited
  payload alone is not that index.
- The original disclosure gap above is a historical finding. The invited
  path now constructs a selection in
  `turnstone/src/retained_clip/parts/disclosure.rs`; the planted sibling
  tests in `turnstone/src/retained_clip/parts/tests/invited.rs` must stay
  separate from tests of portable clip dependency closure.

**2026-12-27, after the handoff.** Incipit's
[resource records](../../../host/crates/incipit/graph/src/graph/resource.rs)
already have checked journal replay independently of shown surfaces.
The missing part was a write path for these two detached records. Writing
a surface facet against a nonexistent page would still be ignored on
replay. Turnstone's `src/document_parts/associations/ledger.rs` uses a
private, unshown resource and the existing resource record delta instead.
An old detached facet is the fallback only until that field's first edit.
Even the empty ledger overrides it. Registering a surface for the ledger,
relaxing ordinary missing-page replay and changing the wire enum are
unnecessary. **Next private reference** in the browser Inspector can
read the ledger without a held document.

## Progress

- 2026-12-24: recorded the scope, eleven design answers, owner boundaries
  and proposed tests.
- 2026-12-26: reviewed changes, recorded D13–D16 and added the implementation
  handoff and metadata disclosure test specification. Implementation and
  runtime acceptance remain open.
- 2026-12-26: D17–D21 recorded. Integrated Chirograph readings, windowed
  Map arrangements, selected Gather exports, native invited collections
  and the WebRTC bridge. Corrected live disconnect handling and named the
  registered typeface explicitly on browser Map labels.
- 2026-12-26: Turnstone connects supplied and observed sources, personal
  references, clips and sets to Map and reviewed Co-op delivery. Corrected
  local-file expansion, keyboard focus across expansion and offline
  retention lookup. See the continuation under Implementation handoff for
  open work. The feature has not passed all P1–P6 done-conditions.
- 2026-12-27: D22–D25 recorded. P and F4 now open the retained item,
  with return to the original through Source. Corrected WebRTC
  starvation, paired-guest shutdown, private note journaling, scalar
  extents in Knot, and the positioning of adjacent expansions. The
  disclosure and cross-format tests passed. The release-scale whole
  Map check still exceeds its budget. See the verification notes for
  revisions, negative controls and host-specific evidence.
- 2026-12-27: D26–D27 recorded. A real browser invitation reached native
  review, then saved and reopened the original citation. Decline, replay,
  expiry and a changed destination prevented insertion. A browser guest
  reopened a deposit offline and reviewed a private note on reconnect.
  Two physical machines exercised a reviewed Live revision and withdrawal.
  See the [host checks](../../archive_docs/receipts/2026-12-24_document_parts_plan_receipts.md)
  for the distinct journeys and remaining limits.
- 2026-12-27: D26–D27 recorded. Browser and native private associations
  and retained guest origins use detached resource records. The browser
  Inspector can recover a tagged address after reopening the graph.
- 2026-12-27: Turnstone `f996736b` and Graphshell `ff0544d7c` passed
  the two-machine mixed browser test through return to the original,
  offline reopen and explicit submission after a second reload. A Reader
  exercised Point independently. The release run isolated parts paint,
  cold expansion and teardown. D30 records the choice to offer adaptive
  detail after measuring slow frames even without parts.
- 2026-12-27: D28–D31. Turnstone `9a6dcec7` uses Genet `6fb784264f6`,
  Mere `9f85453f8` and Graphshell `49c11e54e` in both builds. Native and
  Chrome showed the selected cell and returned to its Map address.
  Chrome also painted text selections and repeated the HTML deposit
  through guest annotation, private return and offline review. Per-Map
  detail can override and return to the saved default. The 10,000-page
  release repeat took 15.06 ms closed and 18.53 / 19.69 ms with 18
  visible parts from 10,000 / 100,000. The release tests used the Genet
  revision just before the paint fix. **P6 remains open.**
  See the [current handoff](#handoff-after-the-native-and-browser-read-checks)
  for remaining host coverage and scale checks.
