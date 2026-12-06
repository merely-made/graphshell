# Hosting relay plan

**Status (2026-12-06):** in progress. P1's relay runs on real WIT carriers;
P2 to P4 are met; P1's resident adoption, P5 and P6 are open. D1 ruled; D2
open.

Governed by [the hosting contract](../technical_architecture/2026-12-06_hosting_contract.md).
This plan builds what that note's R1 to R7 require and `main` lacks: a host that
re-offers what it mounts, on every carrier, wasm included.

## Phases

### P1. One adapter from carrier to endpoint (R2)

`graphshell_endpoint::relay::Relay` answers its hosts as an endpoint and
holds one guest session, on its own carrier, for each session it opens for
them. It mints its own session ids and maps them both ways in every request,
answer and notice. It opens each guest session with the host's `SessionOpen`,
so the host's capabilities reach the guest, and speaks no newer protocol
version than its own build, since it decodes and re-encodes everything.
`Connect` is told which host session it is opening for. `SharedRelay` makes
one relay both the endpoint and the session gate a `WitServer` needs, so a
channel that ends closes its guest sessions. Its error, `RelayError`, keeps the
carrier's kind; a disconnection or lapse ends that outer session and repeats
for every later call on it. Behind the `relay` feature.

Done when:
- two hosts on one relay, and a relay of a relay, keep separate sessions and
  notices against a guest carrier that refuses any session but its own; a
  guest's disconnection or lapse reaches the host as one and ends only that
  session; the host's capabilities reach the guest (`relay_tests.rs`);
  **met 2026-12-06**;
- a relay served by `WitServer`, reached by hosts through `WitCarrier`, with
  the fixture guest behind its own `WitServer` over OS pipes: capabilities,
  snapshot, resource, intent and notice cross; two sessions on one channel stay
  apart; the channel's end closes the guest sessions; a guest revocation
  reaches the host as a lapse (`tests/relay_over_wit.rs`); **met 2026-12-06**;
- `graphshell-door`'s `ResidentMereProxy` keeps its worker thread and becomes a
  `Connect` behind a `Relay`, with no per-verb forwarding left and
  `host/` tests unchanged.

### P2. Typed failures across a relay (R5): met

`CarrierFailure` carries a kind (refused, disconnected, lapsed) and a flag
saying the failure came from beyond the endpoint that answered, never which
hop. Each endpoint trait has a defaulted `failure` that reports a refusal; the
relay overrides it, so `dispatch_common` and `WitServer` write a relayed
failure with its kind. The relay's own refusal of a session it does not hold
is the one failure not marked as from beyond. Over WIT a lapse crosses as
`revoked` or `expired` on the call that meets it, and a disconnect as WIT's
`disconnected` (added after review; the first P2 commit sent it as a
refusal). The WIT carrier writes `malformed` and `too-large` in plain words.

Met by `relay_tests.rs` (a disconnect and a lapse two relays up;
the relay's own refusal), `failure_wire` in chirograph's `carrier.rs`, and
`tests/relay_over_wit.rs` (the first call after a revocation is a lapse).

Where it differs from the plan as written:

- No protocol 1.4. A refusal encodes byte for byte as 1.3 did, a 1.3 failure
  decodes as a refusal, and a 1.3 reader keeps the message of a newer one,
  all tested. The fields are additive, so a version adds nothing a peer can
  act on.
- `malformed` stays a refusal. A payload that does not decode is a bad call,
  and the channel under it is still sound.
- The guest's session id on `SessionOpened` is deferred: Turnstone builds
  `SessionOpened` literals in two places, and the field breaks them. A relay
  still reads the id from the first offer.
- `dispatch_common`'s resume closure still returns a `String`, so a resume
  failure crosses stdio and local carriers as a refusal. Changing the
  closure's type touches every carrier's caller; it belongs with P4.

### P3. The WIT session matches the wire (R7, first half)

`projection-session` gains `query` and `retained-pages`. The bindings are
generated at build time from `world.wit`; no golden file covers this
interface (script-witgen's golden covers only the conformance interface).

Done when the WIT carrier passes the same transcript as the local carrier for
every verb in `CarrierRequestBody`. **Met 2026-12-06.** The shared call script
(`wit::testkit::run`) now asks a query page and a retained-pages read, and the
app-host component guest runs it and matches the native transcript.
Retained pages is only exercised as a refusal: the fixture keeps no text.

Fixed after review: the new verbs first sent their full request, session id
included, breaking the interface's rule that no argument names a session.
`resume`, `query` and `retained-pages` now take `ResumeAsk`, `QueryAsk` and
`RetainedPagesAsk`. The component guest was also being built against
graphshell `main` by git, so the first P3 commit never compiled its guest
change and the test ran a stale artifact. app-host's build script now
patches the guests onto this checkout's contract crates.

### P4. A wasm guest that hosts (R7, second half; R4)

`WitServer::session_wait_notice` waits by polling the endpoint every 5 ms,
because `ProjectionNoticeSource` offers no blocking form. A relay therefore
polls at every level. `ProjectionNoticeSource` gains a wait with a deadline,
defaulted to the poll, which a relay answers by waiting on its guest carriers.


A `projection-relay` world imports and exports `projection-session`. A fixture
component relays the session it imports with `Relay` (through
`WitCarrier` over its imports) and exports it.

Done when the fixture relay component, run by the WIT host, passes the
transcript, and an inner notice wakes the outer host's `wait-notice` with no
sleep loop at any level.

**Met 2026-12-06**, with the limits below.

- `ProjectionNoticeSource::wait_notice(session)` blocks, defaulted to
  `None` (the caller polls). The plan promised a deadline; the wait shipped
  without one. It ends with a notice, a lapse, or the channel (open below). `WitServer` asks it before sleeping and counts the
  sleeps it still takes (`notice_polls`). `Relay` waits on the one guest
  carrier behind the session.
- `world projection-relay` imports and exports `projection-session`.
  `app-host/guest-relay` is the fixture component: the same `WitServer`,
  over a `GatedRelay` whose carriers run on its imports. app-host's
  `tests/relay.rs` hosts it and runs the call script against its export;
  the transcript matches the native one. The relay's own door does the
  revoking there; the imported provider never revokes.
- `tests/relay_over_wit.rs` shows the no-polling wake natively: a notice
  raised in the guest fixture reaches the host through the relay over OS
  pipes, and neither server slept.

Limits: the inner side of the component test is a native provider reached
through the component's imports, not a second component. The no-polling
proof is native; inside the component the wait reaches the host's native
server, which polls a fixture that cannot block. A relay waiting on one
session holds every other session on it until the wait ends, and a door
revocation during a wait shows only when the wait returns.

### P5. Naming the mount (R1)

A scene item shown as `LivePane` can be filled by a named projection. Needs
ruling D1.

Done when a host mounts a guest's projection at a scene item from the guest's
own answer, with no address in the scene and the grant checked by the guest.

### P6. Bounding the chain (R6, R3)

A relay refuses a mount whose chain already contains it, and past a depth the
person sets (default 4). Each level passes on at most the authority it holds.
Needs ruling D2.

Done when a two-relay loop is refused at open, depth 5 is refused under the
default, and a relay cannot widen an inner grant.

### Open beside the phases

- A guest session that dies is found only on the next host call; a relay
  should watch its guest carriers and end the outer session itself.
- A host that vanishes without `Close` leaves its guest session open unless
  its server reports the end; `WitServer` does (D19), the stdio and local
  carriers have no session plane to report it.
- `Relay::suspend` forwards `Suspend`; `WitServer` does not call it yet.
- `SharedRelay` is `Rc<RefCell>` and `serve` blocks on one channel, so a
  relay serves one channel at a time, and a slow guest stalls every host on
  it. Two hosts today means two sessions on one channel. P4 needs a relay
  that serves channels on their own threads.
- The notice wait has no deadline (P4 promised one). A host whose grant is
  revoked mid-wait stays parked until the guest speaks or the channel drops,
  and in wasm a blocked import freezes the component for every session on
  it. Needs a deadline on `wait_notice` and on the WIT verb, or a wait the
  door can interrupt.
- `projection-relay` imports one `projection-session` interface, so a wasm
  relay mounts one guest, fixed when the component is linked. R1 names
  guests by route at run time. P5 and P6 need an import that opens a
  session by route, or the relay stays on the native side.
- A failure's `beyond` flag survives the wire but not `into_error`:
  `CarrierError` has no place for it, so each relay re-derives it. Correct
  today, since a relay marks every inner failure as from beyond; lost if a
  host ever needs the hop count.
- `mere:script` is still `@0.1.0` after the WIT changes (two verbs, three ask
  types, a `disconnected` failure). No app ships a provider component; only
  Turnstone's mod starter fixture copies the text.

## Decisions

- **D1. Where the mount reference lives.** Ruled 2026-12-06 (Mark): (a), the
  host asks the guest for a mount reference keyed by the scene item's
  `SourceRef`, so the scene stays free of addresses and grants. Not (b), a field
  on `LivePane` in `sceno`.

Open for Mark:

- **D2. How a relay learns the chain.** (a) The mount reference carries the
  ordered routes it passed through, and each relay checks for its own route
  (recommended; `SessionOpen` stays free of anything a peer asserts, rule 2).
  (b) `SessionOpen` carries the hop list. (c) Each relay keeps a table of what
  it mounts and checks only itself, which cannot see a loop through another
  relay.

## Findings

- 2026-12-06. `wit/carrier.rs` maps every WIT `Failure` but revoked and expired
  to `CarrierError::Refused(format!("{f:?}"))`, so a malformed payload reads as
  a refusal (found in review).
- 2026-12-06. `ResidentMereProxy` (`host/crates/graphshell/graphshell-door/src/resident_mere_proxy.rs`)
  forwards six verbs by hand with `String` errors, so it already flattens
  disconnection into a message one level down.
- 2026-12-06. `dispatch_common` (`crates/graphshell-endpoint/src/lib.rs`) maps
  every endpoint error to `CarrierFailure { message }`, and `LocalCarrier` reads
  every failure as `CarrierError::Refused`. P2 exists because of this.
- 2026-12-06. `WitCarrier` already runs over "a component's imports"
  (`crates/graphshell-endpoint/src/wit/mod.rs`), so P4 needs a world, not a new
  carrier.

- 2026-12-06. The first adapter forwarded outer session ids to the guest
  unchanged. `WitCarrier::same` (`wit/carrier.rs`) adopts the first id it sees
  and refuses any other, and `WitServer::collect_notices` drops notices for
  sessions it does not hold, so a second host broke and its notices vanished
  (found in review). Sessions are now mapped per host.

- 2026-12-06. `WitServer` holds its endpoint and its gate apart, while a
  relay's sessions belong to both; `SharedRelay` is one relay cloned into both
  places (found in review).

## Progress

- 2026-12-06. P1: `relay::Relay`, one guest session per host, and its tests.
- 2026-12-06. P1: `SharedRelay`, the relay on real WIT carriers, version clamp,
  host context for `Connect`, `Relay::suspend`.
- 2026-12-06. P3: `query` and `retained-pages` on the WIT session, through
  `WitServer`, `Calls` and `WitCarrier`; the fixture endpoint answers queries.
- 2026-12-06. P2: typed `CarrierFailure`, relay `failure` overrides, WIT lapse
  on the first call, plain-word WIT faults.
- 2026-12-06. P4: blocking notice wait, `projection-relay` world, relay
  guest component and its transcript test.
- 2026-12-06. Review fixes: `GatedRelay` puts the server's own door in front
  of the relay (admit and mint the id first, recheck door then guest, close
  both); WIT `failure` gains `disconnected`; session-free asks; the call
  script covers query and retained pages; guests build against the checkout.
