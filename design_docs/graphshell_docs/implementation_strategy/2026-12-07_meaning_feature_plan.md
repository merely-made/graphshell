# Meaning behind its own cartography feature

**Status:** landed 2026-12-07 (M1–M3). M4's Woodshed record follows the push.
**Implementer:** Claude, at Mark's request (originally planned for Codex).
**For:** Woodshed's practice suggestions plan requires a default build with no
`esp` crate (`merely-made/woodshed`,
`design_docs/2026-12-04_practice_suggestions_plan.md`, Qualification). The
only path left is `woodshed-views → mere-cartography (canvas) → esp`.

## Goal

`mere-cartography` with `canvas` and without `meaning` compiles with no `esp`
dependency. The Meaning channel, semantic canvas search and the similarity
field bridge move behind a new `meaning` feature. Every Graphshell consumer
that has Meaning today turns the feature on, so their behaviour doesn't change.

## Decisions

- **meaning-feature D1 (Mark, 2026-12-07):** take ESP out of the default
  Woodshed build by moving the Meaning channel out of cartography's `canvas`
  feature, instead of loosening Woodshed's condition or putting Woodshed's
  stage canvas behind a feature.
  Links: area canvas · plans cartography features · summary Meaning, canvas search and the similarity field bridge sit behind a `meaning` feature, and `canvas` no longer pulls in esp.

## Findings (2026-12-07, graphshell `769f7b0`)

1. `host/crates/canvas/cartography/Cargo.toml`: `canvas` lists `"dep:esp"`
   (twice). `meaning-gpu = ["gpu", "esp/bert-wgpu", "esp/index-burn-wgpu"]`.
   `gpu` does not need esp.
2. esp is used only in `src/canvas/meaning.rs`, `meaning_job.rs`,
   `meaning_lane.rs`, `meaning_model.rs` and `meaning_device.rs` (both already
   `meaning-gpu`), `field_bridge.rs` and `canvas_search.rs`, plus
   `src/canvas/tests/meaning*`.
3. Outside those files the canvas touches Meaning through:
   - `src/canvas.rs:174-183`: `canvas_search`, `field_bridge` and their re-exports.
   - `src/canvas.rs:297-311`: `meaning`, `meaning_job` and `meaning_lane`, and the `pub use meaning::{…}` line.
   - `src/canvas.rs:854`, the `meaning: meaning::MeaningState` field, set in `lifecycle/construction.rs:341`.
   - `member_lifetimes.rs:15`, which calls `self.meaning.forget_graph()`.
   - `frame/render_loop.rs:103` (`sync_meaning`) and `:516` (`meaning_pending`).
   - `physics_catalog.rs:383-384`, `:414` and `:441-442`, and `roles.rs:216-217` and `:244`, which call `refresh_meaning`, `with_meaning(…, self.meaning.snapshot())` and `built_from`.
   - `channels.rs:375`, `with_meaning`.
   - `law_inputs.rs:204-212`, `with_meaning`, which takes `Option<&MeaningSnapshot>`.
4. With no snapshot, `with_meaning` gives the laws no Meaning groups, and
   Meaning grouping falls back to site (`law_inputs.rs:203`). So a canvas
   without the feature still accepts a `groups.meaning` spec. It just groups
   by site.
5. `PhysicsKindSource::Meaning` lives in seiche. It has no esp dependency
   and stays as it is.
6. No crate outside cartography in this repository names the Meaning,
   canvas search or field-bridge API (searched for `CanvasSearchSurface`,
   `set_meaning_engine`, `*_similarity_field`, `MeaningEngine`, `meaning_*`).
   Cartography's own `tests/meaning_*.rs` are already `meaning-gpu`.
7. Graphshell crates that turn on `canvas`:
   - `host/crates/views/mere-view` (`front-canvas` and its Cartography feature list).
   - `host/crates/graphshell/graphshell-host` (`board`, and the lists at lines 116 and 139).
   - `host/crates/views/sheet-leaf` (its optional Cartography dependency).

   Outside the repository, `merely-made/merelyllc.com` (`Cargo.toml` and
   `crates/repo-graph`) and `merely-made/woodshed` depend on mere-cartography.

## Phases

### M1. The feature

In `host/crates/canvas/cartography/Cargo.toml`:

```toml
# Illustrative.
canvas = [ …as today, without "dep:esp"… ]
# The Meaning channel (lexical by default), semantic canvas search and the
# similarity field bridge. Off, Meaning groups fall back to site.
meaning = ["canvas", "dep:esp"]
meaning-gpu = ["meaning", "gpu", "esp/bert-wgpu", "esp/index-burn-wgpu"]
```

**Done when:** the manifest has `meaning`, `canvas` no longer names esp, and
`meaning-gpu` implies `meaning`.

### M2. Gate the code

- `src/canvas.rs`: put `canvas_search`, `field_bridge`, their re-exports,
  `meaning`, `meaning_job`, `meaning_lane` and the `pub use meaning::{…}` line
  under `#[cfg(feature = "meaning")]`.
- Add a private `src/canvas/meaning_off.rs`, under
  `#[cfg(not(feature = "meaning"))]`. It holds a zero-size `MeaningState` with
  `snapshot() -> Option<&MeaningSnapshot>` (always `None`) and a no-op
  `forget_graph()`, a field-less `MeaningSnapshot` that is never built, and on
  `Canvas` the crate-private `refresh_meaning() -> bool` (`false`),
  `sync_meaning()` (no-op) and `meaning_pending() -> bool` (`false`). Mirror
  only the signatures the call sites in Finding 3 use. `built_from` is
  `#[cfg(test)]`, so gate those lines the same way. Write the bodies in
  `law_inputs::with_meaning` so they need no field of `MeaningSnapshot`: under
  `not(feature = "meaning")`, `with_meaning` returns `inputs.with_meaning(None)`.
- The public Meaning API (`set_meaning_engine`, `meaning()`, `meaning_runs()`,
  `meaning_backend()`, `set_meaning_affinity()` and the rest) exists only
  with the feature. Don't add public stubs.
- `physics_catalog.rs:130`: show the `("meaning", "By meaning")` row only with
  the feature. A saved spec or form that names `meaning` still parses and
  groups by site (Finding 4).
- Tests: gate `src/canvas/tests.rs`'s `mod meaning;` and the Meaning tests in
  `tests/grouped.rs`, `tests/binding.rs` (the `PhysicsKindSource::Meaning`
  case), `tests/physics_form.rs:500` and `tests/host_lifetimes.rs:56` on
  `feature = "meaning"`. `meaning_topics.rs` is plain data and stays.

**Done when:** each of these passes:

- `cargo check -p mere-cartography --no-default-features --features canvas,physics-engine`
- `cargo check -p mere-cartography --features meaning`
- `cargo check -p mere-cartography --features meaning-gpu`
- `cargo test -p mere-cartography --features canvas,physics-engine`
- `cargo test -p mere-cartography --features meaning`

Also, `cargo tree -p mere-cartography -e normal --no-default-features --features canvas,physics-engine -i esp` reports that esp is not in the graph.

### M3. Keep today's consumers whole

- Add `cartography/meaning` beside each `cartography/canvas` in Finding 7
  (mere-view, graphshell-host) and to sheet-leaf's features list.
- Check `merely-made/merelyllc.com`. If it turns on `canvas` and reads
  Meaning, canvas search or the field bridge, add `meaning` there and note it
  in Progress. Don't push there without recording it here first.
- Woodshed changes nothing. It keeps `features = ["canvas", "physics-engine"]`.

**Done when:** `cargo check` passes for mere-view, sheet-leaf and
graphshell-host with their default and `board` features. In a Woodshed checkout
on its graphshell pin, after `cargo update -p mere-cartography`,
`cargo tree -p woodshed-genet -e normal -i esp` prints nothing. Record
that output in this plan's receipt file and in Woodshed's practice suggestions
plan, Qualification section, where the zero-ESP condition is still listed as open.

### M4. Docs

- Update this plan's `DOC_README.md` entry to landed.
- In cartography's `Cargo.toml` comments, `canvas` stops mentioning Meaning
  and `meaning` describes it (M1).
- Set this plan's Status to landed, with the commit.

**Done when:** the index entry and this plan's Status both name the landing commit.

## Not here

- Splitting esp's featureless `embed` core into its own crate.
- Any change to the Meaning channel's behaviour, the lexical engine or the model engine.
- Woodshed's other ESP path. `audio-stems` uses esp for stem separation and is not in `woodshed-genet`'s tree.

## Progress

- 2026-12-07: plan written.
- 2026-12-07: M1–M3 landed. Code notes beyond the plan:
  - `meaning_off.rs` is mounted as `canvas::meaning` when the feature is off, so call sites stay the same.
  - `kind_options()` drops the Meaning row when the feature is off. That covers the Kind, Groups and group-partition pickers.
  - `profile_choice_changes_only_law_and_overlays_and_unknown_is_atomic` picks Degree for groups when the feature is off.
  - `tests/grouped.rs` keeps its non-Meaning rows and drops its Meaning rows when the feature is off.
  - M3 turns `meaning` on for mere-view `front-canvas` and graphshell-host `board` and `mere-host`. It doesn't for sheet-leaf (theme only), mere-view `gloss` or graphshell-host `link-inspection`, since none of them reads Meaning.
- Checks: `cargo test -p mere-cartography --lib`, with `canvas,physics-engine`, gave 754 passed. With `meaning` added it gave 785 passed. In both runs the only failure was the GPU-only cull test, which has no adapter in the container. `cargo check` passed for `meaning-gpu`, mere-view `front-canvas`, graphshell-host `board,mere-host` and sheet-leaf `surface-theme`. `cargo tree -i esp` without `meaning` reports that esp is not in the graph.
