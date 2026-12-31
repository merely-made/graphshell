# The hosting contract

**Status (2026-12-06):** governing note. Written from the code on `main` at
`b9c9f840`. Where another document disagrees with this one about hosts, guests,
endpoints, carriers or nesting, this one wins and the other is corrected.

## 1. Terms

- **Endpoint.** An application's adapter beside its own truth. It offers
  projections, serves their resources and takes intents. In code: the traits in
  `graphshell-endpoint` (`ProjectionCatalog`, `ProjectionSource`,
  `PresentationSource`, `IntentSink`, with `ResumableProjectionSource` and
  `ProjectionNoticeSource` beside them). The application keeps its truth; the
  endpoint discloses scenes, never source data.
- **Host.** A role, as guest is: whatever opens a session on an endpoint, acts
  on what it gets and sends intents back. In the resident and the applications
  that is `graphshell-client`'s state with a Cambium view; in a relay it is a
  `Relay`, which shows nothing and offers the session onward.
- **Guest.** An endpoint as seen by the host that mounts it. Guest is a role,
  not a kind of program: the same endpoint is a guest to every host that mounts
  it.
- **Carrier.** What moves one session between a host and an endpoint: stdio,
  local, network, the WIT channel, the app door, WebRTC. A carrier admits a peer
  (who) and frames bytes. It adds no meaning.
- **Route.** The name under which a carrier's accepting side serves an
  endpoint, such as `mere/<domain>`
  ([remote mere route admission](2026-10-15_remote_mere_route_admission.md)).
  A route is neither an address nor a principal.
- **Session.** One admitted, negotiated conversation: `Open` negotiates version
  and capabilities after the carrier admitted the peer; then the verbs in
  `chirograph::CarrierRequestBody` (`Discover`, `Snapshot`, `Resource`,
  `ResourceChunk`, `Resume`, `Intent`, `Query`, `RetainedPages`, `Suspend`,
  `Close`); payload-free notices the other way.
- **Mount.** A place in a host's scene where a guest's projection is shown live.

**Scope, 2026-12-29.** These terms govern projections. A service can be
bound without mounting or opening a view. Under
[stack-components D4 to D6](../implementation_strategy/2026-12-29_stack_components_plan.md#decisions)
intents address a presented view. The blob, log and reservoir intent
paths still in the code are due to move to typed services. Rule 3 fixes
the projection stream, not the encoding of every service call. A WIT
binding of session operations preserves the sealed values and session
semantics; it need not serialize an outer carrier request for a direct call.

## 2. The rules

1. **Truth stays home.** An endpoint answers with scenes, resources and intent
   results. Nothing in the contract moves source data or native errors.
2. **The carrier says who; the session says what.** Admission is the carrier's
   handshake. `SessionOpen` carries no principal, and a carrier that cannot
   authenticate refuses `Open` (`chirograph::carrier`).
3. **One wire.** Every session stream is a CBOR Sequence of `CarrierRequest` and
   `CarrierOutput` items, keyframes and diffs inside sealed envelopes
   (`chirograph::wire`, engine split D210). Carriers below admission may wrap it;
   none changes it.
4. **Notices carry no data.** A notice says a projection advanced. The host
   resumes from its own last acknowledgement.
5. **Failures stay typed.** `CarrierError` keeps refused, disconnected and lapsed
   apart, and no layer should flatten them to a string. Two places do today:
   the WIT carrier turns `malformed` and `too-large` into
   `Refused(format!("{f:?}"))` (`graphshell-endpoint/src/wit/carrier.rs`), and
   `dispatch_common` writes every endpoint error as a message that the next
   host reads as a refusal.

Rules 1 to 5 describe the code. The next is a target the code does not yet
meet (section 4):

6. **Hosting is recursive.** A host may also be an endpoint. When it is, it
   re-offers what it mounts under its own authority, and rules 1 to 5 hold at
   every level.

## 3. What recursion requires

A host that re-offers a guest is a **relay**. A relay must:

- **R1. Name the mount.** A scene item can say which projection fills it: the
  endpoint (by route, never by address), the offer, and a grant scoped to that
  session. The host asks the guest for it per scene item, keyed by the item's
  `SourceRef`; the scene itself carries no address or grant (hosting relay D1).
  The opaque `LiveViewReferenceV1`, resolved by the producer's
  `LiveViewReferenceGate`, is the existing shape to build on.
- **R2. Forward generically.** One adapter turns any admitted session into an
  endpoint: requests in, the inner session's answers out. No per-application
  proxy.
- **R3. Attenuate authority.** The inner grant is at most the outer one. A relay
  passes host-asserted context (session, subject, application) and never passes
  delegation credentials
  ([app projection offers](../implementation_strategy/2026-10-30_app_projection_offers.md),
  Architecture, approved by Mark with no decision key).
- **R4. Pass notices up.** An inner notice becomes an outer notice. A relay never
  turns push into polling.
- **R5. Keep failures typed** across levels (rule 5). A relay may say that a
  failure came from beyond it, never from which hop, so the outer host learns
  nothing of the chain it was not granted (R3).
- **R6. Bound the chain.** A relay refuses a mount whose chain already contains
  it, and refuses past a maximum depth the person can set. The chain travels
  with the mount reference (R1) as the ordered routes it passed through, and a
  relay recognizes itself by its own route. It does not travel in
  `SessionOpen`, so rule 2 stands. Pending Mark's ruling: hosting relay D2.
- **R7. Match on every carrier.** A wasm guest can be a relay too: some WIT world
  both imports and exports `projection-session`, and that interface covers every
  session verb.

## 4. Where the code stands

| Rule | State on `main` |
|---|---|
| R1 | Partly. An endpoint lists the routes it mounts, and a WIT session opens one by route (wasm components plan, W5). Nothing ties a route to a scene item: `sceno::Representation::LivePane` is a presentation rung with no reference to what fills it; cartography gives it a focus frame. `LiveViewReferenceV1` exists but nothing places one in a scene. |
| R2 | Partly. `graphshell_endpoint::relay::Relay` re-offers a guest, one guest session per host, with session ids mapped both ways (2026-12-06). `graphshell-door`'s `ResidentMereProxy` still forwards one fixed route by hand. |
| R3 | Partly. The app offers path passes host-asserted viewer context only. Nothing checks attenuation across a second level, because there is no second level. |
| R4 | Partly. Push exists on admitted carriers. Over WIT, `take-notice` is a poll and `wait-notice` is an async function that a notice wakes through a relay, component or native, with no polling (`ProjectionNoticeSource::poll_wait`); an endpoint that cannot wake its waiter is asked again on a timer (wasm components plan, W4). |
| R5 | Met for relays: `CarrierFailure` carries the kind and a from-beyond flag, and `relay::Relay` reports both (hosting relay plan, P2). WIT's `failure` carries `disconnected`. A resume failure still crosses stdio and local carriers as a refusal. |
| R6 | Missing. |
| R7 | Met for one level. `projection-relay` imports and exports `projection-session`, and a fixture relay component passes the native transcript (hosting relay plan, P4). A relay component over several component guests serves each by its route (wasm components plan, W5). |

Implementations beside their own truth today: Turnstone, Knot, Isocosm and
Cleromancy outside this repository; the resident and fixtures inside it.
Woodshed has none.

## 5. Two levels of composition

There are two ways one application appears inside another, and this note
governs the first:

- **Projection mounting** (this note): across a carrier, scenes and intents
  only, crash-isolated, any language that speaks the wire.
- **Tree mounting** (`cambium/design_docs/cambium_docs/research/2026-10-06_app_composition_brief.md`):
  in process, a retained Cambium session joined as an AccessKit subtree, sharing
  focus and IME.

Open for Mark: whether tree mounting is a fast path of projection mounting
(same mount reference, chosen when both sides share a process) or stays a
separate contract.

## 6. Other documents

These documents describe parts of the contract. Each defers to this note:

- [Application projection offers](../implementation_strategy/2026-10-30_app_projection_offers.md)
- [Transport agnosticism note](2026-10-15_transport_agnosticism_note.md)
- [Guest blocks](2026-11-06_guest_blocks.md)
- [Guest runtime plan](../implementation_strategy/2026-11-21_guest_runtime_plan.md)
- [Mod projects plan](../implementation_strategy/2026-11-25_mod_projects_plan.md)
- [Portable application components](2026-12-31_portable_application_components.md)
- App composition brief (`cambium/design_docs/cambium_docs/research/2026-10-06_app_composition_brief.md`)

The work for R1 to R7 is planned in
[the hosting relay plan](../implementation_strategy/2026-12-06_hosting_relay_plan.md).

### Query continuations (Mere standards-scale D32, 2026-12-30)

A host sends each request after a grant. Offering QueryV3 on QueryV2 permits
an oversized row to cross the peer link in continuations, never a larger
page or another query. The reader counts UTF-8 bytes of the canonical JSON
row, including unbound positions. Every subsequent request carries its
byte index, the original query and the result address. A partial row is
private to the pending operation. Discard it on interruption. The result
address still covers the V2 variables and rows, rather than the fragments.
