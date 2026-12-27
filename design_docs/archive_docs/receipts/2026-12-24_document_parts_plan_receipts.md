# Document parts checks

For the [implementation plan](../../graphshell_docs/implementation_strategy/2026-12-24_document_parts_plan.md).
Detailed captures stay local in `Code/testing/turnstone/document-parts`.

## 2026-12-26 · contracts and delivery

- 2026-12-26: D17–D21 recorded during integration. Chirograph passed six
  document tests, including 100,000-part paging. The six supplied-reader
  tests passed against the local contract. Inker `b16be1848` passed the
  clip selection, metadata and pixel checks. Graphshell's native Co-op
  suite passed with three loopback guests; this does not establish browser
  or separate-machine delivery.
- 2026-12-26: Graphshell `136594fdf` integrated the reading contract, Map
  window, personal and shared placements and native Co-op changes. Four Map
  tests passed, including seek and cyclic inclusion controls. The three-process
  native Iroh test kept a deposit readable when its contributor left, marked
  a live contribution unavailable and denied a revoked guest. The window
  timing test measures projection only; the full frame gate remains distinct.
- 2026-12-26: repeated the test across two physical hosts (T-PC Linux owner,
  O-PC Windows contributor and reader). The late reader received the approved
  item, annotation and Point. Disconnect left the deposit available and live
  material offline. Revocation blocked the next read. Windows hosting did
  not connect in the reverse direction. A stale presentation during contributor
  disconnect exposed a read race. Reproduce the Linux-hosted run with
  Turnstone `support/graphshell-coop/document_peers.py --peer <local-cli>
  --owner-host T-PC --owner-peer <linux-cli>` using `coop_document_peer`.
- 2026-12-26: corrected the wide and repeated timing cases to measure a
  full 64-row window. All four Cartography document tests passed. Debug
  100,000-part cold projection/indexing took 1.204 s deep, 0.722 s wide
  and 1.208 s repeated; warm projections were 1.494, 0.328 and 0.264 ms
  respectively. Input targeting took 7.8–11.2 µs. These are CPU timings,
  not a claim about frame time, retained memory or large Map acceptance.
- 2026-12-26: 83 Graphshell client tests passed with `pump`, and 21 host
  Co-op tests with `coop,webrtc-session`. These include a resident lending
  only its admitted scope while its own graph stays open, chunked transfers,
  a revoked tab and release of live content on disconnect. A browser build
  is a separate check from those Rust tests.
- 2026-12-26: six reader tests and 27 Turnstone library tests passed with
  local dependencies, including an annotated cross-format set returned to
  the original part, metadata-only controls on both delivery modes and the
  survival of an unkept reference after source removal. This is not yet
  acceptance against the published dependencies or the headed hosts.

## 2026-12-26 · application hosts

- Graphshell `f1e3f8cd8` includes the browser bridge and corrects a stale
  in-flight read on loss of the provider. The seven resident joined-invitation
  tests used local Mere resolution to match concurrent personal-sync edits.
  They do not establish an unpatched resident build.
- The browser application checked for wasm32 against published dependencies
  in an isolated snapshot. The visible WebRTC and Map checks below used
  a local Graphshell build with the companion canvas changes for the other
  in-flight work in the shared checkout. These are distinct builds.
- Chrome opened local HTML through the picker, expanded its supplied parts,
  switched between mixed and bounded views, filtered for “dragonflies”,
  selected a sentence and attached the clip. The fixture saw zero requests
  for its absent image or script. Compare `map-parts/parts.png` (unreadable)
  with `browser-map/parts.png` and `browser-map/attached.png`. This preceded
  the distinction between document and doctype labels.
- Independent browser guests used WebRTC against a native owner. The Editor
  could point and annotate. The Reader could point but was denied annotation
  and export. The Editor's export grant could not override contributor terms.
  A declined prompt and a rejected persistence request both left credentials
  in memory. These are not a test of a browser granting persistence.
- Native `scenarios/document_parts.scn` opened the record, navigated it,
  checked accessible controls and closed it. The first local CSV check
  (`native-214136`) passed those UI checks but exposed only a graph record;
  it is a negative control, not evidence of table decoding.
- The debug Map frame test with 10,000 graph pages reported 18 visible rows
  for each of 10,000 and 100,000 available parts. In one run the baseline
  was 149 ms; the two expansions were 250 and 862 ms cold, 159 and 178 ms
  warm, and 125 and 178 ms after collapse. Not optimized timings or a pass
  on the large Map budgets. Reproduce with `cargo test -p turnstone --lib
  document_parts_in_the_actual_map_frame -- --nocapture`.
- In `offline-reading`, a temporary guest kept an authorized deposit privately
  and used Forget. With the owner process stopped, Chrome reloaded, opened
  both items in Read (`offline-read.png`) and expanded them in Map
  (`offline-parts.png`). The two disclosed parts were “A reviewed passage”
  and “Figure 1”. This tests an authorized retained copy, not the survival
  of an unkept live view.
- Graphshell `9e183d456` fixed browser labels. Four Cartography tests passed
  with `--features canvas,physics-engine`; enabling only canvas could not
  build the unrelated physics tests. The default package has no canvas tests.
- Turnstone ran six supplied-reader tests and a focused library run against
  published Graphshell `f1e3f8cd8` and Inker `b16be1848`. The latter passed
  239, with three ignored. It included offline indexing, disclosure denial,
  cycle and stale-action controls, a keyboard regression and the debug frame.
  The native CSV data URI (`native-215452`) and local file (`native-215550`)
  expanded the table and exposed native cells through accessibility.
  Inspecting these captures also showed that Down after opening a row
  returned to the table instead of entering the first cell.
- The corrected file run (`native-220238/captures/04_document_cell.png`)
  selected the first cell with the keyboard. Its scenario and both native
  cell accessibility checks passed. `expanding_a_row_keeps_keyboard_focus_but_retires_the_old_offer`
  covers the distinction between continuing focus and stale actions.
- An unpatched wasm32 check passed for the staged Turnstone tree
  `e35bfee53485f8a99530944d6f191f7b3fab83fc`, including the reader and
  keyboard corrections, against published Graphshell `9e183d456`. This was
  a compile check, not another Chrome run.
- The first Turnstone hook run detected two Genet resolutions. Targeted
  Cargo updates converged the native and browser workspaces. The two
  Clippy runs, four convergence checks, policy checks and resolved version
  recording passed. Published Turnstone `d62fd2fc` has the tree above.
  The unpatched wasm32 check, 239 focused native tests and six reader tests
  passed again with Graphshell `9e183d456`, Inker `b16be1848`, Mere
  `4a0c661b2`, Genet `e249984df`, Cambium `9a958ff72` and Eidetic
  `e9ecb37f5`. The wasm32 check used an archive of the index. The native
  checks ran in the shared checkout. The three ignored entries were two
  process fixtures and the scale table. A separate debug scale-table
  run with 10,000 pages passed (`scale-native-debug.txt`); the release
  gate remains open.
- Rebuilt the native application on those converged dependencies. The
  local-file scenario passed again: `native-223835/captures/04_document_cell.png`
  shows the first cell selected and `table.cell · csv/0/0` in the status line.
