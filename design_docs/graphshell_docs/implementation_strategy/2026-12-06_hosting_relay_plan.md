# Hosting relay plan

**Status (2026-12-06):** in progress. P1's adapter is built and tested in the
contract root; its resident adoption, and P2 to P6, are open. D1 ruled; D2 open.

Governed by [the hosting contract](../technical_architecture/2026-12-06_hosting_contract.md).
This plan builds what that note's R1 to R7 require and `main` lacks: a host that
re-offers what it mounts, on every carrier, wasm included.

## Phases

### P1. One adapter from carrier to endpoint (R2)

`graphshell_endpoint::relay::CarrierEndpoint<C: Carrier>` implements every
endpoint trait by forwarding to the carrier, with `CarrierError` as its error
and the descriptor read once at discovery. Behind the `relay` feature.

Done when:
- a guest relayed once, and relayed twice, gives the same transcript as the
  guest hosted directly, notices included (`relay_tests.rs`); **met 2026-12-06**;
- `graphshell-door`'s `ResidentMereProxy` keeps its worker thread and becomes a
  `Carrier` wrapped in `CarrierEndpoint`, with no per-verb forwarding left and
  `host/` tests unchanged.

### P2. Typed failures across a relay (R5)

`dispatch_common` writes every endpoint error as a `CarrierFailure` message, so
the next host reads an inner disconnection as a refusal. `CarrierFailure` gains
a kind (refused, disconnected, lapsed) and a flag saying the failure came from
beyond the answering relay, never which hop, in a protocol 1.4 that older peers
read as refused. The WIT carrier stops writing `Failure` as a Debug string:
`malformed` becomes a disconnection and `too-large` a refusal in plain words.

Done when an inner disconnection reaches a host two relays up as a
disconnection marked as from beyond, a 1.3 peer still decodes the failure, and
no `format!("{f:?}")` is left on a failure path in `wit/carrier.rs`.

### P3. The WIT session matches the wire (R7, first half)

`projection-session` gains `query` and `retained-pages`. The generated bindings
and the `script-wire` golden file are regenerated.

Done when the WIT carrier passes the same transcript as the local carrier for
every verb in `CarrierRequestBody`.

### P4. A wasm guest that hosts (R7, second half; R4)

A `projection-relay` world imports and exports `projection-session`. A fixture
component wraps the session it imports in `CarrierEndpoint` (through
`WitCarrier` over its imports) and exports it.

Done when the fixture relay component, run by the WIT host, passes the
transcript, and an inner notice arrives at the outer host without an extra poll
loop in the relay.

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

## Progress

- 2026-12-06. P1: `relay::CarrierEndpoint` and its tests.
