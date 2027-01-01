# Common authoring components

**Status: in progress, 2027-01-01.** Native owners and the offline
browser runtime have exercised the five roles. See the qualification boundaries below.
The native decisions are in
`eidetic/design_docs/eidetic_docs/implementation_strategy/2026-12-29_authoring_plan.md`.

## Decisions

- **D1. Separate package (Mark, 2026-12-29).** Applies eidetic:authoring D8.
  “A separately versioned authoring WIT package distributed by Graphshell, with typed domain interfaces; keep the host-neutral Rust contract in Eidetic. (Recommended)”

  Links: area The stack · draws on eidetic:authoring D8, wasm-components D1, wasm-components D5 · plans common-authoring · summary Version the authoring package independently of mere:script.

- **D2. Invocation scope (Mark, 2026-12-29).** Applies eidetic:authoring D7.
  “Give new components invocation-local handles and relative coordinates. Only the host resolves real documents, revisions and durable IDs. (Recommended)”

  Links: area The stack · draws on eidetic:authoring D4, eidetic:authoring D7 · plans common-authoring · summary Expose only the capabilities granted for one request.

- **D3. Clip receipt (Mark, 2026-12-30).** Refines the command handoff. “Add an opt-in versioned operation with a typed receipt correlated to the call. Preserve old callers and keep read-back for lost confirmation. (Recommended)”

  Links: area The stack · draws on eidetic:authoring D1 · plans common-authoring · summary Correlate the note revision and evidence status without parsing diagnostics.

- **D4. Compound tools (Mark, 2026-12-30).** Applies eidetic:authoring D5. “1, but scope 2”. Compose separately scoped proposals into one reviewed command now. Scope the multi-domain guest option below.

  Links: area The stack · draws on eidetic:authoring D5 · plans common-authoring · summary Separate offers share a review, not authority.

- **D5. Statement refusal (Mark, 2026-12-30).** Applies D4. “Refuse that owner’s entire batch before writing and show the reasons. The user can submit a smaller proposal. (Recommended)”

  Links: area The stack · draws on common-authoring D4 · plans common-authoring · summary A statement batch with leftovers cannot be committed.

- **D6. Non-text grants (Mark, 2026-12-30).** Refines D2. “Limit writes to the granted windows, subtree, statements and arrangement spans. Require a separate explicit graph-level grant for graph creation or deletion. (Recommended)”

  Links: area The stack · draws on common-authoring D2 · plans common-authoring · summary A term handle is not graph authority.

- **D7. Browser import (Mark, 2026-12-30).** Applies guest-runtime D12. “Also let users import raw Wasm components in the browser. Bundle a local translator and handle its memory, time and offline costs.”

  Links: area The stack · draws on guest-runtime D12 · plans common-authoring · summary Translate raw components locally and supervise the workers offline.

- **D8. Joint disclosure (Mark, 2026-12-30).** Refines D2 and D4. “Show the exact combination and ask for joint access on each run. Keep separate invocations for unrelated work. (Recommended)”

  Links: area The stack · draws on common-authoring D2, common-authoring D4 · plans common-authoring · summary Ask before one invocation sees material from several owners, even in one store.

- **D9. Joint review (Mark, 2026-12-30).** Refines D4 and eidetic:authoring D5. “Review together; allow independent choices and require prerequisites for dependent edits. Preflight the accepted set and stop on failure. (Recommended)”

  Links: area The stack · draws on common-authoring D4, common-authoring D5, eidetic:authoring D5 · plans common-authoring · summary Review by dependency and report each accepted owner's outcome separately.

- **D10. Named results (Mark, 2026-12-31).** Refines D9. “Allow a named result like “passage from step 1”. Show it in review, resolve it only from confirmed owner evidence and recheck the dependent write. (Recommended)”

  Links: area The stack · draws on common-authoring D9 · plans common-authoring · summary Bind dependent edits to confirmed results.

- **D11. Result types (Mark, 2026-12-31).** Applies D10. “Let an owner declare typed result and input slots, such as a passage reference accepted as a graph endpoint. Reject undeclared conversions. (Recommended)”

  Links: area The stack · draws on common-authoring D10 · plans common-authoring · summary Keep resolved values between declaring owners.

- **D12. Host surfaces (Mark, 2026-12-31).** Applies D8–D11. “Expose it through the shared host and offline browser reviewer, with real native owner execution and a reusable command binding. Keep existing app commands unchanged. (Recommended)”

  Links: area The stack · draws on common-authoring D8, common-authoring D9, common-authoring D11 · plans common-authoring · summary Provide one reusable command binding and a separate offline reviewer.

## Phases and done-conditions

**Contract.** `graphshell-endpoint` distributes `mere:authoring@0.1.0`
separately from `mere:script`. The contract root does not link a storage
engine or an editor. Bind all worlds. Each role gets exactly its own
typed values. A tool returns an inert proposal or refuses. Outcome belongs
to the host. The host correlates the local invocation to its real request;
the component cannot name an owner, mint a receipt or choose a base version.

**Execution.** The host root instantiates an admitted component with the
existing pure WASI floor, fresh store and explicit budgets. Reject replay,
unknown handles, over-budget replies, wrong coordinate units and stale
bases before mutation. An exception or trap discards the proposal. Verify
a compiled guest against the actual binding. Preserve the separate legacy
whole-source pack workflow.

**Receiving.** Native owners consume the shared request and return outcomes
in input order. Preflight all targets, stop at a racing refusal, report
unattempted targets, leave earlier successes intact. Domain validators:

| Profile | Granted values | Authoritative lowering |
| --- | --- | --- |
| Text | Selected UTF-8 windows or explicitly granted document | Knot and Isocosm: one input-relative batch, parser and undo owned locally |
| Bytes | Byte windows | Genet: original file key, revision and expected bytes in a source splice |
| Tree | Local node handles | Document host: check current revision and node table before applying a batch |
| Statements | Granted graph and term slots | Mere: quads and graph membership through ChangeSet, including owner refusals |
| Arrangement | Granted spans and relative ticks | Woodshed: validate against the captured draft and saved base; grouping and undo stay local |

A binding is not evidence of an application exposing a component picker.
Turnstone and embedded hosts retain grants and surface owner outcomes.
Cambium owns ordinary selection, input methods and caret affinity. A kept
part and an unchanged historical citation follow the
[document parts plan](2026-12-24_document_parts_plan.md) and
eidetic:authoring D3/D6. A transfer across documents derives.

### Qualification and boundaries, 2026-12-30

Require all five roles to exercise compiled guests, verify grants against
the captured target and reject stale publication. Qualify local import and
prebuilt bundles in Chromium, including malformed or excessive work and
offline operation. Test native ordered dispatch with real owners, stopping
without replay after uncertainty. Verify v3 receipt correlation after save
and partial failure while keeping the older clip operation.

### One guest across domains (D4, D8–D12; implemented, 2026-12-31)

The five published roles remain separate. The separate `mere:authoring@0.2.0` world `joint-tool` takes
a list of tagged views (text, bytes, subtree, statements, arrangement) and
returns inert proposal groups. A view names an invocation-local slot and
relative coordinates. The host binds that slot to the owner, exact target,
revision, read window and allowed operations. A group names a local key,
typed edits against granted slots and prerequisite keys. Neither a Mere
address nor a filesystem path is a capability. Different roles may use
the same store and the same role may target several stores.

**Named results.** The guest sees local port indexes and portable kinds.
Bind a consumer input to a declared output on a prerequisite in review.
Require exact type agreement, reject duplicate or missing input bindings
and withhold actual identifiers from the component. Require confirmed
owner evidence, then recheck before dependent submission. A missing
result is a stop, even when the producer reports success.

**Before execution.** Show the tool version, command, combined inputs and
possible output destinations. Ask on each run *before* sending any combined
data. Once an instance sees both inputs it can use either in any output,
including explanations. Separate permissions to run or immediately apply
one tool cannot be added up. If that combination isn't allowed, keep work
in separate invocations. Bound total input, output and work across all
slots. A change in the approved set of inputs requires fresh consent.

**After execution.** Reject unknown slots, tag mismatches, ambiguous
targets, excessive or out-of-grant edits, missing prerequisites and cycles
before review. Compare independent groups together and show dependencies.
A person may decline an independent group. A dependent one requires the
prerequisite to be selected; never silently select extra writes. Keep
owner batches intact. Preflight every known accepted target before any
write. Recheck authority and revision at use. A refusal, partial write or
missing confirmation stops further submissions. Show what each owner
confirmed, what is uncertain and what was never attempted. Never retry a
possibly completed write or promise rollback across owners.

**Done when:** exercise the same checks in native and browser hosts. Deny
a combined read before the guest sees any bytes, including when both
single-role tools have immediate apply grants. Refuse a stale second target
without writing the first. Accept one independent change alone, reject an
orphaned dependent change, and lose confirmation after the first write
without submitting the next. The existing host-composed Clip and link
command is not a guest with joint read access.

## From a command to an owner result

Integration checks for [command surfaces](2026-12-14_command_surfaces_plan.md) C1, C2,
C6c and C7 and [stack components](2026-12-29_stack_components_plan.md) D2–D4,
D10 and D12. A command can ask for a proposal or for a change. A successful
proposal completes the former. Only the owner can confirm the latter.

**Binding a published operation.** Use [command surfaces C1b](2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once)
for durable definitions and [stack components P6a](2026-12-29_stack_components_plan.md#p6a-self-contained-projection-vocabulary)
for a projected offer. The owner may publish the kind of input or
receipt a tool can use. Even the existence of a restricted item stays
private. An operation's name grants neither discovery nor correlation.
Keep the [local draft handoff](2027-01-01_personal_meres_plan.md#decisions)
on its admitted connection. The draft offer, selection contents,
presence, consent and provisional references do not enter a catalog,
saved command or reusable definition.

In the [joint world](../../../crates/graphshell-endpoint/joint-authoring-wit/world.wit)
a grant slot, port number or term index belongs to one invocation.
Those numbers are unrelated to Chirograph table positions. A workflow
may name a declared result such as a passage from an earlier step.
Resolve the value only from its confirmed owner receipt, recheck the
dependent target and apply D8–D11 each run. Reopening a projection
cannot revive a pending review.

| Boundary | What crosses it | What stays behind |
| --- | --- | --- |
| Control to command | Reference to a named command, argument sources and independent source and destination rules | Placement, shortcut and appearance. Saving a script through C7 edits the definition, not a document. |
| Command to runner | Hest operation, schema and effect, live offer and target, run and call identity | Incipit keeps the program revision and pending ticket. Resolve the versioned WIT role and domain meaning separately from the provider choice. |
| Host to tool, when used | A fresh invocation with scoped handles and relative values; a typed proposal or refusal comes back | The host correlates the reply to the call. Real addresses, owner revisions, durable part IDs and permission checks stay private. |
| Host to owner | For a reviewed proposal, Eidetic's `Request` binds request ID, author, owner, target, expected version, schema and typed operations | The owner rechecks authority and base at use, validates the change and reports its own outcome. A native domain command can go directly to its owner. |

**Done when:** exercise both paths from a named command. Restore it on
native and packaged web with new projection numbers. Show a document
twice and change one showing. Keep the exact source selector, the
original showing and session, and a separate destination owner and
base revision. Reject a replaced showing or note even when labels
match. Moving keyboard focus alone must not retarget a prompt.
Test an expired draft and a provisional result that cannot feed a write.

- **Review an edit.** Run a scoped text tool. Show the proposal privately.
  Cancel without writing. Change the source before applying and reject the
  stale request. Explicit refresh must produce a separate comparison only
  for proven untouched ranges. Revoke access while reviewing and refuse
  application even if the bytes still match. Discard a late reply to an
  obsolete call. Refreshing a reading must never run the tool.
- **Clip to notebook.** Run [C6c](2026-12-14_command_surfaces_plan.md#c6c-author-buttons-and-groups)
  through Knot's evidence-bearing `InsertKnotClipV2`, not a text splice.
  Keep the original citation and selectors, bind the note separately and
  check its base. Fail citation storage after the note saves. Report the
  saved passage and missing citation separately; never repeat the insertion
  to repair the evidence.

For either path, correlate each owner request with its
[Incipit ticket](../../../host/crates/incipit/src/application.rs) and target.
Preserve the typed owner result alongside [Hest status](../../../crates/hest/src/invocation.rs):
`Done` alone cannot distinguish a completed comparison, an applied edit
and durable storage. Submission and acceptance prove none of these.
Preserve the completed prefix and unattempted targets. If a write
may have happened but confirmation was lost, reconcile with the owner
before offering a retry ([C2](2026-12-14_command_surfaces_plan.md#c2-presets-composition-and-completion)).

**Host adapter.** Bind a Hest command to one Incipit call in
`host/crates/script/authoring-host`. Keep the argument an opaque offer
token. Reject substitution of the operation, schema, effect, binding
generation or pending ticket. The native subject stays at the owner.
The command surface and the stack's general program runner remain separate
from this adapter. Product checks live in
`knot-editor/design_docs/2026-12-29_common_authoring_plan.md` and
`turnstone/design_docs/2026-12-30_authoring_commands_plan.md`.

## Standards and conversions

[WIT](https://component-model.bytecodealliance.org/design/wit.html) describes
interfaces and worlds. [WASI](https://wasi.dev/) supplies system services,
not a standard editing vocabulary. [LSP text edits](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/types/textEditArray.md)
share the before-image rule. Convert negotiated line/character positions to
UTF-8 boundaries and combine same-position inserts in their stated order.
[Web Annotation](https://www.w3.org/TR/annotation-model/#text-position-selector)
counts Unicode code points in its text representation. Reconstruct that
representation before conversion. The prefix before b in a😀b spans 5
UTF-8 bytes, 3 UTF-16 units and 2 code points. A quote is recovery evidence,
not continuity. [PROV-O](https://www.w3.org/TR/prov-o/) distinguishes
revision from derivation. Input events express intent; a component request
starts after the editor resolves composition and selection.

## Findings

- 2027-01-01. The [command adapter](../../../host/crates/script/authoring-host/src/command.rs)
  keeps the operation, one-use offer and pending ticket separate.
  [Joint review](../../../host/crates/script/authoring-host/src/command/joint.rs)
  also checks generation, component digest and call. Reuse these checks
  rather than treating a durable definition as the current provider.
  `turnstone/src/app/notebook.rs` and `turnstone/src/shell/notebook.rs`
  distinguish a captured source showing from a separately resolved note.
- 2026-12-29. `crates/graphshell-endpoint/build.rs` originally published a
  single package directory. Separate `wit` and `authoring_wit` Cargo metadata
  keys preserve directory consumers.
- 2026-12-29. `host/crates/script/guest-sandbox` supplies the metered engine,
  store and WASI floor. Component composition needs no new execution engine.
- 2026-12-30. `knot-editor/apps/desktop/src/authoring.rs::propose` checks
  the component digest, source stamp and requested scope through the host's
  admission callback and returns a private text review. This native entry
  point does not itself register a command or qualify browser execution.
- 2026-12-30. `turnstone/src/knot_authoring/insert_clip.rs` waits for a
  change and resolves the note again after acceptance before reporting
  Saved. Errors become Rejected. In `knot-editor/crates/knot-editor/src/endpoint.rs`,
  `append_clip_to_current` saves text before recording the citation. A
  citation failure can therefore reach the caller as an error after a
  successful save. A single rejection status loses that distinction.

## Progress

- 2026-12-29. Recorded package, privacy and application boundaries.
- 2026-12-29. Added the independent package in
  `crates/graphshell-endpoint/authoring-wit` and all five Wasmtime bindings
  in `host/crates/script/authoring-host`. Text lowering uses Eidetic's
  one-shot grant. The other bindings preserve the host request, check
  reply handles and return typed operations. No portable interface imports
  a write method.
- 2026-12-29. A compiled line-ending component edits only a complete CRLF
  within a granted selection. A low-fuel execution fails before application.
  `document-host/src/authoring.rs` projects a granted subtree and lowers
  reviewed edits to its actual revision-checked DOM owner. Its test rejects
  root escape, conflicting descendant edits and stale application.
- 2026-12-29. The byte, statement and musical-time bindings protect the
  protocol boundary. Product-specific grant selection, activation and
  publication in Genet, Mere and Woodshed are separate from having those
  bindings. Browser execution and a component installer are not implied.
- 2026-12-30. Added the host adapter for named operations in
  [authoring-host](../../../host/crates/script/authoring-host/src/command.rs).
  Hest carries an opaque offer. Incipit checks the bound provider, program
  revision and call ticket. An incomplete write returns the domain result
  without a Hest success.
- 2026-12-30. Chirograph offers an opt-in V3 append carrying the caller's
  nonce and the V2 payload. A target snapshot may expose a typed receipt
  for exactly its current content, reporting citation and passage history
  separately. A matching revision alone is not proof of which call saved
  it. The older actions and snapshots without a receipt remain valid.
- 2026-12-30. The [byte and statement adapters](../../../host/crates/script/authoring-owners/README.md)
  reuse Genet's checked source splice and Pandect's checked change batch.
  Keeping the WIT adapter on the consuming side avoids a reverse dependency.
  Compiled guests edited disjoint non-UTF-8 windows and withdrew a selected
  statement through a journal and reopen. A mixed-author withdrawal was
  refused before mutation. The [document owner](../../../host/crates/script/document-host/src/authoring.rs)
  exercised a compiled subtree tool, revocation and stale replay through
  the live document guest. Woodshed binds the span profile to its grouped
  draft. The [compiled tools](../../../host/crates/script/authoring-host/tools/README.md)
  share the same package as the text tool.
- 2026-12-30. The [browser runtime](../../../host/crates/script/authoring-host/web/README.md)
  qualified raw and prebuilt inputs for all five profiles in Chromium 159,
  including offline reload, 28 negative controls and zero requests after
  disconnect. Translation and execution have separate disposable workers
  and budgets. Linear memory and wall time do not bound a browser process's
  whole heap. This checks proposals, not product storage or other browsers.
- 2026-12-30. Scoped joint disclosure and dependency review.
- 2026-12-31. `joint-authoring-wit`, `authoring-host::joint` and the
  browser reviewer accept the same component. The compiled guest exercised
  all five view tags. `Pending::review_joint` and `apply_joint` bind the
  private review to an Incipit ticket, generation and component digest.
  The Genet/Mere adapter checked a confirmed working revision before the
  dependent journal change. It does not treat that revision as a durable
  passage or a disk save. Browser tests exercised raw and prebuilt tools
  offline. The standalone page writes page-local drafts. Persistent browser
  writes require owner callbacks. Existing product command IDs are unchanged.
- 2027-01-01. Linked the C1b and P6a acceptance checks to private review
  and typed owner results. The integration tests above remain distinct
  from earlier standalone guest checks.
