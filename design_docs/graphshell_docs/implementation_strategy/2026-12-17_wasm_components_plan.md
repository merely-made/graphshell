# Wasm components: use what the component model gives us

**Status: in progress, 2026-12-17.** W1 and W2 have landed. W3, the typed
contract (D1), has landed, with Turnstone and Woodshed on it. W4 and W5 have
landed. What is left is under Open.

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

### W5. More than one guest in a relay (landed)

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
- 2026-12-17: WIT's `take-notice` could not report a lapse, so a host that
  waited on a guest's session had to call the blocking `wait-notice`. Since W3
  it returns a `failure`, and `WitServer::poll_notice` is gone.
- 2026-12-17: wit-bindgen leaves out types a world never names, so a guest
  that invokes a `cross_*!` macro sets `generate_unused_types`.
- 2026-12-17: a component built against an interface of types alone imports it
  by name. `document-host`'s check reads the import's own type and asks for no
  grant when it holds nothing to call.
- 2026-12-17: Wasmtime caps what a guest hands over in one call with
  `set_hostcall_fuel`, 128 MiB unless set. `Budget::transfer_bytes` sets it to
  32 MiB, above the largest value any host takes, so that a host still refuses
  an oversized value by name.
- 2026-12-17: the pinned envelope vectors conform to RFC 8949 section 4.2.1,
  checked by a reader written from the RFC and not by the encoder
  (`chirograph/tests/deterministic.rs`). No byte changed. The one choice
  section 4.2.2 leaves open is now written in the schema: a float stays a
  float when its value is whole.
- 2026-12-17: on Pulley an unoptimized host runs a guest slowly enough for
  ten seconds to pass before 5e7 units of fuel. `Budget::pure` therefore
  keeps its fuel at 5e9, so that a release build exhausts the fuel first.
  That order on a release Pulley build is estimated from the guest runtime
  plan's readings and has not been measured.

- 2026-12-17: wit-bindgen 0.58's `inter-task-wakeup`, which lets one guest call
  wake another's wait, trapped: it cancelled a stream read that was still in a
  waitable set. 0.64 takes it out first, so every guest here is on 0.64.
- 2026-12-17: a synchronous export may not block, and dropping an async import
  that is still running blocks. A relay therefore lets go of its inner wait in
  `end_wait`, from the wait's own task, and never from the session's drop.
- 2026-12-17: Wasmtime refuses to drop a session a call still borrows, so
  `ProjectionGuest` closes by suspending, letting the wait end, and dropping.
- 2026-12-17: `guest-build` only warned when a guest failed to build, and the
  tests then ran the last component that had. It now removes that component, so
  they fail.

- 2026-12-17: `WitServer` asked its endpoint for every session's notices on each
  look, so a relay waiting on one guest called into all of them.
  `poll_notice_for` names the session, and a relay asks only the guest behind it.

## Open

- A mount is named on the WIT session only. The stdio and local carriers still
  reach one endpoint per channel, and `CarrierRequestBody::Open` has no route.
- A relay runs one call at a time, so a guest that computes up to its budget
  holds up the calls behind it, whichever guest they are for.
- No host gives a script the network. Turnstone passes no `NetFetcher` and an
  empty origin list (`src/mod_projects.rs`, `mod_projects/page.rs`), so a mod
  granted `network` links `net` and every fetch is refused. Closing it needs:
  - Turns off the UI thread. Turnstone runs `turn` and `turn_page` on it, so a
    fetch would freeze the window for up to `Quota::fetch_wait`. `PageScript`
    now has the split this needs: `run_turn` over its copy, on any thread, and
    `replay` onto the live page.
  - A `NetFetcher` over netfetcher with credentials omitted, limits from
    `BrowserClientLimits`, and none when `TURNSTONE_OFFLINE` is set. It checks
    every redirect hop with `host_in_origins`, now public; `document-host`
    checks only the first address.
- Parser documents and command payloads are still sealed bytes inside typed WIT
  (`parsed.document`; command-surfaces D24).
- The conformance interface `script-witgen` is checked against has no async
  function, so that form is covered only by the projection session's own tests.
- Command surfaces D24 gives commands a WIT contract with CBOR payloads. D1
  was asked about projection sessions and scenes, so D24 is unchanged until
  Mark is asked.
- The document a parser returns is an inker payload. Whether it is recursive
  has not been checked, and D1 did not cover it.
- W3 and W4 changed `mere:script@0.1.0` without a new version. A component built
  before it fails to instantiate, with the mismatched type named.

## Progress

- 2026-12-17: W1 landed in `d1cdc403`.
- 2026-12-17: W2 landed. D1 ruled; W3 started.
- 2026-12-17: W3 landed in this repository. `graphshell_endpoint::values` holds
  the generated types and their conversions to sceno's, vector-sheet's and
  chirograph's; `script-witgen` generates the conversion to wit-bindgen's and
  Wasmtime's types, which also replaced `settings-wit`'s hand-written bridge;
  `import_session!` and `export_session!` are the projection session inside a
  component. The tests of the six guest hosts pass on the compiler. Not yet run
  since: Pulley for `app-host`, `mod-host` and `document-host`.
- 2026-12-17: Woodshed (`c5bdce22`) and Turnstone (`f794e70f`) are on W3.
  Woodshed's signed component, transpiled with jco 1.37.0 and run in Turnstone's
  own worker in a browser, gave the same claim, rows, choices, attributes, scenes
  and sheets as `GuestAdapter` did natively. Two faults showed up there and were
  fixed in Turnstone: its WASI shim lacked `exit-with-code` and the two clocks'
  `now`, which a std guest built with Rust 1.100 imports, and JSON needs
  `JSON.rawJSON` for the 64-bit `generation` of a scene.
- 2026-12-17: W4, fetching. `net.fetch` and `handle-event` are WIT async
  functions, WASI 0.3's form, which Wasmtime runs by default since 46. The host
  implements `fetch` without holding the store, so a script can have several open.
  `guest_sandbox::Waits` leaves the time a guest stands still for a fetch out of
  its deadline, up to `Quota::fetch_wait`; a script that computes while a fetch is
  open still meets the deadline. Tested on the compiler.
- 2026-12-17: W4, notices. `wait-notice` is a WIT async function.
  `ProjectionNoticeSource::poll_wait` and `Carrier::poll_wait` replace the
  blocking wait, so a provider or a relay is woken by what it waits on, and a
  session's other calls go on meanwhile. A lapse ends the wait, and `suspend` ends
  it too, refused. An endpoint that cannot wake its waiter is asked again on a
  timer. Tested natively over OS pipes and with a component relay
  (`app-host/tests/waits.rs`): a quiet wait wakes nobody until a notice is raised.
- 2026-12-17: W5. `projection-session` gains `mounts`, and `discover` and `open`
  take the route of one, so a component reaches any number of guests through the
  one interface and offers them again by the same routes. `Relay::mount` adds a
  guest, and `Connect` is told which to reach. A gate refuses a mount unless it
  implements `open_mount`, so admission to an endpoint is not admission to what it
  mounts. `SharedRelay` may cross threads, so a native relay over component guests
  can serve a component. `app-host/tests/mounts.rs` runs a relay component over
  three component guests: one traps and one lapses, with waits open on two of them,
  and the third is served throughout.
- 2026-12-17: app-, mod- and document-host pass their suites on Pulley and on the
  compiler, in release, at `c7a3b240`.
- 2026-12-18: `document-host` is ready for a networked embedder. `PageScript`
  splits a turn into `run_turn` and `replay`. A fetch address is parsed once, by
  the WHATWG parser, and the backend is given that parser's serialization: the
  hand-written reading let `http:/other.test://named.test/` pass as `named.test`
  while a browser client would have gone to `other.test`.
