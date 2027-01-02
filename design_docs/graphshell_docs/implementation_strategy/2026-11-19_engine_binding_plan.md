# Engine binding plan: a host view names the Mere revision it shows

**Status:** 2027-01-01: E5 compares the asserted and combined
reports with one validation clock and work allowance. A cancelled or
limited baseline is not evidence of inference. Graphshell uses Mere
with the published Rudof and Oxigraph 0.6 development sources.
The source and revision checks below still apply. The resident and
app broker now honor the agreed projection version on open and resume
under [stack components D32](2026-12-29_stack_components_plan.md#agreement-and-replay).
See S12, D40, D43, D64, D77 and D82 in
`mere/design_docs/mere_docs/implementation_strategy/2026-12-22_standards_scale_plan.md`.

2026-12-01: E1 to E4 are built and tested. `MereHost` holds a `PinnedView`, builds
scenes from that graph and stamps the engine's session, cursor and digest; stale intents name the
current engine revision. E3 checks dropped, reordered and divergent deltas, resumes from the
acknowledged identity, and falls back to a fresh keyframe. D206 withdraws retained-delta serving
until placement keeps edits local, so the host does not retain a suffix. The requested envelope,
CDDL schema and keyframe/diff vectors are implemented and validated together (D207–D224). E4's
Resource digest accessor and full-quad arrangement probe are built. The E5 finding panel and native
kept-source binding are built. The host binding seam is in production source, and focused tests
cover E1–E4 and P8's probes. The 2026-11-29 published-main rerun at Graphshell 8cfdeef9 passed
the pinned-view tests (3), stale-intent test (1), full Resource-quad arrangement test (1), and all
five envelope/schema/vector tests; exact locks and names are in
`Code/testing/engine-split/p8_closeout/report.md`. Turnstone now selects a saved revision for a kept-source finding through
`pinned_shacl`. User selection of a historical workspace scene through `show_pinned` remains open.

**For:** Graphshell's half of the engine-to-workspace contract
(`mere/design_docs/mere_docs/technical_architecture/2026-11-16_engine_workspace_contract.md`). The
contract says that the exact dataset revision bound to a rendered view accompanies its keyframe and
deltas, and that an intent against a stale bound revision is refused. The updated Mere contract
records that Graphshell's host now implements this binding seam; this plan keeps the host
implementation and test detail beside the code.

**Not here:** the contract and its rulings, which stay in Mere's engine split plan
(`mere/design_docs/mere_docs/implementation_strategy/2026-11-07_engine_split_plan.md`, P8; D147 to
D149, D158, D161, D163, D166, D169, D179, D181); the kernel's surface half, now moved here as
`incipit-graph` and `incipit-session` (D146, P8 lane 4); arrangement and device-local attention's
shared host model (ruled C7, D133, D138; see the contract); a trail's RDF form
(`mere:engine-split D182`, P7).

## P7 workspace pack and arrangement acceptance

On 2026-11-30, Graphshell's bundled `pack:workspace` resolved through the shared
Mere profile loader over `pack:core`, and a six-relation arrangement authored
through `MereHost::mutate_product_graph` survived ordinary TriG export and a
fresh Graph import. The ordinary export preserved held quads; the explicit
`to_trig_with_history` path preserved the full held and withdrawn dataset,
including the intentional one-edge loss control. A parallel arrangement and
core-containment pair exposed that the RDF exporter selected only the first
edge for a node pair; it now emits metadata for every surface relation bucket.
The pack and exact rows, identity checks, loss control, lock revisions and test
commands are recorded in
`Code/testing/engine-split/p7_graphshell/README.md`.

## Constraints

- The engine's revision is the pair (session, journal cursor) locally and the v2 journal-prefix
  digest wherever it crosses a process or device (`mere:engine-split D148`). The host mints no
  revision identity. Its projection counter, if kept for cache invalidation, derives from the
  engine's revision and stays scoped to its view (the contract, "Ownership").
- The host owns its `PinnedView`, its lifetime and its release cost (`mere:engine-split D179`).
- A keyframe is a versioned CBOR envelope around the existing projection snapshot, and a host that
  misses a delta resumes or takes a fresh keyframe (`mere:engine-split D181`). D207–D224 settle its
  codec, schema and vectors. D206 withdraws retained-delta serving until placement keeps edits local,
  so every gap currently receives a fresh keyframe.
- The Resource digest is measured before it is used on the edit path (`mere:engine-split D181`).

## Phases

### E1. A scene names the engine revision it was built from
`MereHost` takes a pinned view and builds its scene from it, and the snapshot it hands out carries the
pin's session, cursor and digest beside the projection epoch and revision.
- Done when: a snapshot built from a pinned view carries that pin's session, cursor and digest, and
  the same test fails when the scene is built from a different cursor.
- Needs: Mere's `PinnedView` (landed); the envelope's schema.

### E2. An intent from a superseded view is refused
- Done when: with a pinned view open, the live graph is edited by another path, and an action sent
  from the old view comes back stale, naming the engine revision now current; the same action from a
  current view applies.
- Needs: E1.

### E3. A missed delta is recovered
- Done when: with one delta dropped in transit, the host sees the gap before it applies the next
  one, resumes from its acknowledged identity and epoch, and ends on the scene an undisturbed host
  holds; with the suffix out of retention it receives a fresh keyframe; every base and target is
  checked before a delta applies.
- Needs: E1; the retention bound.

### E4. Rearranging leaves the Resource digest unchanged
The host's side of P8's third probe.
- Done when: the Resource digest reported with a view is identical before and after an arrangement
  edit made in Graphshell, and differs after an edit to a Resource statement.
- Needs: Mere's `PinnedView::resource_digest` (landed, `mere:engine-split D190` to `D194`). The
  digest stays off the edit path: a pin computes it on the first ask (`mere:engine-split D191`).
- Rulings: D1, D2.

### E5. The inspector shows a validation finding
Graphshell's part of the shared milestone
(`mere/design_docs/mere_docs/implementation_strategy/2026-11-07_engine_split_plan.md`, "Shared
milestone: a page's claims to a SHACL finding"), cited and not copied.
- Done when: the shared inspector shows a finding with its focus node and path beside the evidence
  rows it concerns, and opening it selects the claim's evidence row; for the milestone's second
  pass, the finding is unchanged in a pinned view after the live graph is edited (needs E1 and E2).
- Needs: Mere's SHACL call and its finding-to-evidence read (an open question in that plan).

The native L1 slice uses `graphshell_host::pinned_shacl`. It reads one named capture's claims and
block evidence from a `PinnedView`, validates that capture's graph, and holds the pin with the
report and engine revision. Before opening evidence from a live report, the caller checks the
authoritative session head. After an independent edit, the live report stays readable and its
evidence action is refused. Turnstone's saved-revision picker verifies the stored session, cursor
and digest, revalidates with the saved shapes, and opens the original source block read-only.
On 2026-12-01 a fresh offline process reopened cursor 1 and its `river` block. Returning to live
selected cursor 2. [Turnstone native receipt](https://github.com/merely-made/turnstone/blob/575558bbb0d3993ba15aa87cc7538d57a8075808/design_docs/2026-10-28_graphshell_host_plan.md#l1-a-pages-claims-to-a-shacl-finding)
The scene envelope and its intent routing remain in E1 and E2.

### E6. Bind a document checkpoint to one showing (2026-12-13, in progress)

The `mere-host` module `document_checkpoint` binds a producer snapshot to
the domain, document, tile instance and generation. It checks the route on
both sides of context selection and passes owned bytes to the domain. A
stale showing refuses admission. The host does not gain storage authority.
For D27, preserve a permitted guarded file write while personal custody is
locked; report “Saved, version not kept”. Keep version itself needs custody.

On 2026-12-13 the five `document_checkpoint::` host checks passed with
`native,mere-host`. `DocumentParts` uses a producer-declared `SourceLayout`
rather than treating the returned files as a complete inventory. After
directory restart, the same read-only path reopened binary bytes, HTML and
required CSS, an epoch-sealed vault revision and a typed RDF dataset. It
refused missing CSS, another document, a wrong key, changed facets, assets
or saved base during selection, navigation and stale generations. A
metadata-only draft qualifies for dirty close. These are host and owner
checks. They do not establish editor-specific UI support.
Cambium's opt-in retained surface poll lets the host check for a periodic
capture or a retired binding even when there is no new input. Idle polls
return no effects. A tick is not itself a request to keep a version.

Receive the host rulings from `mere/design_docs/mere_docs/implementation_strategy/2026-12-12_document_checkpoints_plan.md`.
Expose capture and historical reopen as a producer capability beside
`EditableTextV1`. A text edit token is opaque, not a durable source revision.
A binary, multipart or graph-native producer supplies its own immutable
representation. The host coordinates the binding and outcome; the owner
performs Save and the resident admits the attributed retention operation.

Bind document, showing, producer generation, source revision and context
witness together. On navigation or producer replacement, discard stale UI
completions without misreporting a completed write. Present historical source
and inspector from the same retained set. Keep attention local. Mark a missing
part, denied open or unavailable producer explicitly rather than looking up
the live resource. Editing from history preserves the checkpoint and forks
only on an accepted mutation.

D6–D8: distinguish a recorded reference, a kept version awaiting fetch and
a verified offline copy. Present recorded interpretations with their original
inputs and method, separately from any current evaluation. Request a restore
preview from the owner: source and document-owned facets form one change,
relationship differences are separate choices. Bind the preview to the live
revisions. Report partial recovery distinctly if a write was interrupted.
Never infer write scope from the set of visible statements.

D28 refines D8: “restore should be an undoable edit to the working draft and
its facets. Save to disk separately.” Cambium's retained `TextInput` journals
source, caret, and optional opaque facets together; changing facets alone is
an undo step. Replacing the draft does not advance a saved baseline. The
producer and its domain still own the review guard, dirty state, and separate
Save, including acknowledging only the facets the domain accepted.

D30: “Save publishes the owned facet edit through the document owner,
independently of automatic history. If custody is locked, save the file and
leave those facets dirty.” Opening a saved draft can initialize its opaque
facets without recording an edit. Later saves acknowledge the submitted facets
through the owner; the field does not publish them.

D9–D12: an observational open need not have a durable ID. Ask the owner to
establish it with the first accepted edit or explicit Keep, and return
new lineage on Save As.
Distinguish durable Save with capture pending, capture failure after a write,
and a verified kept version. Carry request ID and accepted generation through
each response. Closing a tile detaches its subscription, not the durable job.
Hosts expose domain settings for automatic history and evidence selection;
release a retention claim through its owner, never by deleting a blob.

D13–D16: the host presents the person's replicated review queue separately
from committed content. Resolve current and historical access through the
owner. Never execute native declarations on historical open. Decode the
kept context through Mere's RDF model so queries, Inspector and shape
validation address the same graph and revision. Host projection counters
and CBOR digests are not substitutes for statement or graph identity.

D31: “The owning device applies it as a guarded edit. Other devices can
decide and show ‘Accepted, awaiting owner’ until it arrives.” The resident
offers document review to the admitted Turnstone application at
`mere/document-checkpoints/review`, separate from any mere's domain route.
Its paired log takes listed devices for the same persona, independently
of graph or Moot admission. The log carries the original petition, signed
decisions and the owning device's receipt in the paired data epoch. Each
resident seals its local store under its own wallet. The queue applies no
edit and saves no file; the document owner revalidates the proposal against
the live draft and sends the receipt only after the edit.
The resident test runs the paired carrier on loopback with two listed
devices and two wallets. It checks the route and its revocation, rejects a
receipt from the deciding device, and reopens the owner's receipt on that
device after the owner shuts down.

On 2026-12-13 a Windows reader and Fedora owner repeated review over a
direct private QUIC path with Murm's D46 `lan_only` bind. Separate sealed
wallets and resident App Broker routes carried the hold, decision, refusal
of a non-owner acknowledgement and the owner's signed receipt. Both
processes exited. A new offline reader with zero peers reopened the same
operation. This is a resident test with a disposable draft, not a headed
Turnstone file-write test.

Build the same `host/` graph on both machines with
`cargo test -p mere-resident --lib --features test-fixtures --no-run`.
Pass the two test executables, private IPs, known Linux SSH host and two
test directories to `ports/mere-resident/tests/document_fleet.py` (see
`--help`). It exchanges disposable enrolment data and endpoint tickets
through SSH. Review records travel through the resident carrier. The
separate `--collection` case sends only the reviewed public test archive
from Mere's browser run through a dedicated Murm test protocol and reopens
the recipient after shutdown. Neither case uses normal user profiles.

Kept versions travel the same way. The resident serves
`mere/document-checkpoints/history` to the admitted application and carries
signed versions, their bodies and releases between listed devices of one
person. On 2026-12-22 two Linux machines (Fedora and Ubuntu) exchanged two
versions over a direct private address. The receiver rebuilt each exact root
from the fetched bodies, saw the owner release one, and reopened the other
after the owner's process had exited. These are test documents and disposable
identities, not an application window. Build once with
`cargo test -p mere-resident --lib --features test-fixtures --no-run`, copy the
test binary to both machines and run `ports/mere-resident/tests/history_fleet.py`
(see `--help`).

P6 passed on the same physical pair. The Windows sender carried the
browser-returned collection over the direct connection, and Fedora
verified the complete selection before acknowledging. A new Fedora process
reopened the same root from a directory after both original processes
exited. The first run verified the bytes but timed out on the reply because
the test blocked the network runtime waiting for controller input. Moving
that wait off the runtime allowed the sender to receive the acknowledgement.
Both rebuilt roles passed. This is delivery of the portable public
selection, independent of private review and of Place authorization.

Repeat the P7 parallel-relation control above through D16's kept-context
path. Compare scoped query bindings, findings, independent withdrawal and
history after fresh RDF import. Expose format limitations before export,
including graph declarations a quad-only route cannot preserve.

D17–D22: show uncertain file matches for confirmation. Do not infer
continuity from the same path or matching bytes. When retention remains
full after permitted thinning, surface the owner's successful guarded file
write as “Saved, version not kept” with recovery actions. Distinguish that
from pending capture and a failed write. Display which claim is being
released. Never promise physical deletion of shared bytes.

Show both decisions and any applied receipt for concurrent disagreement.
Keep reconciliation distinct from a compensating edit. Expose the domain's
capture, thinning and evidence presets without hardcoding them in the host.
Test both device arrival orders, two surviving claimants, a dirty close
without a file write and recovery after quota becomes available.

**Done when:** two producers of different formats share the same host actions.
Change a binding during capture, advance the live graph during inspection,
refuse a first edit, then accept one. Verify correct attribution, consistent
historical context, the surviving dirty live buffer, and a distinct saved but
not checkpointed outcome on retention failure. Refuse a stale restore
preview, preserve an independent relationship edit, and reopen with a recorded
interpretation but without its original producer installed. Close the
tile after Save acknowledgement; verify restart completes that version
once and a subsequently opened showing never receives its stale result.

## Decisions

- **D1. The host reports the Resource digest through an accessor, not in the snapshot (Mark, 2026-11-23):** Mere exposes `PinnedView::resource_digest` (`mere:engine-split D192`, D194), computed lazily once per pin at about 3 s for 100k nodes (D191), and no Graphshell host code reports it yet. "Host accessor (Recommended)": `MereHost` returns the digest with its algorithm id and version on request, the asker paying the lazy cost once per pin, and snapshots stay as cheap as they are; against an optional snapshot field filled only when the pin has already computed it, whose presence would depend on who asked first, and a digest in every snapshot, which breaks D161's 100 ms edit target. Outcome: *New.*

  Links: draws on mere:engine-split D161, mere:engine-split D191, mere:engine-split D192 · plans engine-binding E4 · summary MereHost reports the Resource digest through an accessor on request; snapshots do not carry it.

- **D2. The digest accessor is sync, borrows Mere's type and errors without a pin (Mark, 2026-11-23):** `MereHost::pinned()` is public; the accessor adds a named entry point, behaviour without a pin and the host's error. "Take the combination (Recommended)": `pinned_resource_digest(&self) -> Result<&ResourceDigest, MereHostError>`, sync like every pin method, borrowing `pandect::ResourceDigest`, with `MereHostError::NotPinned` and `MereHostError::ResourceDigest(SortedNQuadsError)` and `dep:mere` under the `mere-host` feature; against `Ok(None)` with a cloned digest and a copied-out quad, and an owned `scenotime::ResourceDigest` ahead of D181's envelope schema. Outcome: applies D1.

  Links: draws on engine-binding D1, mere:engine-split D192 · plans engine-binding E4 · summary pinned_resource_digest is sync, borrows Mere's ResourceDigest, and errors with NotPinned or the wrapped SortedNQuadsError.

- **D3. Scenes intern sources through one indexed interner in sceno (Mark, 2026-11-24):** E3's retention evidence found the keyframe build superlinear (445 s at 100k nodes). `Scene::intern_source` searches the source table linearly, and `MereHost::build_snapshot` interned one source per node; `cartography`'s `scene_out`, `scenomise`'s matrix and facet did the same, and `scenomise::solve` carried its own local index (table plan T4). "Indexed interner in sceno (Recommended)": an additive `sceno::SourceInterner`, first-seen indices in constant time, which every one of those builders now uses, the local copies removed; against keeping `mere_host`'s local map. Interning took 34.9 s of a 30k keyframe before and 66 ms after; with Mere's `resource_tag_labels` walking a resource's own edges (`mere:37b06156d`) as well, the 100k keyframe went from 607 s to 3.06 s, its output byte-identical. Outcome: *New.*

  Links: draws on mere:engine-split D161 · plans engine-binding E3 · summary Scenes intern their sources through sceno's SourceInterner, so a keyframe build is linear in its sources.

- **D4. Structural keyframe work waits on measurement (Mark, 2026-11-24):** with both fixes in, what remains is linear per-node work and one `served_layout` per keyframe. "Measure first, then decide (Recommended)": measure 1k to 100k and report before any structural change; against caching `served_layout` per revision now, and stopping at the two fixes. Measured on the E4 chain graph, release, debug off, keyframe build in ms (base: Graphshell `8c68680a` with Mere `42a64883e`; fixed: D3 with Mere `37b06156d`):

  | Nodes | `served_layout` base | fixed | keyframe base | fixed |
  |---|---|---|---|---|
  | 1k | 5.6 | 5.1 | 30 to 35 | 18 to 25 |
  | 10k | 526 | 71 | 1985 to 2290 | 260 to 268 |
  | 30k | 9582 | 245 | 47712 | 871 |
  | 100k | 169496 | 830 | 606700 | 3019 to 3113 |

  Outcome: *New.*

  Links: draws on mere:engine-split D161 · plans engine-binding E3 · summary Keyframe build is near linear after D3 (3.06 s at 100k); caching or incremental snapshots wait on a ruling made from these numbers.

- **D5. A delta names its engine revisions in fields, landed after constructors (Mark, 2026-11-24):** E3 needs every delta to name the engine revisions of its base and target and a resume to name the one the client holds. The E3 lane built them as optional fields on `SceneDiff` (`base_engine`, `engine_revision`) and `ResumeRequest` (`engine_revision`), absent from the wire when unset as on `SceneSnapshot` (`mere:engine-split D189`), but every struct literal must then name them, and distillery builds a `SceneDiff` in its library (`crates/distillery/src/chronicle.rs:783`), which the host workspace compiles. "Fields; fix consumers forward (Recommended)": (i) a Graphshell commit adding only the constructors (`SceneDiff::new`/`with_engine`, `ResumeRequest::new`/`with_engine`), with no fields yet; (ii) distillery, knot (knot-composition and its tests), mer3ly and Turnstone move their literals onto the constructors, each on a branch in its own worktree; (iii) the fields and the rest of E3. Against a `SceneOp` naming both engine revisions, checked before anything applies, which breaks no literal but which an old reader refuses rather than ignores; and the identities only inside D181's envelope, which holds E3 until that schema is ruled. Outcome: *New.*

  Links: draws on mere:engine-split D181, mere:engine-split D189 · plans engine-binding E3 · summary Deltas and resumes name engine revisions in optional fields, landed after constructors and the consumers' move onto them.

- **D6. Host builds keep a node's instance slot within an epoch (Mark, 2026-11-24):** `MereHost` built the newest node first, so a one-node edit moved every older node up one slot and its delta was 37% of a keyframe (544 KB of 1.50 MB at 1k nodes, 55.6 of 151 MB at 100k), leaving the byte cap binding at two deltas (Findings, 2026-11-24). "Slot-stable builds (Recommended)": `MereHost` keeps a node's instance within an epoch: new nodes append, removed ones tombstone, and visual order goes through `item_order`, which touches `instance_targets` and intent routing; then real one-node deltas are re-measured at 1k, 10k and 100k, reporting whether D201's 64 count or the byte cap binds. Against keeping the newest-first builds, which leaves recovery almost always a keyframe, and a new epoch at every structural edit, which always is one. Outcome: *New.*

  Links: draws on mere:engine-split D205 · plans engine-binding E3 · summary MereHost keeps a node's instance slot within an epoch, so a one-node edit is a one-node delta; D201's bound is re-measured on those deltas.

- **D7. Retained deltas live per session and application in the resident's shared state (Mark, 2026-11-24):** the resident builds the attached session's scene per application (`MereEndpoint::snapshot` runs `host.through(app, ..)`), so retained deltas belong to one application's builds, and its `resume` answers only `Current` or a whole snapshot. "Per session and app in MereShared (Recommended)": retention lives per (session, application) in `MereShared`, survives reconnects, and the resident's resume serves `Diffs` from it. Against retention inside `MereHost` keyed by `via`, and per connection in `MereEndpoint`, lost on reconnect. Outcome: *New.*

  Links: draws on mere:engine-split D201 · plans engine-binding E3 · summary The resident retains deltas per session and application in MereShared, across reconnects, and serves resumes from them.

## Open questions

- **A shape Graphshell already writes.** The table plan's T1 round-trips a fields list through a
  SHACL node shape. Whether the milestone's shapes graph should be one of those, so that a table of a
  page's claims is validated by its own fields list, has not been asked.

## Findings

- 2027-01-01. The [app broker](../../../host/crates/graphshell/graphshell-door/src/projection.rs)
  previously requested projection 1.0. [The reservoir](../../../host/ports/mere-resident/src/resident_reservoir.rs)
  constructed a 1.3 snapshot even after agreement on 1.0. The [session
  loop](../../../host/crates/graphshell/graphshell-host/src/session_loop.rs)
  refused the mismatch before the guest or domain validator ran.
  The broker now offers 1.3 and checks the returned descriptor.
  Producers use the agreed minor for each session. A caller using
  the original 1.3 request after agreeing to 1.0 still gets a refusal.
  See P6a of the [stack components plan](2026-12-29_stack_components_plan.md).

- 2027-01-01. E5 compares nested results and tagged messages as well
  as the violation. Two traversals can encounter a cycle on different
  paths even with the same clock. Require the same explanation after
  adding unrelated inferred facts. Mere standards-scale D82 governs
  traversal order. Preserve comparisons of the actual details.

- 2026-12-31. In [pinned_shacl](../../../host/crates/graphshell/graphshell-host/src/pinned_shacl.rs),
  `finding_depends_on_inference` compares whole findings, including
  values. A constraint returning NOW can produce two different values
  without consulting an inferred fact. E5 must distinguish that from
  a genuine difference caused by inference.

- 2026-11-24, E3, against `mere:engine-split D201`'s evidence: `MereHost` builds the newest node
  first (observed through `build_snapshot`'s walk of `served_layout`'s positions,
  `host/crates/graphshell/graphshell-host/src/mere_host.rs:1284`), so a one-node edit moves every
  older node up one instance slot and its diff rewrites every source and binding. On the citing
  chain a one-node delta is 2n + 3 scene operations and n + 2 presentation changes: 544 KB of a
  1.50 MB keyframe at 1k nodes, 5.50 of 15.1 MB at 10k and 55.6 of 151 MB at 100k, 37% each
  (release; `Code/testing/engine-split/e3_retention/numbers_e3_build.tsv`). D201's 0.4 to 1.5 KB deltas were shaped by hand
  (`Code/testing/engine-split/e3_retention/e3_probe.rs`), not diffed from two builds, so the byte
  cap and not the count of 64 bounds retention: two deltas at 100 nodes, about five at 200.
  Recovery stays correct and falls back to a keyframe sooner. A scene slot also names another node
  from one revision to the next within an epoch, which scenotime's stable slots do not intend.
- 2026-11-24, E3, D6's re-measure for `mere:engine-split D205`: with slot-stable builds a one-node
  edit changes two presentation entries (the new node's binding and offers) and no source, but
  still 2n + 3 scene operations, an `UpdateItem` for every node and an `UpdateRelation` for every
  relation: the served phyllotaxis places nodes by rank, most recent first, so a new node at the
  centre moves every other node one place out. The delta is 42% of a keyframe: 630 KB of 1.50 MB
  at 1k nodes, 6.37 of 15.1 MB at 10k, 64.3 of 152 MB at 100k (release, `numbers_e3_build.tsv`, v3).
  The byte cap, not D201's count of 64, still binds: two deltas are retained at every scale.
  Producing one now costs 3 to 4 ms at 1k, 57 to 82 ms at 10k and 0.71 to 0.82 s at 100k beyond the
  build; five replayed with one clone take 3.2, 20 and 343 ms against a keyframe's 4.4, 36 and
  456 ms. Placing nodes so that an edit moves only what it touches is a layout question, not a slot
  one; it has not been asked.
- 2026-11-24, `mere:engine-split D206`: with D6's slot-stable builds a one-node delta is still
  42% of a keyframe and two are retained at every scale (above), so a retained suffix spares no
  keyframe; retention is dropped until placement changes, and D7's per-application retention in
  `MereShared` waits with it.
- 2026-11-24, D6: slots persist across a pinned view. A pin without a node tombstones its slot,
  and the node takes a new slot when the live view returns, within the epoch
  (`mere_host_pin_tests.rs`).
- 2026-11-24, E3: the resident builds the attached session's scene per application
  (`MereEndpoint::snapshot` runs `host.through(app, ..)`, and `build_snapshot` filters the session
  item's views by `via`), so two applications' scenes of one session differ at one revision, and
  retained deltas belong to one application's builds (D7). An ambient route strips actions and
  card media from what it discloses, so the retention built for D7 was keyed by session,
  application and whether the route is ambient.
- 2026-11-24, E3: `ClientState::apply_resume` answered a broken suffix with a resume from the
  staged copy's revision, a copy it then discarded, so it asked from a revision it did not hold. It
  now resumes from what it acknowledged.
- 2026-11-24, E3: a shorter build leaves tombstones in the held scene, and a later build that
  fills one cannot be a diff (tombstones are not reused within an epoch), so retention restarts
  there and serves that build as the keyframe.
- 2026-12-03: within a session and epoch, a retained projection revision identifies one published
  scene, presentation and cache policy. A changed build at the held revision, or an older build,
  returns `Advance::RevisionConflict` and preserves the acknowledged keyframe and replay suffix.
  The producer publishes its change at a fresh revision or epoch. A client at the replacement
  revision can then receive `Current`. D206 still governs the resident's fresh-keyframe path.
- 2026-11-24, E3: one clone per suffix leaves one `validate` per delta, linear in the scene.
  Staging five of those deltas took 57 ms at 10k nodes against 141 ms cloning each, and 0.92 s
  against 1.45 s at 100k, where applying the keyframe took 0.73 s; the client's whole suffix,
  presentation and labels included, took 0.30 s and 2.9 s.
- 2026-11-24, E3: applying a bind removed the instance's old binding by scanning every binding, so
  a delta that rebinds every instance was quadratic: 12 to 17 s to advance the held scene at 100k
  nodes and 58 s for a client to apply five such deltas.
  `PresentationManifest::apply_changes` applies a diff's changes in one pass, to the same result
  (`resume_tests.rs` checks it against one-by-one application): 1.4 to 2.3 s and 2.9 s.
- 2026-11-24, D3: two quadratic patterns remain in `scenomise::solve`, both scaling with how many holds a score
  carries. `Score::hold_for` finds a hold by linear search (`scenograph/crates/sceno/src/score.rs:162`) and is called per item
  (`scenograph/crates/scenomise/src/solve.rs:114`, and `report_holds`'s honored holds at :215), items times
  holds; and `report_holds` finds each unmet hold by searching the scene's sources (:227), holds times sources. The
  served spiral carries no holds, so neither shows in the keyframe numbers. Numbers, probe and digests:
  `Code/testing/engine-split/kf_perf/numbers.tsv`.
- 2026-11-24, `graphshell-rdf-trail` against `mere:engine-split D195` to `D200` (P7's trail, not this plan's scope,
  recorded here because no Graphshell plan names the crate): `55988ecb` carried no tests, so D199's "its round-trip
  tests stay" had nothing to keep; the rework adds them (`tests/round_trip.rs`). A session already exists as a launch
  number: `MereHost::with_launch` (`host/crates/graphshell/graphshell-host/src/mere_host.rs:791`) installs the persona's
  `session_count` (`host/ports/mere-resident/src/persona_settings_store.rs`) into Mere's `Graph::current_session`, which
  stamps `last_session_visited`; D200 says neither repository has a session and declined launch to exit. D202 keeps
  both: the idle-gap browsing session sits beside the launch number, its gap a persona setting
  (`browsing_idle_gap_minutes`, 30) installed by `MereHost::with_browsing_idle_gap_ms`. No code evicts a traversal,
  so D196's eviction exists only as `EdgeMetrics` outliving a shortened list.
- 2026-11-23, Mere `ac883e75c`: no host path puts a blank node in the Resource stratum. The
  projection mints named nodes only and skips a term whose IRI does not parse
  (`crates/graph/engine/src/projection.rs:62,180,245`, `crates/graph/graph-kernel/src/rdf.rs:61,179`),
  and ingest skolemizes blank subjects and objects (`crates/graph/engine/src/acquire/ingest.rs:211`,
  `acquire/ingest/contribution.rs:68,343`). E4's refusal test therefore checks Mere's real
  `SortedNQuadsError` becoming `MereHostError::ResourceDigest`, not a refusing pin.
- 2026-11-23: `mere-host` is documented as native and wasm alike, but graphshell-host declared its
  optional `mere` in the native-only table. D2's `dep:mere` moved it to the all-target table, as
  pandect already is; `mere-host` already pulled `mere` through pandect on every target, and the other
  features that name `dep:mere` (`mere-query`, `pinned-shacl`) gate their code to native. No gate
  builds `mere-host` for wasm32.

- 2026-11-19, Graphshell `9b24775c`: no source file names `PinnedView`. In
  `host/crates/graphshell/graphshell-host/src/mere_host.rs` a scene's generation and revision are
  stamped from `self.projection_revision` (1416-1419), and the stale check compares
  `projection_epoch` and `projection_revision` (1578-1584). The contract's "Engine to host" section
  records the same at an earlier commit.

## Progress

- 2027-01-01: [Resident agreement with the published RDF suppliers](../../archive_docs/receipts/2026-11-19_engine_binding_plan_receipts.md#2027-01-01-resident-agreement-with-the-published-rdf-suppliers).
  The two-owner guest and the resident validation and ownership tests
  now pass. The identity carrier refuses an out-of-agreement request
  and accepts the offer returned by Open.

- 2027-01-01: E5. The pinned host shares a run between asserted and
  combined validation and refuses an incomplete baseline. The service
  query still requires a grant for the exact endpoint and an explicit
  choice of shared values. The RDF trail, authoring owners and graph
  use the same RDF terms as Mere. See the [published-source checks](../../archive_docs/receipts/2026-11-19_engine_binding_plan_receipts.md#2027-01-01-published-source-checks).

- 2026-12-31: E5. A constraint returning NOW reproduced the false
  dependence on inference. The pinned host tests now pass with one
  run, including cancellation of the baseline. See the Mere S12
  receipts, “Original validation reports”. The default host and
  authoring-owner library tests passed with the paired suppliers, as
  did the RDF trail and graph tests with and without query support.
  See “Paired validation and comparison reruns” for the local checks.

- 2026-11-24: E3 built (D5, D6, branch `e3/recovery`) on the existing NDJSON transport; the CBOR
  envelope can follow, since nothing here needed its schema. A diff names its base and target
  engine revisions (`SceneDiff::base_engine`, `engine_revision`) and a resume the one the client
  holds (`ResumeRequest::engine_revision`), each absent from the wire when unset; `apply_diff`
  checks the epoch, base, target and both identities before anything applies
  (`DiffError::Diverged`). `graphshell-client` stages a whole suffix with one clone
  (`SceneSnapshot::apply_diff_staged`, `PresentationManifest::apply_changes`) and resumes from what
  it acknowledged. A resume is answered by `chirograph::keyframe_reply`: current for the
  acknowledged epoch, revision and engine revision, otherwise a fresh keyframe; the resident's
  resume uses it, so a divergent engine revision at the current counter gets a keyframe.
  `MereHost` keeps a node's instance slot within the epoch (D6, `mere_host_slots.rs`).
  `mere_host_recovery_tests.rs`, over `MereHost`'s builds after journaled edits: a delta dropped
  in transit is seen at the next one, which applies nothing, and the resume from the acknowledged
  revision and engine identity gets a keyframe and ends on the undisturbed client's scene and
  presentation (the same comparison fails against a client that missed a delta, `should_panic`);
  a reordered suffix, a delta ahead of its base, a divergent duplicate and a divergent base are
  refused with nothing applied, and an exact duplicate applies once; a node keeps its slot, source
  and binding across edits and its intents still route, and one that leaves tombstones its slot.
- 2026-11-24: retention dropped (`mere:engine-split D206`). D7's resident retention was built and
  is removed again: nothing retains or serves a delta, and every gap gets a fresh keyframe.
  `chirograph::DeltaRetention`, `SceneSnapshot::diff_to` and `PresentationManifest::changes_to`
  stay, with their unit tests, for when placement changes; nothing in a product constructs the
  ring.
- 2026-11-24: D5's first step: `SceneDiff::new` and `with_engine` and `ResumeRequest::new` and
  `with_engine`, with no fields yet, so consumers can move their struct literals onto them before
  the fields land; `with_engine` names nothing until then. The resume types moved into
  `chirograph`'s `resume.rs`, its `lib.rs` being at the line ceiling.
- 2026-11-24: D3 built (branch `perf/keyframe-build`). `sceno::SourceInterner` indexes a scene's sources;
  `MereHost::build_snapshot`, `scene_out`, `scenomise`'s matrix, facet and solve intern through it. With
  `mere:37b06156d`, the keyframe build is 871 ms at 30k and 3.06 s at 100k (from 47.7 s and 607 s). A digest of the
  snapshot, its resources and instance targets matches the unfixed build at 1k, 10k, 30k and 100k, and a one-item
  perturbation changes it; sceno's interner test checks it index for index against `intern_source`.
- 2026-11-23: E4 built (branch `e4/digest-accessor`). `MereHost::pinned_resource_digest` returns
  the shown pin's `pandect::ResourceDigest` (`mere-resource-sorted-nquads-blake3` v1), sync and
  borrowed from the pin, with `MereHostError::NotPinned` and `MereHostError::ResourceDigest` (D2).
  `mere_host_digest_tests.rs`: pins taken before and after a FrameMember arrangement edit report the
  same digest while the journal cursor, journal digest and whole projection moved (the positive
  control); a pin after a Resource statement edit reports a different one; equality asserted across
  a Resource edit fails (`should_panic`); the host hands back the digest the pin keeps; the live view
  has none; Mere's blank-node refusal becomes the host's error with its quad.

- 2026-11-22: E2's stale reply names the engine revision (`mere:engine-split D193`).
  `IntentResult::Stale` carries an optional `current_engine_revision`, absent on the wire when
  unset so older readers see the reply they knew; `IntentResult::stale_at_engine` builds it, and
  Graphshell's 25 literal stale replies now go through the constructors. `MereHost` names the live
  engine revision in both stale branches, so a reply refused only because the engine moved no
  longer repeats a counter the caller already holds. The pin test checks both branches, and a
  chirograph test reads a pre-D193 reply and round-trips one that names the revision.
- 2026-11-20: E1 and E2 built (`19bd3652`), probe 3's content check (`1b6b9793`). `MereHost` holds an
  optional `PinnedView` and builds scenes from the pin's graph or the live graph, and every snapshot
  carries the engine revision it was built from (`mere:engine-split D187` to `D189`). An intent is
  refused as stale when the engine revision or the projection counter moved; the reply does not yet
  name the engine revision. Probe 3's content check passes: an arrangement edit made in Graphshell
  leaves every Resource-stratum quad unchanged. The Resource digest itself is not built: RDFC-1.0
  refuses the projection's triple terms and a whole recompute takes seconds at 100k nodes, which
  went back as forks.
- 2026-11-20: The native host reads a kept source's validation report and block evidence from
  one pin. The focused regression edits the same source's Resource facet through the journal,
  reopens the session, and checks that the old pin keeps its evidence while the old action is
  refused. The native Turnstone round trip is a product gate.
- 2026-11-19: The shared Cambium finding panel displays the focus node, path, severity and
  message beside the evidence offered by its caller. Opening the finding selects its sole
  match when there is one, or offers a button per candidate when there are several. The
  caller owns the current selection and resolves the evidence handle. Cambium's 456 Windows
  library tests pass, including keyboard activation, multiple candidates and a finding with
  no matching evidence. E5's native product round trip and product-level historical-view selection remain open;
  host-level pinned-view acceptance is covered by P8.
- 2026-11-19: plan opened from a review's first point, folded in at Mark's word with Mere's shared
  milestone (`mere:engine-split D184` to `D186`). Nothing built.
