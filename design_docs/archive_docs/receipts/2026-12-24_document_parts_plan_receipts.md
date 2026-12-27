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

## Detached references, 2026-12-27

- Turnstone base `79185711`, Graphshell `2a5dbe5d7`, Mere `4a0c661b2`,
  Cambium `cf1a8085`, Genet `e7b093482`. A build that crossed a source
  edit used stale Turnstone metadata for the web host. Rebuilding both
  crates and binding the WASM with wasm-bindgen 0.2.129 succeeded.
- O-PC, Chrome, `support/graphshell-coop/document_map.cjs`, mode
  `references`, private origin and disposable browser profile. The first
  drive opened Document tools instead of Inspector. Its Refs footer
  showed the tag but the accessibility check timed out. In the second
  drive Refs named the tag on the first passage before reload. After
  reload Inspector → Next private reference named `dom:12`, Fixed,
  `document/1`, supplied, the original edition and resource ID. The
  record did not contain the passage text. The script and missing image
  endpoints saw zero requests. See
  `Code/testing/turnstone/document-parts/continuation/d27-chrome2/`,
  `reference.png` and `replayed.png`. This checks reload with the page
  still in the graph, distinct from deleting the page.

- `continuation/d27-native.log`, Turnstone with `endpoint-process`: 104
  passed, six ignored. This predates contributor source navigation and
  member invalidation. A checked journal replay plus snapshot reopen
  kept the exact tag after removing its source, without quoted text or
  context. A data URL can be the document itself. The same check for
  both ends of a link kept content identifiers, not embedded bodies.
  Re-adding different bytes failed to bind. An edited filter, paging,
  placement, nested contexts, occurrence selection and edition
  replacement were compared against a fresh Map projection.
- Native O-PC, `scenarios/document_parts.scn`: `native-131928` rendered
  all eight captures but missed the last accessibility check. The tagged
  cell now has a count in its accessible name. The second drive asserted
  both `[1] Part` and the resolved target after closing and reopening,
  then removed the tag with Undo. `native-132221/captures/scenario.done`
  passed, 465 frames, eight nonblank captures. See `07_document_reference.png`
  and `08_document_reveal.png` for the CSV case. This checks the Map
  selection, not a native spreadsheet reader's cell focus.

## Local editor and invited interfaces, 2026-12-27

- O-PC, headed Chrome and native Turnstone with authoring, separate
  personal graphs. A one-use invitation offered by `field.djot` brought
  the reviewed quotation and exact edition to the native dialog. No
  left the file unchanged and replay failed. A second invitation and
  native Yes produced an evidence URI for the original supplied
  `dom:12`. The saved note reopened with its citation. The original
  was on the browser side only: native Reveal reported it missing
  rather than selecting similar text. Waiting out the real invitation
  and changing the destination to `other.djot` both prevented insertion.
  See `d26/pair2/{review-no,declined,review-yes,saved,exact,unavailable,expired,changed}.png`.
  The last check also showed stale expanded rows on navigation.
- `d26/restore3/restored.png`: a fresh native process reopened the
  retained quote and exact address. `old.png`, `changed.png` and
  `fresh.png` show the lifetime fix: navigation retired the original
  rows and the next expansion used the replacement note. The four
  external endpoint tests passed in `d26/endpoint-d26.log`, but a
  child reported that its watched directory vanished during teardown.
  Release the engine and handle before removing that directory.
- The browser retained an approved selection, reloaded in the same tab,
  reopened it offline and wrote a private annotation. Reconnection
  did not publish the draft. Decline kept it private; manual approval
  admitted one annotation and suppressed the duplicate.
  See `guest-draft-3/recipient-{offline-parts,offline-draft,resubmitted}.png`.
- Separate hosts, Live CSV: Chrome on Windows O-PC used the admitted
  native resident over WebRTC. The resident reached the T-PC Linux owner
  over Iroh. A temporary Editor joined from Chromium on T-PC over WebRTC.
  Springwatch remained readable after the update notice. Approval replaced
  it with Autumnwatch at a new revision of the same item. Withdrawing
  and restoring approval hid and restored the item. Stopping the resident
  made Live unavailable. See `physical-live-1/`, `contributor-replacement-review.png`
  and `recipient-{reviewed-version,approved-replacement,live-offline}.png`.
- `continuation/d27-native2.log`: 113 passed including all four actual
  endpoint checks, with no child teardown panic. The two release-only
  measurements were excluded. This was before the concurrent Hocket
  fast-forward. Changed-member invalidation, adjacent expansion badges,
  exact text and timed offsets and pixel translations passed. The private
  source test used two identical quotes, selected the second inclusion,
  restarted the graph and translated a guest scalar range back to UTF-16.
  A changed asset, guest, association or missing personal record failed.
- `physical-source-1`, same two machines as the CSV test, separate
  temporary identities. `contributor-mixed-preview.png` and
  `recipient-approved.png` cover a deposited 1,120 by 280 crop, two
  opt-in HTML passages and two links. The late Editor saw zero items
  before approval. Private selection sent zero Points. The approved
  writer received the Editor's attributed annotation on part-2.
  Reveal landed on the second shared passage. **My source** selected
  the original `dom:14` and matched the pre-contribution edition and
  target. The guest had neither the source address nor that action.
  The owner still had one annotation and zero Points after the return.
  See `contributor-{returned,original-selection,original-target}.png`.
  The first Follow drive could see presence but could not scroll to its
  transient action in time. The guest Keep drive timed out during save.
  These failures are independent of the verified source return.
- Turnstone merged with `4ac0e348`: the newly added Hocket dependency
  required a newer Woodshed. An unconstrained dependency refresh hit
  the parallel Welding feature migration. The native resolution recorded
  on that commit changed only Woodshed among the git sources, to
  `2bee48c81`. `continuation/merged-suite.log`: 113 passed again, all
  four actual Knot endpoint tests included. `d27-web4.log`: browser
  build and binding succeeded with the same Graphshell, Inker and Genet
  as above. Follow and Reveal are now beside the collapsed indication,
  a changed or expired Point fails on dispatch, and Stop following has
  one control independent of Point lifetime.
- O-PC Chrome on the merged build: `continuation/d27-chrome3/replayed.png`
  passed the private tag reload. `continuation/read-visible.log` failed
  the visible highlight check on the first paragraph. The semantic
  result was “Shown in Read · dom:12”, but WebGL rejected primitive 7
  and kept its previous frame. On the earlier two-way drive the second
  paragraph reached Map as `dom:14`, UTF-8 0..26
  (`continuation/reveal-a/exact-range.png`). This is a selection address,
  not a successful paint. Genet `e7b093482` hands the renderer selection
  colors with channels above alpha. The Read check must fail until the
  visible pixels change.
- `physical-source-2/contributor-following.png`: after moving Follow,
  two machines with different viewport heights showed the approved
  actor, item, revision and `part-1` of a collapsed document. Follow
  marked the first passage while the contributor's local Map stayed on
  the second. Stop following worked independently. The annotated
  second passage again returned to the exact original private target.
- `physical-point-2/contributor-following.png`: with **Reader** and
  explicit Point permission, a deliberate Point on a reviewed passage
  identified its sender and target on the other machine's collapsed
  item. Follow, Stop following and Stop pointing succeeded. This test
  did not require an annotation grant.
- Physical controls: the reverse direct Iroh join from Linux to Windows
  timed out in `physical-source-3`. In `physical-source-4` all three
  retained parts reopened offline, but the driver waited for a private
  note status absent from the accessibility tree. Seeing a count by
  itself does not prove either the target or the text survived.
- `physical-source-5`, Turnstone `f996736b` with Graphshell's
  `ff0544d7c` peer fixture. O-PC Chrome contributed through its
  resident. T-PC ran the owner and separately admitted a temporary
  Chromium Editor. The browser legs used WebRTC and the residents
  used Iroh. The Editor saw zero items until the contributor approved
  access to the crop, two passages and two links. The driver checked
  quiet private selection, Point, Follow and Stop, an attributed
  annotation on part-2, Reveal and **My source** back to `dom:14` in
  the original edition. The private address stayed on the contributor.
  See `contributor-{original-selection,original-target}.png`.
- Same run: the contributor's browser closed and its resident left.
  The deposit was still readable. The Editor reopened the retained
  selection offline after reload, wrote a private note on part-1,
  reloaded again and rejoined as the same guest. The second review
  checked the actual author, target and text. Reconnect and decline
  sent zero edits; confirmation sent one. There was nothing left to
  resubmit. See `recipient-{without-contributor,offline-parts,offline-draft,resubmitted}.png`.
  The test saw no unexpected private, script or image requests and no
  page errors. This was a mixed pixels-and-text contribution from
  HTML, distinct from the CSV Live test and the cross-reader tests.

## Whole Map comparison before D30, 2026-12-27

O-PC release, 1280 by 800. All files below are in `continuation/`.
Turnstone's release build started before the Hocket fast-forward, with
Woodshed `04825c7a`, Graphshell `2a5dbe5d7`, Genet `e7b093482` and audio
off. The standalone Map tests used Graphshell `ff0544d7c`, not the older
Turnstone dependency. `graph-scale.log` failed to compile with only
`gpu-nodes` (physics implementation missing). `graph-scale2.log` with
`gpu` ran both drawing paths and the incremental edit checks, six passed.
`d27-scale.log` passed all four measurement tests; that does not assert
whole-frame timing. The settled grid and the coincident-points stress
case are now separate tests. For a loaded control, `d27-scale-repeat.log`
measured a settled 39.16 ms baseline during six compilers. The first
compiler-free repeat overlapped another test for its first 30 seconds.
`adjacent-readers.log` passed 59 additional native reader, retention and
export checks, excluding two child-process fixtures.

`d27-scale-counter.log`: 36% and 5% sampled processor time at start
and end, zero compilers at both. At 10,000 pages the ordinary resting
frame was 24.56 ms, panning 26.06, Roster scrolling 46.05, preparing a
save 17.06 and opening plus frame 16.70. At 100,000 pages resting and
panning took 244.85 and 250.09 ms. In the separate full-pane test below,
18 rows were visible. Layer is a direct draw into a fresh scene, not
the difference of two frame medians. Close measures teardown alone.
The graph still had exactly 10,000 pages after collapse.

| Layout | Available | Closed baseline ms | Install + frame ms | Median ms | Layer ms | Close ms | Next frame ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Settled | 10,000 | 24.93 | 32.61 | 24.14 | 4.34 | 3.64 | 26.82 |
| Settled | 100,000 | 24.93 | 202.04 | 28.55 | 4.28 | 52.79 | 28.56 |
| Stacked | 10,000 | 51.75 | 79.84 | 54.61 | 4.59 | 5.29 | 53.11 |
| Stacked | 100,000 | 51.75 | 231.41 | 49.09 | 4.22 | 47.09 | 56.44 |

Same run, 6, 32 and 64 projected. At every size: zero retained,
disclosed and served. These are projections, not a transfer test.
Values below use the 64-row window. RSS is for the entire process.

| Shape | Available | Cold ms | Median µs | Input µs | Cancel µs | Close ms | RSS before / held / closed KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Deep | 10,000 | 28.49 | 268 | 11.9 | 4.8 | 8.13 | 405608 / 428700 / 425920 |
| Wide | 10,000 | 13.87 | 58 | 5.6 | 1.8 | 4.26 | 431704 / 435484 / 437188 |
| Repeated | 10,000 | 18.92 | 89 | 15.3 | 5.2 | 7.27 | 444544 / 447920 / 456568 |
| Deep | 100,000 | 313.61 | 237 | 9.5 | 3.8 | 69.01 | 459780 / 562984 / 526616 |
| Wide | 100,000 | 169.15 | 66 | 11.0 | 4.6 | 52.39 | 538184 / 581508 / 542864 |
| Repeated | 100,000 | 241.06 | 72 | 6.8 | 2.0 | 81.09 | 557532 / 628032 / 543320 |

`graph-scale2-counter.log`: 16% processor time at start, 63% with
six compilers by the end. Milliseconds, three links per page. Zooming
4,264 GPU icons took 25.97 ms, of which faces cost 22.53 ms. The fitted
paint path spent 7.69 ms on the underlay and 4.68 ms lowering commands
even at rest. Neither Map budget can be inferred from projection speed.

| Pages | Path | Rest | Pan | Zoom | Select | Busy rest / pan / zoom | New title + frame | New page + frame |
| ---: | --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| 10,000 | Paint | 14.90 | 14.56 | 14.60 | 19.14 | 13.76 / 14.49 / 22.25 | 3.33 | 10.18 |
| 10,000 | GPU | 1.82 | 1.79 | 1.89 | 8.48 | 17.84 / 20.07 / 25.97 | 2.62 | 13.84 |
| 100,000 | Paint | 273.63 | 230.43 | 232.59 | 236.58 | 39.86 / 46.21 / 54.39 | 39.35 | 122.09 |
| 100,000 | GPU | 21.07 | 24.86 | 22.19 | 37.77 | 34.02 / 36.48 / 42.44 | 32.53 | 152.53 |
