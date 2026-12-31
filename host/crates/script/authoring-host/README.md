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
