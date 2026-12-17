# Wasm components: use what the component model gives us

**Status: in progress, 2026-12-17.** W1 and W2 have landed. W3, the typed
contract, is ruled (D1) and being built.

Mark, 2026-12-17: "we're not making full use of webassembly, wasi, wit, wasm
component model… you keep dipping your toes in with dependencies then making
up half of what they give us or not wiring it. Follow through. Close the
loop. That's the goal: using these well, for modularity, sandboxing, etc., to
their best effect."

## Decisions

- **D1. WIT types at the component boundary (Mark, 2026-12-17).** New.
  Asked whether to type everything in WIT except bytes that are hashed or
  signed, replacing the payload rulings: “Go forth”
  The projection session's requests, replies and errors are WIT types, and so
  are the scenes block adapters and viewers return. Projection keyframes and
  diffs stay sealed deterministic CBOR, because their digest is over the
  bytes and the component model's value encoding admits more than one form
  of a value. That CBOR is cited to RFC 8949 section 4.2, with COSE (RFC
  9052) where it is signed, in place of the CBOR::Core draft.
  It replaces the opaque CBOR payloads of `mere:capability-door` D13 and D15
  and the part of engine split D209 that covers block and viewer payloads.
  The rest of D13 and D15 stands: one resource per Open holds the session id,
  every method rechecks authority, a lapse is a typed failure, drop is Close,
  a 1 MiB cap is checked on both sides, and native channels carry the calls
  in wRPC's value encoding.

  Links: area The stack · draws on mere:capability-door D18, mere:capability-door D19 · replaces mere:capability-door D13, mere:capability-door D15 · summary Type the component boundary in WIT and keep only hashed or signed bytes as sealed deterministic CBOR under RFC 8949

## Phases

### W1. One sandbox (landed)

Every component host runs its guests in `guest-sandbox` on one `Budget`, and
`guest-build` builds their fixtures. Done when the five hosts hold no engine,
limit, WASI, log or watchdog code of their own, and the sandbox's tests pass
on the compiler and on Pulley.

### W2. A host for projection guests (landed)

`app_host::projection` hosts a `projection-provider` or `projection-relay`
and serves a native session to a component that imports one. Done when the
consumer and relay transcripts run through it and match the native one.

### W3. The typed contract

- The `projection-session` interface has no `payload`. Its requests and
  replies are records and variants, and an envelope is a named byte list used
  only for keyframes and diffs.
- One set of conversions between chirograph's types and WIT's serves the
  native bindings, Wasmtime's and a guest's, as `settings-wit` does.
- `block-adapter` and `viewer` return a typed scene and sheet.
- The native and component transcripts still agree, and values at the edges
  of each type cross every binding unchanged.
- `envelope.rs` and `projection.cddl` cite RFC 8949, and a test checks the
  published vectors against its section 4.2 rules.
- Turnstone, Woodshed and the other consumers build against it.

### W4. Waiting and fetching

- A guest can wait for a notice without a poll on either side, and an
  embedded wait ends when its session lapses.
- `net.fetch` does not block the host thread, and its time does not count as
  the guest's own running time.

### W5. More than one guest in a relay

- A relay component re-offers more than one mounted guest, and a lapse or a
  trap in one leaves the others served.

## Findings

- 2026-12-17: the Component Model's `Binary.md` defines an encoding for
  values, gated as unreleased. wRPC uses it and `script-wire` implements it.
  Its LEB128 lengths may be padded, so equal values can have unequal bytes.
- 2026-12-17: WIT types cannot be recursive. `sceno::Scene` is flat tables
  that name each other by id, so it needs no recursion.
- 2026-12-17: RFC 8949 (STD 94) and RFC 9052 (STD 96) are Internet
  Standards. CBOR::Core is an individual draft whose revision 25 expired on
  2026-07-29.
- 2026-12-17: WIT's `take-notice` cannot report a lapse, so a host that waits
  on a guest's session has to call the blocking `wait-notice`.
  `WitServer::poll_notice` reports it for a native session.
- 2026-12-17: on Pulley an unoptimized host runs a guest slowly enough for
  ten seconds to pass before 5e7 units of fuel. `Budget::pure` therefore
  keeps its fuel at 5e9, so that a release build exhausts the fuel first.
  That order on a release Pulley build is estimated from the guest runtime
  plan's readings and has not been measured.

## Open

- Command surfaces D24 gives commands a WIT contract with CBOR payloads. D1
  was asked about projection sessions and scenes, so D24 is unchanged until
  Mark is asked.
- The document a parser returns is an inker payload. Whether it is recursive
  has not been checked, and D1 did not cover it.

## Progress

- 2026-12-17: W1 landed in `d1cdc403`.
- 2026-12-17: W2 landed. D1 ruled; W3 started.
