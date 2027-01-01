# Proposal components

Four portable tools exercise the [authoring interfaces](../../../../../crates/graphshell-endpoint/authoring-wit/world.wit)
alongside the [text tool](../line-endings/src/lib.rs). A sixth tool uses the
[joint interface](../../../../../crates/graphshell-endpoint/joint-authoring-wit/world.wit).
Both the native host and
the [browser host](../web/README.md) use these exact binaries. Every call
returns an invocation number and proposed operations. None owns storage,
a document, or a grant.

| Component | World | Proposed operation |
| --- | --- | --- |
| `authoring_line_endings` | text-tool | Delete the CR from each complete CRLF in a window. |
| `authoring_trim_bytes` | byte-tool | Delete trailing horizontal ASCII whitespace at each window end, retaining arbitrary byte values. |
| `authoring_trim_tree` | tree-tool | Trim surrounding whitespace on nonblank leaves. The document owner checks node kinds. |
| `authoring_withdraw` | statement-tool | Withdraw the supplied quads with their original term slots and named graphs. |
| `authoring_shift` | arrangement-tool | Move selected spans one tick earlier, retaining duration. A span already at tick zero stays in place. |
| `authoring_joint` | joint-tool (0.2.0) | Trim trailing ASCII spaces and tabs from text and byte windows, trim tree leaves, withdraw selected quads and shift selected spans one tick earlier. |

The joint tool skips unchanged or read-only targets. Tree cleanup depends
on the most recent preceding text cleanup, if one exists. Each required
input names the unique matching output kind on an earlier proposed group.
Missing or ambiguous matches refuse the proposal. For example, grant bytes
and statements without ports for independent changes, or offer a revision
output on the bytes and require the same kind on the statements. Only the
host resolves confirmed values after review. The native component path is
`$env:AUTHORING_JOINT_COMPONENT = "$env:CARGO_TARGET_DIR/wasm32-wasip2/debug/authoring_joint.wasm"`.

From the repository root with the checkout's usual Cargo target configured:

```powershell
cargo build --manifest-path host/crates/script/authoring-host/line-endings/Cargo.toml --target wasm32-wasip2
cargo build --manifest-path host/crates/script/authoring-host/tools/Cargo.toml --target wasm32-wasip2
cargo clippy --manifest-path host/crates/script/authoring-host/tools/Cargo.toml --target wasm32-wasip2 --all-targets -- -D warnings
```

The component outputs are in `$env:CARGO_TARGET_DIR/wasm32-wasip2/debug`.
For optimized output pass `--release` to both builds and to each browser script.
