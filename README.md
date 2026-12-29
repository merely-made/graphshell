# Graphshell

Graphshell is the experimental host layer of the Merely stack: the contract
between an application that presents other applications (a host) and an
application that can be presented (a guest), together with the shared host
libraries and resident assembly built on
[Cambium](https://github.com/merely-made/cambium) and
[Scenograph](https://github.com/merely-made/scenograph).
[Mere](https://github.com/merely-made/mere) supplies the linked-data engine,
and applications such as [Turnstone](https://github.com/merely-made/turnstone)
sit on top.

For end-user resident browsing and sharing, see
[Browse and share a mere in Djinn](host/ports/mere-resident/mere-graph.md).

The repository has two Cargo workspace roots with strictly one-way boundaries.

## Contract root (`crates/`)

The presentation root of the stack: zero dependencies on Mere, Cambium, or
`host/`.

| Crate | Role |
| --- | --- |
| `chirograph` | Carrier-neutral projection messages by which an endpoint offers a scene, resource, or action |
| `hest` | Shared command menus, palette sessions, and command IDs |
| `graphshell-endpoint` | Application endpoint traits, `stdio` / `local` / `network` carriers, and native `mere:script@0.1.0` values from upstream `wit-bindgen-rust` |
| `graphshell-client` | Transport-independent client state: snapshots, diffs, resume, and resource cache |
| `script-wire`, `script-witgen` | Local value codec, blocking transports and adapters over upstream declarations. [Conformance and wRPC replacement](design_docs/graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#what-still-uses-the-two-crates) |
| `tinct` | Perceptual (OKLCH) seed-to-palette derivation and contrast-gated syntax palettes |
| `vector-sheet` | Versioned vector sheet returned by a guest block for host painting |

## Host root (`host/`)

Composes Cambium, Scenograph, Mere's graph crates, Emblem (`emblem`,
`pictograph`), and Distillery.

| Area | Packages |
| --- | --- |
| `crates/views/` | `mere-view`, `mere-overmap`, `sheet-leaf`, `graphshell-dramatis-pane`, `graphshell-wasi-pane` |
| `crates/canvas/cartography` | `mere-cartography` (graph canvas and shipped backdrop studies) |
| `crates/graphshell/` | `graphshell-door`, `graphshell-host`, `graphshell-rdf-trail`, `graphshell-client-tests` |
| `crates/incipit`, `crates/platen/platen` | `incipit` (`incipit-graph`, `incipit-session`), `platen` |
| `crates/script/` | Wasmtime/WIT component hosts (`app-host`, `authority-host`, `block-host`, `block-adapter`, `document-host`, `mod-host`, `wasi-host`, `wasi-artifact`, `guest-build`, `guest-sandbox`), `mod-targets`, `command-packs` |
| `crates/system/` | `djinn-testkit`, `mere-fetch` (`mere-ipfs-reader`), `mere-registry`, `settings-wit`, `smolweb-gateway`, `ux-events` |
| `ports/` | `mere-resident` (resident assembly), `mere-moot`, `mere-cli` (`mere` query/serve CLI), `mere-panel` |

## Depending on it and building

Family repositories pull packages from either workspace root via git on `main`
(`Cargo.lock` is untracked; inspect recorded resolutions with
`house resolved show <commit>`):

```toml
incipit = { git = "https://github.com/merely-made/graphshell.git", branch = "main" }
cambium = { git = "https://github.com/merely-made/cambium.git", branch = "main" }
```

Requires stable Rust (`rust-toolchain.toml`) with `wasm32-unknown-unknown` and
`wasm32-wasip2`:

```sh
cargo test --workspace
cargo check --workspace --all-targets --manifest-path host/Cargo.toml
prek run port-boundaries --all-files
```

## Documentation and license

- Design index: [`design_docs/DOC_README.md`](design_docs/DOC_README.md) and the
  [hosting contract](design_docs/graphshell_docs/technical_architecture/2026-12-06_hosting_contract.md).
- Sibling homes: GUI toolkit in `cambium.git`, scene engine in
  `scenograph.git`, linked-data engine in `mere.git`, browser app and MCP
  bridge in `turnstone.git`.
- Licensed under MPL-2.0 ([`LICENSE`](LICENSE)).

---

*This readme is periodically refreshed with an automated workflow. I edit as needed but take it with a grain of salt!*
