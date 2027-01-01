# Authoring host

Pass admitted component bytes and a sandbox budget to the appropriate
`Host::propose_*` method. The host does not discover code, request grants
or write documents. Instantiate a fresh store per proposal. Never reuse a
component's table slots in a different invocation.

The WIT package lives in `crates/graphshell-endpoint/authoring-wit` at the
repository root. Downstream build scripts using graphshell-endpoint can read
`DEP_GRAPHSHELL_ENDPOINT_AUTHORING_WIT`. The guest worlds are text-tool,
byte-tool, tree-tool, statement-tool and arrangement-tool.

- A text grant opens over the owner's exact source snapshot. Pass explicit
  limits on window count, read bytes, operations and replacement bytes.
  Only the resulting slices are disclosed. An empty reply is a no-op.
  The owner keeps the resulting preview private and verifies the base and
  current grant again before any application.
- For other profiles build a host-side request whose target owns the slot
  mapping, with its expected version and the projected input in operations.
  The result replaces operations with a typed batch. Apply the owner's
  domain validation. A byte slot needs the original byte preimage, a term
  slot its original RDF value, a tick interval its granted origin.
  `document-host::authoring` implements the subtree adapter.
- Use the shared dispatcher for compound requests. Its ordered outputs say
  which targets to revisit. An application result is not a durable save.

For named commands, keep `command::Operation` in the host catalog. On
activation, bind its offer to the program revision and provider generation.
Pass only `Offer::invocation()` through Hest. Keep the live target and
permissions on the host and recheck them after prompts. Carry the pending
ticket with the owner work. Finish against that ticket and the current
binding generation. The caller keeps the typed receipt; a partial write
or a lost confirmation does not become Hest `Done`. Queued submissions
remain pending until the owner replies.

## Joint invocation (`mere:authoring@0.2.0`)

`joint::Tool::joint` binds the separate `joint-tool` world. Use it only
when one computation needs those views together. Independent workflows
should keep their single-view invocations. A component seeing two inputs
can reflect either one into any proposed output.

1. Build a host-private `Offer` per exact destination. Supply its display
   name, frozen target, projected `wire::Grant` and bounds. A graph's
   selected rows permit withdrawal only. Separate bounds authorize exact
   assertions and graph creation or deletion. Pass the arrangement's
   granted duration in ticks. Tree nodes are parent-first with one root.
2. Implement `Owners::admit` for the live tool, scope and base, rejecting
   aliases. The per-run prompt receives the actual component digest,
   command, generation and every input and possible output together.
   Require a fresh explicit choice. Individual immediate-apply permissions
   do not authorize this disclosure. The host checks again before starting
   the guest and after it returns.
3. The single sandbox budget covers all views together. Handles count
   slots, table entries, ports, groups, dependencies and operations;
   transfer bytes also count copied text. Only local indexes, values and
   portable port kinds cross WIT. Lower checked operations to private
   owner requests in `Owners::lower`. Check them without writing.
4. Present `Review::sources`, `steps` and each `proposal(slot)`. Show
   result bindings symbolically (producer, output and consumer input).
   `selection` checks the chosen subset without adding prerequisites.
   `run` consumes the review. Eidetic's planner checks all accepted
   owners before submitting, and stops on refusal, missing evidence
   or uncertain completion. Show each report, including its `issue` and
   selection state. Keep confirmed values between the owners; never
   reinvoke the component with the resolved results.

For a command, activate a domain-effect `command::Operation`. Its
`Pending::review_joint` supplies the ticket-bound tool to the owner's
proposal callback. Show the combined grant and ask on each run. Call
`Pending::apply_joint` with **current** provider bytes and generation,
the review, explicit selection and owners. Replacements are refused
before submission. A mixed or uncertain result preserves per-step
reports without completing the command as successful.

See [the byte and graph adapters](../authoring-owners/README.md) for real
owner checks and a typed prerequisite. Run the joint tests from the root:

```powershell
cargo build --manifest-path host/crates/script/authoring-host/tools/Cargo.toml --target wasm32-wasip2 -p authoring-joint
$env:AUTHORING_JOINT_COMPONENT = Join-Path $env:CARGO_TARGET_DIR 'wasm32-wasip2/debug/authoring_joint.wasm'
cargo test --manifest-path host/Cargo.toml -p authoring-host -p authoring-owners --lib joint:: -- --include-ignored
```

## Running the component test

With the repository's normal Cargo target directory and the wasm32-wasip2
target installed, run these commands from Graphshell's root in PowerShell:

```powershell
cargo build --manifest-path host/crates/script/authoring-host/line-endings/Cargo.toml --target wasm32-wasip2 --release
$env:AUTHORING_COMPONENT = Join-Path $env:CARGO_TARGET_DIR 'wasm32-wasip2/release/authoring_line_endings.wasm'
cargo test --manifest-path host/Cargo.toml -p authoring-host --lib -- --include-ignored
cargo test --manifest-path host/Cargo.toml -p document-host --lib authoring::
```

The component reports one deletion per complete CRLF; a bare CR at the edge
of an offer is untouched. The test also covers a stale source, insufficient
operation budget and fuel exhaustion.
