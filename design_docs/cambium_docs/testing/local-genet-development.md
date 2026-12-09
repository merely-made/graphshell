# Local Genet development

**Revised 2026-12-08 against graphshell host code:** rewritten for Cambium's
home in Graphshell and for the branch-tracked, lock-free build rule (D139).
The Mere-rooted redirect procedure and the dated 2026-09 adoption records
moved to the
[receipts file](../../archive_docs/receipts/local-genet-development_receipts.md).

## Current state

Cambium's manifests name the Genet seam crates through `host/Cargo.toml`'s
`[workspace.dependencies]`. Every Genet row is `genet.git` at
`branch = "main"`. There is no pinned revision and no tracked `Cargo.lock`
(D139, 2026-11-12, `Code/AGENTS.md`), and scripts and hooks omit `--locked`. An
ordinary build therefore takes whatever Genet has pushed to `main`. A local
redirect is needed only for Genet changes that are not pushed yet.

Turnstone's standalone Graphshell web host
(`turnstone/ports/graphshell/web/Cargo.toml`) is a separate workspace that
names Genet and Netrender on its own rows. Check it when a Genet seam change
reaches the web host.

The Roboto face the removed `genet_web_smoke` example used is at
`host/testing/assets/fonts/Roboto-Regular.ttf`.

## Redirecting to a local Genet checkout

Graphshell has no committed procedure for this (checked 2026-12-08). The
repository has no `.cargo/` directory, no `config.toml.example` and no
`cargo_mode.py`. Those stayed in Mere (`mere/.cargo/config.toml.example`,
`mere/scripts/cargo_mode.py`) and act on Mere's workspace. Comments in
`host/Cargo.toml` still refer to "the gitignored `.cargo/config.toml` patch",
but this repository's `.gitignore` does not list `.cargo/`.

**Open, 2026-12-08:** where Graphshell's local redirect lives, and whether it
gets Mere's explicit-mode launcher or a plain ignored config. Until that is
ruled, a redirect here is a machine-local, uncommitted Cargo config, and it must
not be committed.

Whatever carries the redirect, these rules are Cargo behaviour and still hold:

- A patch table that redirects a git source must name **every** package the
  graph pulls from it. Otherwise half the family resolves from the git checkout
  and half from the working copy, and one crate present twice is a type error,
  not a resolution failure.
- No workspace member may appear in it. Patching a git or crates.io source at a
  path that is also a workspace member is a hard lockfile collision. That rules
  out `cambium`, `cambium-rootstock`, `cambium-winit`, `cambium-a11y`,
  `cambium-desktop`, `cambium-web`, `mandrake`, `meristem`, `sprigging`,
  `sheet-leaf`, `backstep`, `workbench`, `mere-surface-api` and the other
  members listed in `host/Cargo.toml`.
- `genet-parley` is one of the `genet.git` packages and is redirected with the
  rest. There is no separate crates.io parley patch row any more.
- Netrender must come from one source as well. A local Genet build cannot
  establish that the pushed Genet and Netrender agree.
- Keep redirects out of inherited configuration. `Code/.cargo/config.toml`
  carries no `paths` overrides for this reason, and an ordinary build must not
  pick up a machine-local redirect from a parent directory or the Cargo home.

A change that needs the redirect is ready to push only after the matching Genet
change is on Genet's `main`.

## Checking what resolved

Inspect resolved package sources (`cargo metadata` or `cargo tree`) and
confirm each Genet and Netrender package has one source. `house resolved show
<commit>` gives the lock a past commit resolved, and `--write` restores it for
a `--locked` rebuild.

## Practice kept from the 2026-09 adoptions

- A long Git checkout preparation is not a failed resolution. Let a
  progressing checkout finish before diagnosing the resolver.
- Matching hashes at the end of a run do not show that source was stable
  during it. Record source mtimes as well, and classify a changed timestamp
  even when the final bytes match.
- Unchanged source does not establish an unchanged dependency cone. After a
  merge, compare the cones and rerun the affected tests.

## Related gap

Rootstock does not place retained leaf fragments. The finding, first recorded
here on 2026-09-16, now lives in the
[architecture doc](../technical_architecture/2026-09-03_cambium_architecture.md#surface-and-fragment-lifetime).
