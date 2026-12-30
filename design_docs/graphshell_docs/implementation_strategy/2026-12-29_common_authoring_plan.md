# Common authoring components

**Status: in progress, 2026-12-30.** Native owners and the offline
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

**Scope only, one guest across domains (D4 option 2).** A future separately
versioned world could take a list of tagged grants (text, bytes, subtree,
statements, arrangement) and return a list of tagged proposals keyed by
invocation-local grant index. It needs explicit joint disclosure approval:
separate grants do not authorize correlating data or copying between owners.
Bound total bytes and operations across the invocation. Reject a wrong
tag, expired handle, duplicate target, missing cross-domain data-flow grant
or result outside the windows before presenting any edit. Preserve per-owner
checks and ordered outcomes. Keep this world unregistered until authorized;
neither a bundle of calls nor review alone grants the guest joint access.

## From a command to an owner result

Integration checks for [command surfaces](2026-12-14_command_surfaces_plan.md) C1, C2,
C6c and C7 and [stack components](2026-12-29_stack_components_plan.md) D2–D4,
D10 and D12. A command can ask for a proposal or for a change. A successful
proposal completes the former. Only the owner can confirm the latter.

| Boundary | What crosses it | What stays behind |
| --- | --- | --- |
| Control to command | Reference to a named command, argument sources and independent source and destination rules | Placement, shortcut and appearance. Saving a script through C7 edits the definition, not a document. |
| Command to runner | Hest operation, schema and effect, live offer and target, run and call identity | Incipit keeps the program revision and pending ticket. Resolve the versioned WIT role and domain meaning separately from the provider choice. |
| Host to tool, when used | A fresh invocation with scoped handles and relative values; a typed proposal or refusal comes back | The host correlates the reply to the call. Real addresses, owner revisions, durable part IDs and permission checks stay private. |
| Host to owner | For a reviewed proposal, Eidetic's `Request` binds request ID, author, owner, target, expected version, schema and typed operations | The owner rechecks authority and base at use, validates the change and reports its own outcome. A native domain command can go directly to its owner. |

**Done when:** exercise both paths from a named command:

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
