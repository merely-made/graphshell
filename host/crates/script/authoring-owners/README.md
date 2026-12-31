# Native authoring owners

These are host adapters for [authoring-host](../authoring-host/README.md).
Both borrow the live owner; a component neither opens a file nor writes a
graph. A fresh invocation yields an optional proposal. The shared
`authoring_host::Owner` interface preflights it and rechecks on submission.

Pass a `Tool` containing the command, component bytes, sandbox budget, request
ID and current provider generation. The admission callback sees the digest
of those bytes plus the original host grant. Bind it to the installed tool,
command, generation, scope and any required confirmation. It runs before
disclosure and again during preflight and submission. A review-only host
must wait for the user's choice before submitting. Keep proposals private.

- `source::ByteOwner` uses Genet's `LocalSourceOwner`, the same type Ortet
  uses. Pass the file key and ordered windows to `propose`. The tool gets
  byte arrays. `review` returns a patch with absolute byte offsets and the
  expected bytes. `submit` installs one working revision; use the owner's
  snapshot, stage and commit operations for Save.
- `statements::StatementOwner` takes the live Pandect session. Pass the
  authenticated asserter and a directional `ChangeSet` grant to `propose`.
  The tool gets selected withdrawal rows and a local term table, including
  terms explicitly allowed for assertions and graph changes. A literal's
  display value is lexical; its full RDF type and language stay in the host
  table. Only exact granted rows resolve. Creating or deleting a named
  graph needs separate permission, including by changing its last member.
  Review `proposal.operations` after `check`; `Refusal::Incomplete` lists the
  statements or empty graphs which cannot be committed. `submit` updates the
  live journal. Use `transact` **instead of** `submit` to atomically write
  through the configured backend. Its receipt confirms the transaction;
  only the product knows whether the backend is persistent.

## Component tests

From Graphshell's root with the normal Cargo target directory:

```powershell
cargo build --manifest-path host/crates/script/authoring-host/tools/Cargo.toml --target wasm32-wasip2 -p authoring-trim-bytes -p authoring-withdraw
$env:AUTHORING_COMPONENTS = Join-Path $env:CARGO_TARGET_DIR 'wasm32-wasip2/debug'
cargo test --manifest-path host/Cargo.toml -p authoring-owners -- --include-ignored
```

The compiled tools trim two windows of non-UTF-8 bytes and withdraw one
selected relation. Checks include revoked access, changed revisions, an
out-of-window edit, an extra statement, private surrounding data, explicit
Save and reopening a directory-backed graph.
