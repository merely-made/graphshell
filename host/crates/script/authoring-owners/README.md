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

## Joint source and statement review

`joint::SourceGraph::propose` combines one Genet selection and one Mere
statement grant in a fresh `joint-tool` invocation. The caller must show
both destinations, the selected material and read/write permissions
together before granting that run. The prompt can inspect the exact native
grants via `Target::source` and `Target::graph`. Declining ends the run.

Review the native patch and changes via `proposal(slot)` and its
`patch()` or `changes()`. With `Dependency::Independent`, either edit can
be declined. With `GraphRequiresRevision`, the graph input requires
`genet:source/working-revision@1`. The component names the output port,
never the actual file or revision. Only a confirmed, still-installed source
revision satisfies it. The graph owner checks the source again and applies
the exact reviewed batch; the revision is a prerequisite, not RDF data or a
passage citation. `Review::run` consumes the selection and returns reports.
A missing confirmation stops further work without replay. Save and journal
flush remain the product's responsibility.

## Component tests

From Graphshell's root with the normal Cargo target directory:

```powershell
cargo build --manifest-path host/crates/script/authoring-host/tools/Cargo.toml --target wasm32-wasip2 -p authoring-trim-bytes -p authoring-withdraw -p authoring-joint
$env:AUTHORING_COMPONENTS = Join-Path $env:CARGO_TARGET_DIR 'wasm32-wasip2/debug'
$env:AUTHORING_JOINT_COMPONENT = Join-Path $env:AUTHORING_COMPONENTS 'authoring_joint.wasm'
cargo test --manifest-path host/Cargo.toml -p authoring-owners -- --include-ignored
```

The compiled tools trim two windows of non-UTF-8 bytes and withdraw one
selected relation. Checks include revoked access, changed revisions, an
out-of-window edit, an extra statement, private surrounding data, explicit
Save and reopening a directory-backed graph.
