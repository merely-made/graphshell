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

## Continuation, 2026-12-27

The paths below are relative to `Code/testing/turnstone/document-parts/` on O-PC.
They separate host input and rendering from protocol checks.

- **Physical peers.** Turnstone's `support/graphshell-coop/document_peers.py`
  drove the native Graphshell example on O-PC (Windows) and T-PC (Linux).
  Two writers contributed Live and Deposit selections. The late Reader
  received only approved items. Stopping one provider took its Live item
  offline. Narrowing one audience did not revoke the other writer.
  Linux hosting passed directly. Windows hosting timed out directly and
  passed via `document_relay.py` over a loopback-only SSH forward to T-PC.
  The relay recorded four accepts, 70,970 / 71,072 bytes and 113 / 115
  packets. These were CLI peers with distinct identities, not two GUIs.
- **Carrier regressions.** A WebRTC resident could starve its callback
  executor during an Iroh request. Graphshell `3877b6b6b` releases that
  worker while waiting. A dropped native guest could also leave an online
  provider until transport timeout. The invited audio and disclosure tests
  failed at the disconnect assertion (250 passed, two failed).
  Graphshell `3c579e056` closes the paired endpoint on final guest drop.
  The focused Graphshell run passed 23 tests, including disconnect. The
  earlier failure did not justify relaxing the six-second check.
- **Native UI.** The debug binary on Graphshell `3877b6b6b` passed
  `scenarios/document_parts.scn` in `native-005204`, captures 01–06.
  F4 and P, expanding a row, keyboard selection, Mix, Context, Find and
  Inspect used the live Map and accessibility routes. Inspect identified
  `csv/0/1`; long source URLs crowded out selector details. The updated
  label puts selectors and role evidence before the URL.
- **Browser UI.** Headed Chrome, `continuation/map-second`: picked HTML,
  P, mixed and bounded layouts, find, selection and Clip. The fixture's
  absent image and script callback received zero requests.
  `continuation/share-second` used the same real reader and a temporary
  Editor. The selected passage and credit appeared in the review. The
  owner still had only its own item before confirmation, then had two
  deposits after Forget and owner restart. `continuation/p3-crop-2`
  retained a 1,120 by 280 crop, refused a width of 1,121 and accepted
  the last pixel at (1119, 279). `continuation/p3-video-map-1` selected
  80–200 ms of a local AVC file and attached the cut to the graph.
- **Broken browser control.** `continuation/insert-second/note.png`
  captured Mere's refusal of an unjournaled facet-store replacement.
  Direct in-memory facet installation was insufficient evidence of a
  working personal-note edit. The journal must replay the node, title
  and citation ledger together. The same issue applies to detached
  references and retained guest origins.
- **Reader tests.** Ten passed with Graphshell `3c579e056`, Genet
  `e7b093482` and Inker `b16be1848`. The workbook fixture includes a merge,
  an uncached formula and a hidden sheet.
- **Browser Insert and replay.** Moving the edit inside a recorded
  mutation first exposed a second failure in `insert-third`: the graph
  temporarily adopts the journal writer. A note now checks the durable
  graph ID and selected persona, with a stale-revision guard. Chrome
  `insert-fourth/note-attached.png` showed the saved note and the test
  found its title in the graph. Browser `share-fourth` passed again.
- **Invited browser.** `memory-second`, `resident-second` and
  `reload-second` passed with a real WebRTC host. Chrome permission was
  explicitly denied or granted for the test origin; the Reload case
  rejoined with one original participant. The checked identity, grants,
  private selection, explicit Point, annotation where permitted, session
  end, credential forgetting and deposit after restart are distinct from
  the physical Iroh checks.
- **Review and restart.** `p3-extras-3` displayed the original-size PNG,
  two explicitly included passages and two approved links. Cancelling
  kept the private clip and left the owner's count at one.
  `p3-set-1/after-second.png` shows the saved second member after reload;
  Ungroup left the individual selection accessible. Source returned to
  the second passage before reload and did not re-fetch the no-longer-held
  input afterwards. The initial pair of bounded headers overlapped; the
  new packing test checks both narrow and wide viewports and focus order.
- **Native tests.** `p3-authoring2.log`: 301 passed and one failed.
  Knot interprets artifact positions as Unicode scalars, not UTF-8 bytes.
  `p3-authoring3.log`: 303 passed, eight ignored. The non-BMP quote now
  reopens through the hosted Knot evidence index. The one-use listener
  and admitted editor were tested separately. This does not verify a
  browser-to-native UI review or recovery of the full original part address.
  Both invited delivery modes passed the metadata and selected audio
  and video tests. The interleaved HTML/CSV set passed guest annotation,
  worker restart and exact return, including the selected UTF-16 range.
  Text to region, cell to passage and time to figure were checked from
  both ends with readers closed and with the destination removed.
- **Release measurements.** O-PC, `release2.log`, Graphshell `3877b6b6b`,
  Genet `e249984df`, three tests passed. These measurements precede the
  later label and panel packing changes. The repeat in `scale-comparison.log`
  used the same executable. Windowing tested 6, 32 and 64 rows, deep,
  wide and repeated documents and 10,000 and 100,000 parts. No selection
  was retained or disclosed and no bytes served in the projection tests.
  At 100,000 parts and 64 projected, the repeat gave:

  | Shape | Cold | Median projection | Input | Cancel | Collapse | RSS before / held / closed (KiB) |
  | --- | ---: | ---: | ---: | ---: | ---: | ---: |
  | Deep | 425.6 ms | 490 µs | 14.2 µs | 5.2 µs | 165.3 ms | 105756 / 210628 / 115452 |
  | Wide | 253.8 ms | 91 µs | 15.3 µs | 5.2 µs | 96.3 ms | 116176 / 204672 / 123032 |
  | Repeated | 327.3 ms | 89 µs | 13.0 µs | 3.9 µs | 121.4 ms | 123764 / 233460 / 125268 |

  **Whole Map gate failed.** On the repeat, 10,000 pages gave 39.4 ms
  resting and 36.5 ms panning. In the full pane check the baseline was
  84.1 ms, compared with 84.4 and 91.5 ms for 18 visible of 10,000
  and 100,000 parts. The first run measured 149.6, 195.2 and 407.5 ms
  respectively. The processor was at 100% under simultaneous builds.
  Passing the window assertions does not establish the whole Map budget.
- **Publication and verification boundaries.** Turnstone `7483b8ed`
  (tree `2bc5b2dd`) passed both Clippy hooks and all four convergence
  checks. Native and browser resolutions recorded Graphshell `3c579e056`,
  Genet `e7b093482`, Inker `b16be1848`, Mere `4a0c661b2`, Cambium
  `9a958ff72` and Scenograph `f4d9e4c25`. `web-build5.log` built
  that exact tree from an archive, separating it from concurrent work.
  The default authoring suite does not enable external processes. Four
  tests explicitly requesting the Knot endpoint refused that configuration
  and all four passed on `endpoint-process` with the actual executable
  (`external-endpoint.log`).
- **Native crop and return.** Early drives included a failed startup
  (`native-005433`) and no private identity. `native-010624` confirmed
  rejection of an invalid rectangle and of private storage without an
  admitted profile. With the synthetic private-workshop broker,
  `native-022606/captures/04_retained.png` shows a 1,300 by 700 raster
  member and `05_origin.png` shows the 1,500 by 990 original after Source.
  This run needed P twice: initial expansion switched to the original.
  The follow-up makes expansion and Members stay on the retained reading,
  with Source explicit. `members-test.log`: 127 passed, seven ignored,
  including a passing retained-member focus regression.
  The follow-up native binary built against Graphshell `bed9b4b96`,
  after the concurrent Map update. `native-024846` passed the single-P
  drive: `04_retained.png` shows the 1,300 by 700 clip, while
  `05_origin.png` shows the 1,500 by 990 original beside it after
  explicit Source. These measurements are not a release performance
  result for the newer Graphshell revision.
