# uxtree spine plan, continued

**Status:** 2026-12-06: cut from `2026-11-11_uxtree_spine_plan.md` (complete 2026-11-19, P0 to P11), archived with its two briefs and the evidence tables in `archive_docs/2026-12-06/`. Nothing here is in progress.

**For:** what the uxtree spine plan left open: one runtime gate and three questions it recorded and did not answer. Its constraints and rulings (D1 to D10) are carried below word for word, under the same keys (`uxtree-spine D1` to `D10`), because code relies on them; phases, findings and progress stay in the [archived plan](../../archive_docs/2026-12-06/2026-11-11_uxtree_spine_plan.md). Receipts stay in `archive_docs/receipts/2026-11-11_uxtree_spine_plan_receipts.md`.

**Not here:** human assistive-technology runs and platform acceptance (`2026-10-28_platform_qualification_plan.md`); a node type uxtree owns (ruled out by D1).

## Open

### U1. Browser runtime gate

The complete-tree gate covers native semantic submissions. The plan left browser runtime execution of the same publication path as a later gate (P2, and the 2026-11-19 status).

Done when a browser host publishes a complete semantic tree with envelopes, and the stale-target check refuses a reused node id there as it does natively.

### U2. Does D53's "one ID space" stay? (plan open question 4)

Graft keeps each tree's ids apart under a `TreeId` by design; D3's end state is the pair; `taproot` builds no tree. Whether `mere:engine-split D53` is restated as "one address space", and by whom, is not decided.

Needs a ruling from Mark.

### U3. May an MCP tool invoke a tree node's action? (plan open question 5)

D6 rules a read-only resource only. The first brief's fork 9 option (c) would add a tool through the same route table and stale checks. `graphshell-mcp` lives in Turnstone after D23.

Needs a ruling from Mark. Done when ruled, and if allowed, the tool refuses a stale target the way the native action path does.

### U4. Is the Derived hash pinned? (plan open question 7)

`DefaultHasher` is unspecified across Rust releases; the toolchain is pinned today. D4 calls Derived an address and not a life; no ruling says whether the hash is specified.

Done when ruled, and if specified, the hash is a named function with a test that pins the ids of known paths.

## Constraints

Carried word for word from the archived plan.

- **AccessKit stays the node type.** The envelope carries address, stability class, provenance, action ids, domain
  reference and authored key. It carries no role, name, state, bounds, children or relation: the diagnostics plan keeps
  "no second list of relation properties" and leaves typed traversal to AccessKit (D1).
- **The stale-target rule.** "A stale target cannot be retargeted because a node identifier was reused"
  ([diagnostics plan](2026-10-28_diagnostics_and_accessibility_plan.md), Constraints). A producer declares a node's
  class; a reader never infers it. A frame counter is never a life. An action is always rechecked by its owner (D4).
- **The 2026-07-22 refusal stands.** uxtree is not a wire contract
  (`mere/design_docs/archive_docs/2026-10-06_completed_plans/2026-07-22_graphshell_remote_projection_host_plan.md`,
  §4.3 and the promotion table). Nothing in this plan crosses a process or guest boundary except the read-only
  tooling snapshot of D6, which is not a contract.
- **Redaction before buffering.** Products project and redact before anything is buffered (diagnostics plan,
  Constraints). It binds the snapshot and the MCP resource (D6, P10).
- **Genet keeps no upward edge.** uxtree depends on `inker`, and `inker` on Genet's `document-session-api`, so Genet
  cannot name uxtree. The family cycle checker passes after every phase that touches a manifest (D2).
- **Data formats.** Text that a program writes is JSON, so the tooling snapshot is JSON; identity is never source text
  (`Code/CLAUDE.md`, "Data formats"; `mere/design_docs/2026-10-06_data_formats_brief.md` §1). The `.scn` scenario
  grammar is hand-authored custom text, which that rule would put in TOML; this plan does not rule on it, and a new
  verb adds to the files that would one day move (P7, P9).
- **Nothing here gates publication.** The lint reports; it does not refuse a tree (D7). The publisher's own refusals
  (`NativeIds::prepare`) are unchanged by this plan unless open question 8 is answered otherwise.
- **Producers keep their models.** Genet's `DocumentA11yProjection`, Cambium's `ProducerSemantics`, the canvas's
  `CanvasDescription` and graphshell-client's `AccessibilityTree` stay as they are (D1, D2).
- **Headed checks** are required for the promotion phase (P11).
- **Nothing a phase produces touches main until it is verified in its own worktree.** The family's build and
  concurrency rules apply and are not restated.
- **Estimates are estimates.** Line figures marked "estimate" come from the briefs' reading of neighbouring code and
  are not measurements.

**Path key** (current receiving homes, 2026-11-17). `uxtree/` is graphshell.git `host/crates/forme/uxtree/`.
`rootstock/` is graphshell.git `host/crates/cambium/cambium-rootstock/src/`. `winit-a11y/` is graphshell.git
`host/crates/cambium/cambium-winit-a11y/src/` (package `cambium-a11y`). `cartography/` is graphshell.git
`host/crates/canvas/cartography/src/`. `gs-port/` is turnstone.git `ports/graphshell/src/`;
`canvas_reader.rs` is present there after the reference app move.
`taproot/` is genet.git
`components/taproot/`. `dsa/` is genet.git `components/shared/document-session-api/src/`. `pelt/` is graphshell.git
`host/ports/pelt/desktop/workspace_viewer/`. `ux-events/` is graphshell.git `host/crates/system/ux-events/`.
`turnstone/` is turnstone.git `src/`.

## Decisions

Each records the evidence put to Mark, what was offered, his answer in his words, what follows, and an outcome. Numbers
come from the briefs and are cited there. D1 to D9 are in answer order. D10 records the P5 ruling.

- **D1. The spine is federated (Mark, 2026-11-11):** Evidence (second brief §0, §3.4, §4, §6.1; E1, E2): four semantic
  models already sit above AccessKit (Genet's `DocumentA11yProjection` with 49 roles, Cambium's `ProducerSemantics`
  with 5, the canvas's `CanvasDescription`, graphshell-client's `AccessibilityTree` with 3), and four side tables
  already hold the fields AccessKit drops (`PublicationBindings`, `A11yRoutes` with the bridge's admission map, Pelt's
  `action_map`, `DescribedKeyRegistry`). Estimated existing lines in the path: option 2 about 6,000 to 9,000, federated
  about 1,000 to 1,500 (estimates). Offered, fork A: federated; option 1 (address and lint only); option 2 (uxtree owns
  a node type); option 2 through Genet's projection. Earlier, on the first brief's fork 1, he had said: "1 is
  acceptable but i am intrigued by 2 if that is the correct boundary to draw, architecturally. i don't mind upheaval
  clearly". After the second pass: "Federated (Recommended)". As put to him: AccessKit stays the node type; one shared
  envelope type that every producer fills (address, stability class, provenance, action ids, domain reference,
  authored key); it consolidates four existing side tables. What follows: P1 builds the envelope, P2 to P5 have each
  producer fill it, and P0 tests the form first. If the P0 consumer needs per-producer branches the form is not
  holding and this decision returns to Mark. Answers first-brief forks 1 and 3 and second-brief fork A. Outcome: new;
  refines `mere:engine-split D53` (the spine is an envelope and its composition, not one tree or one node type).

  Links: area The stack · draws on mere:engine-split D53 · plans uxtree-spine P0, uxtree-spine P1 · summary uxtree owns one envelope every producer fills beside its own AccessKit tree; AccessKit stays the node type; prototype first.

- **D2. The types live in uxtree; Genet stays out (Mark, 2026-11-11):** Evidence (E3; second brief §6.2): uxtree
  depends on `inker`, `inker` on `document-session-api`, and Genet keeps no upward edge, so Genet naming uxtree would
  close a loop; the lockfile scan answers it, a `cargo metadata` check was not finished. `taproot` reads through
  `SemanticLookup`, a trait it owns. Offered, fork B: in uxtree with Genet out; a new leaf crate; in
  `document-session-api`; in uxtree with `inker` behind a feature. Answer: "In uxtree; Genet stays out
  (Recommended)". What follows: the types live in uxtree; Genet keeps its projection as it is; the host fills the
  envelope for Genet-backed nodes; taproot's `SemanticNode` gains optional fields to read it (P4). Outcome: new;
  applies `mere:engine-split D53` ("stays whole") and Genet's no-upward-edge rule.

  Links: area The stack · draws on uxtree-spine D1, mere:engine-split D53 · plans uxtree-spine P1, uxtree-spine P4 · summary The envelope types live in uxtree; Genet's projection is unchanged and the host fills the envelope for Genet-backed nodes.

- **D3. The address ends as `(TreeId, NodeId)` (Mark, 2026-11-11):** Evidence (E4; second brief §6.3): only Turnstone
  grafts; the Cambium publisher refuses grafts (the guest half of the diagnostics plan's M4 is open) and Pelt mints one
  tree; app composition AC2 rules graft as the join for retained sessions. Offered, fork C: "producer instance, local
  id" lowered to the pair where grafted; the pair only, which commits Pelt and the publisher to grafting first; both,
  with the pair as the target. Answer: "Both, (TreeId, NodeId) as the end state (Recommended)". What follows: today an
  address is (producer instance, local id); it becomes `(TreeId, NodeId)` as each producer is grafted, and the address
  type holds both until then (P6, P11). Graft keeps each tree's ids apart, so whether D53's words "one ID space" are
  restated is open question 4. Outcome: refines `mere:engine-split D53` (the graft direction: the join is by address
  pair); applies app composition AC2
  ([brief](../../cambium_docs/research/2026-10-06_app_composition_brief.md)).

  Links: area The stack · draws on uxtree-spine D1, uxtree-spine D2, mere:engine-split D53 · plans uxtree-spine P6, uxtree-spine P11 · summary An address is (producer instance, local id) until its producer is grafted, then (TreeId, NodeId).

- **D4. Four declared classes of id (Mark, 2026-11-11):** Evidence (second brief §3.3; E1): three producers issue lives
  (Cambium, Pelt, canvas), two scope by revision or epoch (Genet, graphshell-client), one derives from a path and keeps
  its generation outside the projection (Turnstone's bridge); the diagnostics plan forbids a frame counter as a life.
  Offered, fork D: four declared classes with an owner generation for Derived ids; Life and Scoped only, retiring path
  hashes as published ids; no class field. Answer: "Four declared classes (Recommended)". What follows: Life (never
  recycled), Scoped (valid within a revision or epoch), Derived (path-hashed, with uxtree owning a generation),
  Authored (a key someone wrote). The producer declares the class; the owner rechecks every action; an Authored key
  is resolved to a current id at the moment of use and the id is never held (P1, P5). Outcome: new; applies the
  diagnostics plan's stale-target rule.

  Links: area The stack · draws on uxtree-spine D1 · plans uxtree-spine P1, uxtree-spine P5 · summary Ids carry a declared class: Life, Scoped, Derived with a uxtree-owned generation, or Authored; owners recheck every action.

- **D5. Automation addresses authored keys and role and name, and acts by action id (Mark, 2026-11-11):** Evidence
  (first brief F8; second brief §3.2, §6.5; E5): Turnstone's scenarios use `act` by palette label 576 times,
  `click-at` by pixel 54, and `assert a11y` by text line 37; of 176 `click` lines 109 use a class token, 67 a role and
  71 a `data-` filter; action ids exist only where a producer advertises commands; UI Automation and Playwright give
  precedent for an authored id beside a minted one. Offered, fork E: authored keys plus role and name with `act` by id;
  path tokens over Derived ids; keys only. Answer: "Authored keys plus role and name; act by action id
  (Recommended)". What follows: a node is addressed by an authored key where one exists, else by role and name as
  taproot does now; `act` invokes a `hest` action id where the envelope carries one; pixel clicks stay only where
  nothing semantic exists (P9). Answers first-brief fork 4. Outcome: amends `mere:engine-split D53`'s second
  direction, which said scenarios address native surfaces "by uxtree path".

  Links: area The stack · draws on uxtree-spine D1, uxtree-spine D4 · amends mere:engine-split D53 · plans uxtree-spine P9 · summary Scenarios address an authored key, else role and name, and act by action id where one exists; pixel clicks only where nothing semantic exists.

- **D6. A JSON snapshot for tooling, and no more (Mark, 2026-11-11):** Evidence (second brief §6.6; E5, E6; first brief
  fork 9): guests see no tree (`app-host` emits named actions, `block-host` returns a view); the remote path carries
  chirograph semantics; no consumer reads the envelope across a boundary today; program-written text is JSON. Offered,
  fork F: no, for now (recommended); a JSON snapshot for tooling; a wire contract. He chose, against the
  recommendation: "A JSON snapshot for tooling". As put to him: the tree with envelopes can be dumped as JSON for
  diagnostics and the MCP surface, read-only, not a contract anyone builds against. What follows: the 2026-07-22
  refusal of uxtree as a wire contract stands. The snapshot is not a contract because it is read-only, it is for
  tooling, and it carries no stability promise. The diagnostics plan's redaction rule applies to it: products redact
  before buffering (P10). This answers the first brief's fork 9 as far as a read-only resource; invoking actions over
  MCP is not ruled (open question 5). Outcome: new; applies the 2026-07-22 refusal and the diagnostics plan's redaction
  rule.

  Links: area The stack · draws on uxtree-spine D1, mere:engine-split D23 · plans uxtree-spine P10 · summary The tree with envelopes can be dumped as JSON for tooling and a read-only MCP resource, with redaction; it is not a wire contract and the 2026-07-22 refusal stands.

- **D7. The lint: structure plus labels, bounds and unrouted actions, as a library (Mark, 2026-11-11):** Evidence
  (first brief F5, F7, fork 6; E5): three checkers exist and share nothing (`GraftError`, `NativeIds::prepare` with a
  26-line structural core, a test-only `traverse`); five `ux:` channels are declared in `mere-registry` and
  `git grep` finds no emitter; the June 2026 plan asked for this audit and no record shows it landing. Offered, fork
  6: checks structural only, plus labels, bounds and unrouted actions, plus stability across a frame pair; place a
  library, also gating publication, or a scenario verb only; emission by a sink trait, by the registry directly, or by
  `UxEvent`. Answer: "Structure plus labels, bounds and unrouted actions; a library (Recommended)". What follows: the
  checks are duplicates, cycles, dangling nodes and unreachable nodes, plus missing labels, missing bounds, an action
  with no route, and a node with no envelope. A side-effect-free library that hosts and tests call, with a scenario
  verb; it reports through a sink trait, with the registry's existing `ux:` channels as the first sink. Frame-to-frame
  stability checks come later, once stability classes exist in code. It does not gate publication (P7). Outcome: new;
  applies `mere:engine-split D53`'s third direction and `mere:engine-split D26` (diagnostics stays a library).

  Links: area The stack · draws on uxtree-spine D1, uxtree-spine D4, mere:engine-split D26 · plans uxtree-spine P7 · summary A side-effect-free lint library checks structure, labels, bounds, unrouted actions and missing envelopes, reports through a sink trait with the registry first, and does not gate publication.

- **D8. Events gain the address; the two dead pieces retire (Mark, 2026-11-11):** Evidence (first brief F6, F7, fork 7;
  E5): a parked chain of about 3,000 lines with no consumer: `ux-events` (2,183 lines, kept by D39),
  `incipit::forme::ux` (458 lines, no caller in three repositories), and the kernel's `descriptor_for` (376 lines in its
  file, whose own doc says "Today no host calls this"); `UxEvent::SurfaceOpened` names a surface kind and never an
  instance. Offered: leave it parked; add an optional address to `UxEvent`; retire the two dead pieces; both. Answer:
  "Events gain the address; the two dead pieces retire (Recommended)". What follows: `UxEvent` gets an optional node
  address from the envelope; `incipit::forme::ux` and `descriptor_for` are deleted; `ux-events` and `SurfaceId` stay
  (`mere:engine-split D39` keeps a crate with no dependents). `descriptor_for` is in `mere-kernel`, which stays in
  Mere: that deletion is a Mere change and touches `mere:engine-split D59`'s "no kernel code moves" only as a deletion
  (P8). Outcome: new; applies `mere:engine-split D39`; amends `mere:engine-split D59` by one deletion.

  Links: area The stack · draws on uxtree-spine D3, mere:engine-split D39 · amends mere:engine-split D59 · plans uxtree-spine P8 · summary UxEvent gets an optional node address; incipit::forme::ux and the kernel's descriptor_for are deleted; ux-events and SurfaceId stay.

- **D9. The generic a11y machinery is promoted into Cambium (Mark, 2026-11-11):** Evidence (first brief fork 8, F2;
  second brief §2.2, §6.7): two OS publication paths with two id policies, Cambium's minted ids and Turnstone's path
  hashes; `foreign_a11y` (799 non-test lines in ten files) names surfaces by UUID and trees by `TreeId`, and is the
  guest half that the diagnostics plan's M4 says the publisher lacks; Turnstone's bridge (`a11y_bridge.rs`, 323 lines)
  has generic parts (an action queue, an admission map keyed by `(TreeId, NodeId)`, `safe_initial`) and app-specific
  `Admission` variants. Offered: promote only what has a second user; promote the readers into uxtree; fold the bridge
  into `cambium-winit-a11y` for one publication path; audit first. Answer: "foreign_a11y and the generic bridge parts
  into Cambium (Recommended)". What follows: `foreign_a11y` moves into `cambium-winit-a11y` as its guest-tree support,
  delivering the diagnostics plan's M4; the OS bridge's action queue and generation map follow; Turnstone keeps only
  its admission variants. One publication path and one id policy; path-hashed ids stop reaching the OS. It is the
  largest change in this work, done as its own phase with headed checks (P11). Outcome: new; refines the diagnostics
  plan's M4 (the guest half is delivered here) and settles `mere:engine-split D53`'s fourth direction, the promotion
  audit.

  Links: area The stack · draws on uxtree-spine D3, uxtree-spine D4, mere:engine-split D102 · plans uxtree-spine P11 · summary foreign_a11y and the bridge's generic parts move into cambium-winit-a11y as guest-tree support; one publication path and one id policy; headed checks.

- **D10. One shared generation map in uxtree (Mark, 2026-11-18).** D4 and D9 use the same map implementation.
  Turnstone owns an instance for each window in P5. In P11, Cambium owns the instance for the moved native
  publisher and uses uxtree's map. Each publisher supplies its admission equality and rechecks its own source.

## Progress

- 2026-12-06: cut from the archived plan; nothing built.
