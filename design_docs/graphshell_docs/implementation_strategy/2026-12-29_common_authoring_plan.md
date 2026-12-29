# Common authoring components

**Status: in progress, 2026-12-29.** Host contract and component binding.
The native decisions are in
`eidetic/design_docs/eidetic_docs/implementation_strategy/2026-12-29_authoring_plan.md`.

## Decisions

- **D1. Separate package (Mark, 2026-12-29).** Applies eidetic:authoring D8.
  “A separately versioned authoring WIT package distributed by Graphshell, with typed domain interfaces; keep the host-neutral Rust contract in Eidetic. (Recommended)”

  Links: area The stack · draws on eidetic:authoring D8, wasm-components D1, wasm-components D5 · plans common-authoring · summary Version the authoring package independently of mere:script.

- **D2. Invocation scope (Mark, 2026-12-29).** Applies eidetic:authoring D7.
  “Give new components invocation-local handles and relative coordinates. Only the host resolves real documents, revisions and durable IDs. (Recommended)”

  Links: area The stack · draws on eidetic:authoring D4, eidetic:authoring D7 · plans common-authoring · summary Expose only the capabilities granted for one request.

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

- 2026-12-29. `crates/graphshell-endpoint/build.rs` publishes a single
  package directory. Putting a second package inside it would change
  existing directory consumers. The independent metadata key preserves them.
- 2026-12-29. `host/crates/script/guest-sandbox` supplies the metered engine,
  store and WASI floor. Component composition needs no new execution engine.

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
