# I2P release receiving, web serving and publishing in Djinn

**Status: landed, 2026-12-30.** Phases 3 to 5 of I2P support in `mere-resident` and `release-gateway`, paired with `murm/design_docs/2026-12-30_i2p_holder_plan.md`.

## Decisions

- **D1. Receive, serve and publish releases over I2P beside Tor (Mark, 2026-12-30).** New. "Murm takes Emissary from its main branch, then Djinn's release keeper can receive and serve releases over I2P, beside Tor." An I2P destination comes from an unassociated key linked to no persona (`retinue/design_docs/2026-11-02_i2p_sam_seam_plan.md`, 2026-11-05), and `murm-i2p` stays beside external routers such as i2pd (2026-11-14).

  Links: area The stack · draws on mere:release-log D3, mere:release-log D4, mere:release-log D11 · plans i2p-release-holder · summary Djinn receives, holds, serves and publishes signed releases over I2P beside Tor, using unassociated keys and either embedded Emissary or a loopback SAM bridge.

## Phases and done-conditions

### Phase 3. Djinn receives and serves releases over I2P

- Add a default-off `i2p` feature to `mere-resident` (`murm-i2p`, `murm-holder/i2p`, `murm-resolve/i2p`, `transport/i2p-transport`) and an I2P module beside `resident_holder/onion.rs`. When built without `i2p`, requesting I2P in holder, web or release settings refuses with a clear message naming the `i2p` feature.
- Run one shared I2P router handle for all of Djinn: either an embedded `murm_i2p::EmbeddedRouter` supervised with increasing restart backoff and observable state, or an external SAMv3 bridge on a loopback `SocketAddr`. Carrying transit traffic and publishing the router's address both default to `false` under owner settings.
- Persist two distinct `UnassociatedKeypair`s under the holder lane's own `i2p/` directory with owner-only permissions: one for receiving and serving Murm release streams (`mi2p1.` ticket), and a second for serving HTTP web pages through `release-gateway`. Derive neither from any persona, device, Tor or iroh key.
- Split `resident_holder.rs` under the 600-line ceiling and make the holder lane's carriers a list (`iroh`, `i2p`, or both). With I2P only, open zero iroh endpoints, require zero relays, mount no `NoiseTcpAdapter`, and never fall back to direct routes or iroh. Accept pushes, acknowledgements and reader pulls over I2P through `HolderService::with_signer`, and follow `i2p:` hints during refresh.
- Restate `HolderLaneSettings::web` as an address-hiding rule: web serving is permitted when every enabled ingress hides IP addresses (relay-only iroh, I2P, Tor). Refuse direct `peer_tickets` and `noise+tcp://` hints with a message naming the offending entry.
- Add `Route::I2p` to `release-gateway` with observer disclosures, serve HTTP over the second I2P destination via `Gateway::connection`, and surface router state plus both I2P addresses and their reachability in status.
- Done when, over `SamFixture` without network access: an I2P-only holder with zero relays and zero iroh endpoints receives a release, serves it to a Murm reader and over HTTP after the publisher drops, answers 404 for a tampered release, refuses direct tickets and direct hints naming the entry, preserves both destinations across a restart, reports and recovers from a router stop, and leaves all existing `release_*` tests passing.

### Phase 4. Djinn publishes to an I2P holder

- Teach `ReleaseLaneSettings` and `ReleasePublisher` (`src/resident_releases.rs`) to accept `mi2p1.` holder tickets alongside iroh tickets. When all configured holders are `mi2p1.` tickets, open zero iroh endpoints and require zero relays.
- Push editions, content slices and acknowledgement requests over I2P through `TransportDialer` using a fresh `UnassociatedKeypair` per publisher run, matching the iroh side's unlinked dialer posture.
- Write `i2p:<ticket>` hints into signed editions for I2P holders and document in `host/ports/mere-resident/README.md` that hints inside signed editions are public and permanent, along with what I2P hides and does not hide.
- Done when: an integration test over `SamFixture` publishes a site from one resident to an I2P-only holder resident, observes `ReplicationStatus::Replicated` from the holder's I2P receipt, closes the publisher, and reads the verified page from the holder.

### Phase 5. Public I2P qualification

- Add an ignored live test in `host/ports/mere-resident/tests/all/` modelled on `release_onion.rs` that publishes and serves a release over the public I2P network with zero relays configured, checks 404 on a tampered log and `/gateway.json` on the live I2P web destination after the publisher closes.
- Record or hand over numbered steps for opening the held `.b32.i2p` page in an I2P-configured browser with the publisher closed.
- Done when: `cargo test -p mere-resident`, `cargo test -p mere-resident --features i2p,tor`, the live I2P test, and `prek run --all-files` pass.

## Findings

- 2026-12-30: `src/resident_holder.rs` is 579 lines and `src/resident_releases.rs` is 576 lines at `962943a2a`; both sit near the 600-line ceiling and split cleanly into focused submodules before adding I2P carriers and settings.
- 2026-12-30: `Personae`'s `UnassociatedKeypair` (`dramatis` `identity/crates/personae/src/unassociated.rs:14-36`) exposes `generate`, `seal` and `unseal` with no raw-seed constructor, while `djinn-custodian` never exports unassociated secret material over `custody-wire`. Storing a random 32-byte seal key alongside `UnassociatedKeypair::seal` output in an owner-only `release-holder/<persona>/i2p/` directory preserves `UnassociatedKeypair` typing across restarts with zero link to vault, persona or device keys.
- 2026-12-30: Without `[profile.dev.package.emissary-core] debug-assertions = false` in `host/Cargo.toml`, a debug build of the live public I2P test (`a_held_release_opens_over_public_i2p_after_its_publisher_leaves`) built tunnels in 68.6 s and replicated + acknowledged the release in 71.0 s, then panicked the embedded router worker on `debug_assert!(false)` at `emissary-core/src/transport/ssu2/peer_test/mod.rs:1232` when a remote peer test supplied a Charlie `RouterInfo` lacking a dialable IPv4 SSU2 address (in release mode Emissary logs at `debug` and returns). `host/Cargo.toml` now carries `[profile.dev.package.emissary-core] debug-assertions = false` alongside `murm/Cargo.toml`.
- 2026-12-30: When a publisher or follower builds its transient client SAM tunnels before a remote holder publishes its LeaseSet, reusing that transient SAM session across redials hits stale negative LeaseSet state in Emissary. Dropping the transient client session on failed rounds (`fresh_session_per_redial`, matching `retinue/crates/retinue/src/endpoint/i2p.rs`) with a 90 s dial timeout recovers cleanly on the next retry once the holder comes online.

## Progress

- 2026-12-30: plan opened on branch `i2p-in-djinn` from `962943a2a`.
- 2026-12-30: Phases 3 and 4 landed. `mere-resident` (`i2p` feature) supervises one shared `I2pRouter` (embedded Emissary or loopback SAM), persists distinct sealed unassociated receiving and web keys in owner-only `release-holder/<persona>/i2p/`, accepts pushes/acknowledgements/reads and `i2p:` refresh hints with zero iroh endpoints and zero relays when configured for I2P alone, serves HTTP pages through `release-gateway` (`Route::I2p`), and publishes to `mi2p1.` holders with `i2p:` edition hints. All `SamFixture` and resident suites pass (`523 passed, 0 failed` under `--features i2p,tor`).
- 2026-12-30: Phase 5 landed. `a_held_release_opens_over_public_i2p_after_its_publisher_leaves` passed end to end over the public I2P network in 251.0 s (holder tunnels up at 127.4 s, published and acknowledged at 173.7 s, publisher closed, cold Murm reader fetch at 190.0 s, HTTP 200, tampered 404 and `/gateway.json` verified over the `.b32.i2p` web destination at 248.4 s).
