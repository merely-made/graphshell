# Licenses in this repository

[Source notices by file](SOURCE-NOTICES.md)

**This repository: MPL-2.0.** For the licensing policy, see the
[license posture brief](../mere/design_docs/2026-08-22_license_posture_brief.md)
of 2026-08-22 (mere `design_docs/2026-08-22_license_posture_brief.md`). The
full text is in [`LICENSE`](LICENSE).

This file is the provenance ledger. It is the authority for what the relicense
tool (mere `scripts/relicense_headers.py`) skips: the backtick-quoted paths in
the **Retained licenses** table are never touched. Provenance comes before
license: a file gets Exhibit A only if Mark wrote it.

## Retained licenses

Third-party code keeps its own license and its own notices. Nothing here is
relicensed, and nothing here receives a Merely copyright line.

| Path | License | Upstream | Notice files |
|---|---|---|---|
| `host/testing/assets/fonts/Roboto-Regular.ttf` | Apache-2.0 | Roboto 2.137, Copyright 2011 Google Inc. | Embedded name table; [license text](https://www.apache.org/licenses/LICENSE-2.0) |

Cartography still uses Roboto for its backdrop receipt. The dialog fork,
Pelt's example resources and the Xilem-derived toolkit sources moved with
their notices to [Cambium's provenance ledger](https://github.com/merely-made/cambium/blob/main/LICENSES.md).

## Published grants that arrived with a crate

A published version keeps the grant it shipped with, permanently; MPL-2.0
reaches it at its next functional bump, per the sweep plan's invariant 8.

| Crate | Path | Published version's grant | In-tree notice files |
|---|---|---|---|
| `tinct` | `crates/tinct` | 0.1.2, MIT OR Apache-2.0 | — (deleted by Mark's ruling, `642ca2d7`, 2026-09-24) |
