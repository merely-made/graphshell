# Graphshell audited code: keepers and cruft

Dec 20, 2026 · @Mark

## The short version

More than 8,000 of the flagged lines are plain cruft, about 4,300 more turn on three calls of yours, and four pieces are worth more than either audit said.

This covers both audits of Graphshell: the cloud audit at `fa0bcbc`, and items G1 to G15 of the brief in Turnstone’s `design_docs/2026-12-20_dead_code_audit_brief.md`. Code was read at `b4d8455`. Turnstone, Knot, Isocosm, Cleromancy, Woodshed, Mere and Cambium were searched at `main`. Nothing was changed.

| The best of it | Why it is worth more than the audits said |
| --- | --- |
| Diagnostics engine in `mere-registry` | The bounded queue, the start-to-finish watchdogs and the per-channel sampling are sound. They look dead because no binary installs a receiver, so the mod loader’s failure events are dropped today. |
| `graphshell-host/src/live_view.rs` | A saved view that pins a history cursor. Pane workspace plan W2 and W6 ask for that record. |
| `incipit::roster::build_subgraph_rows` | It takes plain rows. Synthesis P4’s Subgraphs tab can call it now from `SessionSubgraphs`, without `GraphTree`. |
| The rule set in `forme/pressure.rs` | The only per-origin budget for idle presentations in the repos searched. The code dies with `GraphTree`. The rules are what W1 needs. |

The cruft is led by the parked `GraphTree` stack in forme, the old-shell channel catalogue in the registry, and the card half of the roster. The Delete section lists all of it with sizes.

One deletion the cloud audit proposed would break behavior: the `binding` field on `ContactRecord` has to stay.

## Where the audits are wrong

Nine findings do not hold once the app repos and the surrounding code are read.

| Finding | Source | What the code shows | Consequence |
| --- | --- | --- | --- |
| 334 public items are unreferenced | Cloud audit | 130 are named in an app repo. 204 are not, and 168 of those have no use in another Graphshell crate either. | Work from the narrowed list, `unreferenced-after-app-search.tsv` in the project files. |
| Most leaf crates have no consumer | Cloud audit | Turnstone, Knot, Cleromancy or Woodshed consume every one except `ux-events` and `mod-targets`. | Two unconsumed crates, both kept on purpose. |
| `ContactRecord.binding` is never read and can go | Cloud audit | The field lets a version 1 invitation parse, so it gets the “invite again” refusal. The struct denies unknown fields, so removing it turns that refusal into a parse error. | Keep it. Silence the warning with a comment that says why. |
| About 200 of 247 link hit-test lines can go | Cloud audit | True of the code, but cartography’s tests call `link_hit_test`, `link_hit_test_segments` and `visible_link_appearances`. | Repoint those tests to the `_mapped` forms first. |
| `ux-events` test helpers never compile | Cloud audit | They compile under `cfg(test)`. Only the `test-utils` feature named beside it does not exist. | Drop the feature name from the `cfg`. |
| Two ignored `Result`s in `mere_host.rs` | Cloud audit | Both are in test code. | Low priority. |
| `install_global_sender` is dead and can go | Cloud audit | Nothing installs any receiver for the global `emit_event`. The mod loader’s 9 events are counted as lost. | The missing call is the defect. See Wire up. |
| About 200 unreferenced lines in `roster.rs` | Brief, G7 | About 650: the whole detail and card half. | A larger cut, after its content is carried over. |
| The Subgraphs tab waits until Turnstone holds a `GraphTree` | Synthesis plan D5, D51 | `build_subgraph_rows` takes `SubgraphRowInput` rows and never touches `GraphTree`. | Amend D5 and D51. The brief’s decision 1 recommends the same. |

## Wire up: dead because a call is missing

Three pieces are unused only because the code that should call them was never written.

| Code | What is missing | What to do | Done when |
| --- | --- | --- | --- |
| A receiver for `emit_event`, in `registry/src/diagnostics/emit.rs` | `install_global_sender` has zero callers, and `scoped_thread_sender` is called only in tests. The mod loader’s 9 `emit_event` sites (load failed, quarantined, rolled back) land in the lost-events counter. | Hand the mod loader a `DiagnosticSender` from its host, the way Djinn injects one. That fits pane plan W0, where a registry belongs to a workspace and not to the process. Then delete `install_global_sender`. | A mod that fails to load in Turnstone shows in its diagnostics view, and `uninstalled_loss()` stays at zero. |
| The watchdog engine: `observe_channel_event`, `sweep_invariants` | Nothing feeds it. Its default invariants watch `protocol.resolve` and verse sync channels that nothing emits. | Keep the engine. Feed it from the receiver above. Register each invariant where its channel is declared. | One invariant on a live channel fires in a test that withholds the finishing event. |
| `incipit::roster::build_subgraph_rows` | Synthesis P4’s Subgraphs tab was waiting on `GraphTree`. | Call it from Turnstone’s roster view, with rows built from `SessionSubgraphs` in `mere-view`. | The Subgraphs tab lists the session’s subgraphs beside Links and Fields. |

The first row matters most. The loader still returns its errors to its caller, but the event trail (load, quarantine, rollback) reaches a receiver only in tests.

## Keep: a plan or a live path needs it

Thirteen flagged pieces stay, each for a reason that can be checked.

| Code | Lines | Who needs it | Condition |
| --- | --- | --- | --- |
| `graphshell-host/src/live_view.rs` (`LiveViewRecord`, `LiveViewCursor`) | 434 | Pane plan W2: “Opening a saved version must not resolve to the latest revision”. W6 saved views. | Stays parked behind its feature. W6 starts from this record. If W6 picks another record, delete it then. |
| `mere-view/src/gloss.rs`, outline half (`build_outline_snapshot`, `cap_outline_rows`, `project_outline`) | 340 | Graph view curation plan U6, the hostless outline. | Keep. Split it from the minimap half, which goes. |
| `forme/lens.rs` `ProjectionLens` | 59 | U6 P2 names it for the nesting axis. | Move it out of forme before the parked modules go. Its `primary_edge_families` returns old string tags. Re-key it to the live family `TermId`s when U6 P2 is built. |
| `forme/subgraph.rs`, `arrangement.rs`, `forme_document.rs` | 878 | Live: `SessionSubgraphs` in `mere-view` and the roster use them. | Not parked. They stay when the rest of forme goes. |
| `roster.rs` row half (`build_node_rows`, `build_link_rows`, `build_field_rows`, `RosterTab`) | 450 | Live in Turnstone’s roster view. Synthesis P4. | Keep. |
| `script/mod-targets` | 359 | Mod projects plan MP8. `decisions.toml`: Turnstone asks it once a target first loads mods. | Keep. Its first caller arrives with that work. |
| `system/ux-events` probes and observer | 1,084 | Kept by engine split D39. The command surfaces plan builds on it. | Keep. That plan also says `ActionDispatched` has the wrong shape, so reshape the event when the plan’s observation work starts. |
| `mere-fetch` `IrohFetcher` | 270 | An alternative blob backend with its own tests. Modular backends are the stated design. | Keep. |
| `ContactRecord.binding` | 1 field | The version 1 invitation refusal. | Keep, with a comment. |
| Cartography member history (`navigate_member`, back, forward) |  | Synthesis D13. Turnstone calls it. | Keep. `member_visited` has no caller and can go. |
| `graphshell-host::field_inspection` |  | Synthesis P0 and P4. Turnstone calls it. | Keep. |
| `resident_mere_fixture` (`retained_persona`, `retained_host`) |  | Tests, and the `test-fixtures` feature that Turnstone and Knot enable. | Keep. Gate both under that feature so the warning stops. |
| chirograph `KNOT_*` constants |  | Knot and Turnstone use them. | Keep. They are app-specific names inside the carrier-neutral contract, which is a naming question for another day. |

## Merge or replace

Nine cases have two versions of one thing. The merge rules come first because that copy can produce wrong results, where the rest only cost reading time.

| Repeated code | Copies | Best version | What to do |
| --- | --- | --- | --- |
| Resource merge rules | `incipit/session/src/merge_rules.rs` (290 lines) and Mere’s `pandect/src/merge_rules.rs` (165). `merge_resource_properties` also exists twice. Both files claim a fix in one fixes both, which stopped being true. | Mere’s copies for the resource rules. | Have `incipit-session` call Mere’s. Keep only the surface rules in Graphshell. Done when one test of a resource conflict runs through both merge-in and Compose against a single rule. |
| Roster detail cards (`FacetCard`, `NodeDetail`, `LinkCard`, nine `build_*_facet_card`) | One model in `roster.rs`, and Cambium’s `SurfaceRecord` with `DetailSection` and `SurfaceActions`. | Cambium’s, by synthesis D7. | Replace. The old cards still say what each subject’s detail shows and which actions it offers. Carry that list into the P4 detail builders, then delete the old model. |
| Eviction policy in `forme/pressure.rs` | One, tied to `GraphTree`. No live equivalent. | The rules: a warm budget overall, a warm budget per origin, exempt origins, advice instead of forced demotion. The furnace in `incipit-session` already forgets cached content with the same propose-then-apply shape. | Rewrite over plain rows when pane plan W1 is built. Make the two budgets (100 and 20 today) settings. Put a pointer to the file’s last commit in W1 before forme is cut. |
| One-card scene | 20 offers in 16 host files, 8 in contract crates, 7 in Turnstone, 5 in Isocosm, 2 in Knot, 2 in Cleromancy. | `card_snapshot(session, label, card_bytes)` in `mere-resident/src/resident_status.rs`. | Move it into chirograph, which already depends on sceno and scenotime. Replace the inline copies repo by repo. |
| Six renamed functions that kept the old name | See the table below. | Yours to pick per pair. | One name per operation across all repos. The old name is often the more used one, so finishing a rename is a cross-repo edit. |
| Touched-node match on `CapturedDelta` | `rdf/refresh.rs` and `graph/revert/touched.rs`, about 33 arms each. | Both are exhaustive on purpose, so a new edit kind must say what it touches. | Add one `CapturedDelta` method that returns the touched ids. Both callers map over it. The exhaustive match then lives in one place. |
| `block-host` and `authority-host` | Two crates. Engine split D52 ruled them features of `app-host` on 2026-11-09. | As ruled. | Merge in one pass with Turnstone and Woodshed, which name both crates by package. |
| `SavedGraph` and `SessionGraphV1` | `SavedGraph` in `mere-overmap` carries relations as string triples. 12 uses, none in an app. | `SessionGraphV1`. | Leave it to the one-graph-source work that already owns it. |
| `hex` 16 times, `now_ms` 14 times | Spread over the host crates, and again in every app repo. | Passing `now_ms: u64` in, as `memory_levels` does. | Dedupe inside each crate. A shared crate for two one-line functions costs more than it saves. |

| Old name | Uses, Graphshell / apps | New name | Uses, Graphshell / apps |
| --- | --- | --- | --- |
| `find_assertion` | 8 / 6 | `find_semantic_statement` | 70 / 7 |
| `find_held_assertion` | 7 / 11 | `find_held_semantic_statement` | 13 / 1 |
| `append_node_properties` | 34 / 2 | `append_shown_properties` | 4 / 0 |
| `add_node_classifications` | 9 / 0 | `add_shown_classifications` | 4 / 0 |
| `bear_nested` | 1 / 2 | `set_node_nested` | 4 / 0 |
| `visible_link_appearances_with_assertion_hides` | 7 / 0 | `visible_link_segments_with_assertion_hides` | 5 / 0 |

## Delete

More than 8,000 lines have no caller in any of the seven repos and no plan behind them. Line counts are approximate and include each item’s own tests.

| Code | Lines | Why it is cruft | Do first |
| --- | --- | --- | --- |
| Parked forme modules: `tree`, `topology`, `nav`, `layout`, `member`, `query`, `reconciliation`, `parity`, `pressure`, `store`, and `tests/forme_property_tests.rs` | 5,000 | The file header calls them parked and pending removal. `mere-view` calls `GraphTree` superseded. `parity` only compares against egui\_tiles. `store` writes files from inside the library, which pane plan W0 and W6 rule out. | Move `ProjectionLens` out. Record the pressure rules in W1. Amend synthesis D5 and D51. |
| Registry catalogue: 245 of 253 `CHANNEL_*` constants, `catalog.rs`, `phase3a.rs`, `phase3b.rs`, the `phase*_required_channels` tables, the default invariants, the six `_global` wrappers | 1,600 | Channel names from the old shell that nothing emits. `DiagnosticsRegistry::default()` loads all of them into `mere-resident`, its one live user, which then registers the single channel it uses. The `_global` wrappers assume one registry per process. | Move the 8 `CHANNEL_MOD_*` constants and their descriptors beside the mod loader. Make `default()` empty. |
| Roster card half: `RosterSubject`, `FacetSubject`, `NodeDetail`, `LinkCard`, `SubgraphCard`, `FieldDetail`, `FacetCard`, `FacetAction`, `RosterDetail`, `RosterSnapshot`, the `build_*_detail` and `build_*_card` functions, `RELATE_PICKER_KINDS` | 650 | No caller in any repo. Cambium’s `SurfaceRecord` replaced the model. | Carry its content over, as under Merge or replace. |
| `mere-resident/tests/residue/mod.rs` | 437 | No test target includes it. The tests include `residue_verdict`, a different module. |  |
| `ux-events/src/command_surface_telemetry.rs` | 297 | A counter sink for the old shell’s command bar, omnibar and palette, dated 2026-04. No caller. Medium confidence: confirm the command surfaces plan does not want its snapshot shape. |  |
| Link hit-test wrappers: `self_link_hit_test*`, `links_in_rect`, `links_in_rect_segments`, `link_overlay`, the `_with_assertion_hides` forms, then `link_hit_test`, `link_hit_test_segments`, `visible_link_appearances` | 200 | The live path is the `_mapped` pair, which tests in screen pixels and includes responsive paths. The world-space forms would miss under zoom or tilt. | Repoint the three test-only callers. |
| `incipit-graph` forwarders: `dissolve_remove_node_collect_traversals`, the five classification shims, the `replay_*_by_ids` forms, `set_edge_semantic_predicate`, `get_node_mut`, `facets_mut`, `LogIdAsString` | 150 | Thin wrappers whose logic `apply.rs` now inlines. `LogIdAsString` is an rkyv adapter from before persistence moved to Mere. | Repoint four tests. |
| `platen` `build_document_scene` | 140 | A one-line wrapper over `layout_document` with no caller. | Remove its README rows and the default `document-layout` feature with it. |
| `gloss.rs` minimap half: `MinimapFit`, `minimap_backdrop_scene`, `minimap_node_size`, `gloss_sections`, `theme_rgb_css` | 120 | Turnstone’s swatch pane presets over `Canvas::minimap_geometry` replaced it. |  |
| `identity_ui.rs`: `PICKER_START_ENV`, `picker_start`, `with_picker_start`, `shown_field` | 30 | Left from the SSH picker removed on 2026-12-06. `with_picker_start` is a public constructor that sets a field nothing reads. |  |
| `mere_host.rs` `relation_kind_label` and `begin_session`, `carriage_host.rs` `ceilings`, `app_broker.rs` `serve_app_connection` | 40 | A private duplicate of a live label function, a wrapper, a stored field nothing reads, and a wrapper only tests call. | Put `serve_app_connection` under `cfg(test)` instead of deleting it. |
| `tag_node_by_url`, `untag_node_by_url`, and 31 public cartography items with no reference anywhere, among them `clear_arrangement`, `from_search`, `seed_node_body`, `dynamics_bars`, `field_at_screen`, `nudge_focused_screen`, `member_visited` |  | Zero uses in Graphshell or the five apps. The full list is in `unreferenced-after-app-search.tsv`. | Search the two unmerged synthesis branches. See Limits. |
| The other compiler-dead items and 48 unused imports |  | Rustc reports them. Nothing above depends on them. |  |
| 34 unused workspace dependency entries in `host/Cargo.toml` and 4 in the contract workspace |  | Both audits report them. I did not re-run Cargo to confirm. |  |

## Your calls

Three calls decide about 4,300 more lines, and three smaller ones set a direction.

| Call | What is there | My recommendation | If you go the other way |
| --- | --- | --- | --- |
| Living backdrops in cartography | Four ambient sims (game of life, n-body, particle life, sand), 1,084 lines, plus eight `load_*` demo methods with seeds and sizes written in. No app calls any of them. The physics catalog plan rules the sims out, and the scenograph engine plan does not carry them. | Cut both. They work, but no plan wants them, and git keeps them. | Keep the sims, still cut the eight methods, and add one `load_ambient(preset)` entry with presets as data and their parameters as settings. |
| Clips as graph nodes | `write_clip_node` in `graphshell-host/src/clip.rs`, 128 lines behind a `clip` feature with no caller. The live clip path is Knot’s clip editions and `KNOT_CLIP_INSERT_SCHEMA_V2`. | Cut. | Keep it if a clip should be able to land as a graph node with Knot out of the loop. Then it needs a caller and a plan line. |
| Probe crates in `host/testing` | Seven crates, 5,278 lines, outside the workspace and never built. The guest runtime plan cites five of them as evidence. | Keep `guest-runtime-p7` (2,295 lines) while the plan calls it the working second route. Cut the other six. Before that, move the source notes the plan cites from the p1 to p4 READMEs into the plan’s receipts file, as `DOC_POLICY` asks. `wasmtime-async-p1` is cited nowhere. | Leave them. They cost reading time and nothing at build. |
| What feeds the Subgraphs tab | Synthesis D5 and D51 name `GraphTree`. The brief asks this as its decision 1. | `SessionSubgraphs`. It is what makes the 5,000-line forme cut possible. | Unpark `GraphTree` and delete only `parity`, `pressure`, `reconciliation`, `query` and `store` (1,800 lines). |
| Which name wins in each renamed pair | Six pairs, in the table under Merge or replace. | The new name, on my guess that each rename was made to match the model. `append_node_properties` is the costly one at 36 call sites. | Revert a rename where the old name reads better to you. Either way, one name per operation. |
| How the mod loader reaches a diagnostics receiver | Injected sender, or a process-wide install at start. | Injected, to match Djinn and pane plan W0. | Call `install_global_sender` once in each binary. Smaller change, but it keeps one registry per process. |

## Limits, and what must be true before deleting

No deletion here has been tried, and two branches that could still use this code were out of reach.

| Limit | What it means | Done when |
| --- | --- | --- |
| Turnstone’s `synthesis-merge` and Graphshell’s `synthesis-lifts` are local branches that are not on the remotes | The brief says the synthesis work in progress lives there and to search them again before removing anything. A name with zero uses on `main` can still be used there. | A whole-word `git grep` for each name to delete comes back empty on both branches, or both branches have absorbed `main`. |
| Nothing was built after a removal | Each cut can break a consumer that a text search missed. | `host` builds on default features, and Turnstone (default and `full-services`), Knot, Woodshed, Cleromancy and Isocosm build against it. |
| Uses were counted as whole-word text matches in `.rs`, `.toml`, `.md`, `.wit`, `.lua`, `.js` and `.ts` files | A common name, or a name that only a doc mentions, reads as used. The 204 unused public items are a floor. | Not needed for the cuts listed above. Each was read, not only counted. |
| Djinn, Armillary, Dramatis and Eidetic were not searched | A public item could have a caller there. | The same `git grep` in those repos for the public names being cut. |
| Some groups were counted and not read | Zero-use public items outside cartography: 33 in `incipit-graph`, 26 in `incipit`, 12 in `mere-resident`, 6 in `mere-fetch`, 5 in `guest-sandbox`, 3 in `graphshell-client`, 2 in `scenotime`. Also the custody projection fixture (brief G11), and the brief’s Mere, Cambium and Turnstone items. | Each is read against its callers and plans the way the cases above were. |

Seen in passing: `rendered_link_segments()` rebuilds every link’s geometry on each pointer event, which is worth measuring on a large graph.
