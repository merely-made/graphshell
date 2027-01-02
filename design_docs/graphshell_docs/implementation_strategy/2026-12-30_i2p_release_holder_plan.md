# I2P release receiving and web serving in Djinn

**Status: built and merged to `main`, 2027-01-02.** Phases 3 to 5 of I2P support in `mere-resident` and `release-gateway` (including publishing to I2P holders as specified in the build brief), paired with `murm/design_docs/2026-12-30_i2p_holder_plan.md`.

## Decisions

- **D1. Receive and serve releases over I2P, beside Tor (Mark, 2026-12-30).** New. "Murm takes Emissary from its main branch, then Djinn's release keeper can receive and serve releases over I2P, beside Tor." An I2P destination comes from an unassociated key linked to no persona (`retinue/design_docs/2026-11-02_i2p_sam_seam_plan.md`, 2026-11-05), and `murm-i2p` stays beside external routers such as i2pd (2026-11-14).

  Links: area The stack · draws on mere:release-log D3, mere:release-log D4, mere:release-log D11 · plans i2p-release-holder · summary Djinn's release keeper receives and serves signed releases over I2P, beside Tor, using unassociated keys and either embedded Emissary or a loopback SAM bridge.

## Phases and done-conditions

### Phase 3. Djinn receives and serves releases over I2P

- Add a default-off `i2p` feature to `mere-resident` (`murm-i2p`, `murm-holder/i2p`, `murm-resolve/i2p`, `transport/i2p-transport`) and an I2P module beside `resident_holder/onion.rs`. When built without `i2p`, requesting I2P in holder, web or release settings refuses with a clear message naming the `i2p` feature.
- Run one shared I2P router handle for all of Djinn: either an embedded `murm_i2p::EmbeddedRouter` supervised with increasing restart backoff (resetting after a long healthy run) and observable state, or an external SAMv3 bridge on a loopback `SocketAddr`. Carrying transit traffic and publishing the router's address both default to `false` under owner settings.
- Persist two distinct `UnassociatedKeypair`s under the holder lane's own `i2p/` directory with owner-only permissions checked on Unix and Windows: one for receiving and serving Murm release streams (`mi2p1.` ticket), and a second for serving HTTP web pages through `release-gateway`. Derive neither from any persona, device, Tor or iroh key.
- Split `resident_holder.rs` under the 600-line ceiling and make the holder lane's carriers a list (`iroh`, `i2p`, or both). With I2P only, open zero iroh endpoints (verified at `bind_iroh`), require zero relays, mount no `NoiseTcpAdapter`, and never fall back to direct routes or iroh. Accept pushes, acknowledgements and reader pulls over I2P through `HolderService::with_signer`. Follow `i2p:` hints during refresh only when `holder.i2p` is turned on; otherwise skip them, open zero I2P routers, and report the skip once in status. When both `iroh` and `i2p` are enabled, keep logs received or hinted over I2P alone out of iroh discovery topics and iroh refresh queries.
- Restate `HolderLaneSettings::web` as an address-hiding rule: web serving is permitted when every enabled ingress hides IP addresses (relay-only iroh, I2P, Tor). Refuse direct `peer_tickets` when `web` is on, and `noise+tcp://` hints when `web` is on or `iroh` is off, keeping the offending entry in status while logging only its list index.
- Add `Route::I2p` to `release-gateway` with observer disclosures, serve HTTP over the second I2P destination via `Gateway::connection`, and surface router state plus both I2P addresses, their reachability, and `"waiting for I2P"` refresh notes in status.
- Done when, over `SamFixture` without network access: an I2P-only holder with zero relays and zero iroh endpoints receives a release, serves it to a Murm reader and over HTTP after the publisher drops, answers 404 for a tampered release, refuses direct tickets and direct hints naming the entry in status and only the index in logs, skips `i2p:` hints without opening a router when `holder.i2p` is off in both builds, isolates I2P-only logs from iroh topics when both carriers are on, moves past a down I2P router during refresh without blocking iroh logs, preserves both destinations across a restart, reports and recovers from embedded and external router stops with healthy backoff reset, and leaves all existing `release_*` tests passing.

### Phase 4. Djinn publishes to an I2P holder (from the build brief)

- Part of the build brief so releases can reach an I2P holder without a relay: teach `ReleaseLaneSettings` and `ReleasePublisher` (`src/resident_releases.rs`) to accept `mi2p1.` holder tickets alongside iroh tickets. When all configured holders are `mi2p1.` tickets, open zero iroh endpoints (verified at `bind_iroh`) and require zero relays.
- Push editions, content slices and acknowledgement requests over I2P through `TransportDialer` using a fresh `UnassociatedKeypair` per publisher run, matching the iroh side's unlinked dialer posture. Sign new versions immediately without waiting on any carrier; if the I2P client session is not ready yet, report `"waiting for I2P"` and proceed at once to remaining holders, retrying once the session warms.
- Write `i2p:<ticket>` hints into signed editions for I2P holders and document in `host/ports/mere-resident/README.md` that hints inside signed editions are public and permanent, along with what I2P hides and does not hide.
- Done when: an integration test over `SamFixture` publishes a site from one resident to an I2P-only holder resident, observes `ReplicationStatus::Replicated` from the holder's I2P receipt, closes the publisher, and reads the verified page from the holder; and with I2P down, an iroh holder listed after an I2P holder still receives the release while a second published version signs at once and replicates when I2P returns.

### Phase 5. Public I2P qualification

- Add an ignored live test in `host/ports/mere-resident/tests/all/` modelled on `release_onion.rs` that publishes and serves a release over the public I2P network with zero relays configured, checks 404 on a tampered log and `/gateway.json` on the live I2P web destination after the publisher closes.
- Hand over numbered steps for opening the held `.b32.i2p` page in an I2P-configured browser with the publisher closed:
  1. Start an I2P client HTTP proxy on the browsing machine (for example `i2pd` with its default loopback HTTP proxy at `127.0.0.1:4444`, or I2P Browser / Firefox with Manual HTTP Proxy `127.0.0.1` port `4444` and `network.proxy.socks_remote_dns = true`, HTTPS-only mode turned off for `.i2p`).
  2. In `graphshell/host`, run the live harness on disposable temporary test directories with a browse window after the publisher closes:
     `RELEASE_I2P_BROWSE_SECONDS=600 cargo test -p mere-resident --features i2p --test all -- --ignored a_held_release_opens_over_public_i2p_after_its_publisher_leaves --nocapture`
     (with `--config` local Murm patches until `murm` merges `i2p-in-djinn`).
  3. Wait until stdout prints `published and acknowledged over I2P` (at which point `publisher.close()` has already closed the publisher), followed by `BROWSE http://<52-char>.b32.i2p/<64-hex-log>/`.
  4. Paste that `http://<52-char>.b32.i2p/<64-hex-log>/` URL into the I2P browser while the publisher remains closed, confirm the rendered release page (`Still here.`) and `/gateway.json` (`"route": "i2p"`), then let the timer finish or press Ctrl-C so the temporary test profile cleans up.
- Done when: `cargo test -p mere-resident`, `cargo test -p mere-resident --features i2p,tor`, the live I2P test, and `prek run --all-files` pass, and the numbered browser steps are recorded above.

## Not ruled

Choices made for this implementation that Mark has not ruled on:

- Tunnel length defaults to `3` hops inbound and outbound (`I2pSettings.tunnel_length`).
- Tunnel count defaults to `2` tunnels per pool (`I2pSettings.tunnel_count`).
- Carrying transit traffic (`I2pSettings.carry_traffic`, off by default) caps carried transit tunnels at `256` (`Transit::On { max_tunnels: 256 }`).
- Embedded router restart waits start at `1 s`, double up to `5 minutes` (`300 s`), and reset to `1 s` after `10 minutes` (`600 s`) of healthy running; dropped SAM sessions wait `250 ms` up to `60 s` (resetting after `60 s` healthy).
- Outbound I2P dials (`I2pDialerPool` and `I2pRefresh`) use a `90 s` connect timeout. A failed holder is tried again only over a session newer than the one that failed, which the others keep using until then.
- Turning on `holder.i2p` leaves `holder.iroh` on (`true` by default) unless `"iroh": false` is set.
- Key file form: `release-holder/<persona>/i2p/receiving.key` and `web.key` store `mere-i2p-key-v1\n`, the 32-byte seal key, and `UnassociatedKeypair::seal` bytes together in one owner-only file (enforced by Unix `0700`/`0600` mode and Windows owner-only DACL).
- `HolderService::with_signer` overrides receipt and Noise identity per carrier in `murm-holder` while sharing one underlying `HolderNode` store.
- Outbound holder refresh and publisher replication warm a transient client SAM session in the background (`TransientWarmer`) and report `"waiting for I2P"` at once when no session is ready yet.
- `ResidentStatusV1` adds optional `i2p` (`router`, `receiving`, `web`, `refresh`), `holder_note`, and `release_note` fields; unavailable lanes keep the full entry in status and log only its list index.
- `Route::I2p` in `release-gateway` names `holder` and `i2p_first_hop` as observers.
- With both carriers on, the iroh side answers "not held" for a log held only over I2P, for reads, content, pushes and acknowledgements. An owner who wants it on both adds an iroh hint.
- Paired devices are not strangers: the rule above does not apply to sessions they open.
- The README's standard build command has neither Tor nor I2P, with `--features tor,i2p` beside it as its own line.
- With `relay_only` and I2P both on, `noise+tcp://` hints are skipped and `holder_note` says so. With `relay_only` alone they are followed directly, as on `main`.
- A failed I2P refresh waits per holder from `15 s`, doubling up to `refresh_minutes` or one hour, whichever is shorter. The publisher waits per holder from `15 s` up to one hour, over iroh as well as I2P.
- With I2P turned off again, every listed log is announced over iroh, including those that came over I2P, because iroh behaves as before when I2P is not in the settings.
- After `transport.accept` ends on a live session, the holder closes that session and opens a new one.
- Djinn neither checks the computer's clock nor says when a wrong one may be keeping I2P down.

## Findings

- 2026-12-30: `src/resident_holder.rs` is 579 lines and `src/resident_releases.rs` is 576 lines at `962943a2a`; both sit near the 600-line ceiling and split cleanly into focused submodules before adding I2P carriers and settings.
- 2026-12-30: Moving `murm-i2p` from Emissary `0.4.0` to Emissary `master` (`0928cf3`) with `emissary-util` configured as `default-features = false, features = ["tokio", "rustls"]` removes OpenSSL (`openssl-sys`) and brings in zero `aws-lc-sys`, while Emissary `master`'s `zip 9` (`deflate-flate2-zlib`) dependency in `emissary-util` brings C `libz-sys` into the dependency graph alongside pre-existing `natpmp` (in `emissary-util`) and `ring` (via `rustls`).
- 2026-12-30: `Personae`'s `UnassociatedKeypair` (`dramatis` `identity/crates/personae/src/unassociated.rs:14-36`) exposes `generate`, `seal` and `unseal` with no raw-seed constructor, while `djinn-custodian` never exports unassociated secret material over `custody-wire`. Storing a random 32-byte seal key alongside `UnassociatedKeypair::seal` output in an owner-only `release-holder/<persona>/i2p/` file preserves `UnassociatedKeypair` typing across restarts without linking to vault, persona or device keys; because the seal key sits in the same file, owner-only filesystem permissions (Unix `0600`/`0700` and Windows owner-only DACL) are the sole protection at rest.
- 2026-12-30: Without `[profile.dev.package.emissary-core] debug-assertions = false` in `host/Cargo.toml`, a debug build of the live public I2P test (`a_held_release_opens_over_public_i2p_after_its_publisher_leaves`) built tunnels in 68.6 s and replicated plus acknowledged the release in 71.0 s, then panicked the embedded router worker on `debug_assert!(false)` at `emissary-core/src/transport/ssu2/peer_test/mod.rs:1232` when a remote peer test supplied a Charlie `RouterInfo` lacking a dialable IPv4 SSU2 address (in release mode Emissary logs at `debug` and returns). `host/Cargo.toml` carries `[profile.dev.package.emissary-core] debug-assertions = false` alongside `murm/Cargo.toml`.
- 2026-12-30: When a publisher or follower builds its transient client SAM tunnels before a remote holder publishes its LeaseSet, reusing that transient SAM session across redials hits stale negative LeaseSet state in Emissary. A fresh transient session before that holder is tried again, with a 90 s dial timeout, recovers once the holder comes online (`retinue/crates/retinue/src/endpoint/i2p.rs` does the same).
- 2026-12-31: Review fixes before merge:
  - `I2pRouter::acquire_session` blocks indefinitely while tunnels or the router are down; using a background `TransientWarmer` for refresh and `I2pDialerPool` lets refresh and publishing move past a down I2P router in 0 ms with `"waiting for I2P"`, while signing new editions runs before and preempts in-flight carrier sends.
  - `P2pandaAdapter::routes` subscribes the local iroh peer to the queried log topic via `add_topics` before calling `peers_for_topic` (`murm/crates/resolve/src/p2panda.rs:29-34`); a dual-carrier holder (`iroh` + `i2p`) must therefore skip `P2pandaAdapter::routes` as well as `own_devices::announce` for any log lacking an iroh hint and not received on iroh (`iroh-logs.json`).
  - `icacls.exe <path> /save <temp> /Q` writes locale-independent UTF-16LE SDDL DACL strings (`D:(A;;FA;;;<SID>)`), allowing `check_owner_file` on Windows to verify that no ACE grants access to any SID other than `custody_wire::place::own_account()` with zero `unsafe` blocks.
- 2026-12-31: Findings of the second review:
  - Dropping the shared client session after any failure left every later I2P hint and holder without one, and the session that came back restarted the round at the holder that had failed. A stale lookup spoils a session for that holder alone, so each holder now has its own wait and its own oldest usable session (`resident_holder/waits.rs`).
  - `iroh-logs.json` was written only while both carriers were on, so a holder that had used iroh alone lost its announcements when I2P was turned on. It is now kept whichever carriers are on.
  - The holder's request kind and log were taken from the request, not from what it did, so an acknowledgement request or an empty push marked an I2P log as an iroh log. Only a push that brings a log not held before counts now.
  - Murm names its direct carrier `noise+tcp`; the refresh compared it with `noise-tcp`, so logs read that way were never recorded.
  - `NoiseTcpAdapter` is mounted on `main` whatever `relay_only` says, so a `relay_only` holder follows `noise+tcp://` hints directly there.
  - A refresh stores a log over iroh before the holder learns how it came, so a holder stopped in between forgot that. It now records the log before it is stored, and takes the record back if nothing was kept (`Recorded` in `resident_holder/iroh_logs.rs`).
  - With the router's thread gone, the closed session channel was always ready: the refresh ran 211 times and the publisher's status changed 94,458 times in 4 s. A closed channel now means that no session will come.
  - With an external SAM bridge, `I2pRouter::shutdown` reaches nobody, because its stop channel has no receiver and `send` then keeps the old value. The lanes stop on their own signal, so nothing outlives Djinn. Left as it is.
- 2027-01-01:
  - Murm's accept loop ended for good at the first failed accept, and the holder went on saying it was reachable. Murm now accepts again after a growing wait and returns an error once it has stopped, and the holder then reopens its session.
  - Emissary drops any message past its expiry, with 8 s to live and no allowance for clock error. On a clock 22 s ahead, most outbound tunnel builds failed and the live test never got a reachable holder. With the time corrected inside a scratch copy of Emissary, it passed.
  - A session that takes over 300 s to open is given up, but Emissary goes on building it and refuses the next try for the same address as a duplicate. In run 2 every retry by the holder was refused until the test ended. Not fixed.
  - Cargo ignores a dependency's profile settings, so `curve25519-dalek` was unoptimised in debug builds here. `host/Cargo.toml` now sets it.

## Progress

- 2026-12-30: plan opened on branch `i2p-in-djinn` from `962943a2a`.
- 2026-12-30: Phases 3 and 4 built on the branch. `mere-resident` (`i2p` feature) supervises one shared `I2pRouter` (embedded Emissary or loopback SAM), persists distinct unassociated receiving and web keys in owner-only `release-holder/<persona>/i2p/`, accepts pushes, acknowledgements, reads and `i2p:` refresh hints with zero iroh endpoints and zero relays when configured for I2P alone, serves HTTP pages through `release-gateway` (`Route::I2p`), and publishes to `mi2p1.` holders with `i2p:` edition hints.
- 2026-12-30: Phase 5 live test added (`a_held_release_opens_over_public_i2p_after_its_publisher_leaves` passed over public I2P in 251.0 s).
- 2026-12-31: Pre-merge review fixes 1 to 10 made with red-then-green unit and integration tests: non-blocking I2P refresh and publishing with immediate signing; `i2p:` hints ignored unless `holder.i2p` is enabled; dual-carrier iroh topic and refresh isolation; index-only log redaction for ticket and hint refusals; router healthy-run backoff reset, immediate session-drop waits, and offline `run_supervisor` tests; bind-point iroh endpoint counters; Windows DACL verification and honest key-storage wording in `README.md`; direct `noise+tcp://` hint refusal without `web`; D1 titled in Mark's words; and Phase 5 browser steps, `"Not ruled"`, and `libz-sys` C-code finding recorded here. Re-ran `a_held_release_opens_over_public_i2p_after_its_publisher_leaves` over public I2P after Fix 1: passed in 172.9 s (holder tunnels up at 73.3 s, published and acknowledged at 79.5 s, publisher closed, Murm reader fetch at 167.3 s, HTTP 200, tampered 404 and `/gateway.json` verified at 170.1 s).
- 2026-12-31: Second review pass built: per-holder waits for refresh and publishing, the `iroh-logs.json` record kept on every carrier, "not held" over iroh for logs held over I2P alone, `relay_only` holders opening as on `main`, and no spinning after a lost router. Current `main` is merged into the branch. Both suites pass. The live test passed once, in 565.0 s, with a nonexistent holder listed first; on the final tree it has not passed yet, and the code without these fixes failed the same way in the same hours. Runs and timings are in the [receipts](../../archive_docs/receipts/2026-12-30_i2p_release_holder_plan_receipts.md).
- 2027-01-01: Murm accepts again after a failed accept, and the holder reopens a session that stopped accepting. Current `main` is merged at c0ebd8efe and both suites pass. The live test failed three times on a clock 22 s ahead and passed once with the time corrected in a scratch router. It has not passed yet on the final code, which needs the computer's clock set right. Runs are in the [receipts](../../archive_docs/receipts/2026-12-30_i2p_release_holder_plan_receipts.md).
- 2027-01-02: With the clock right, the live test passed twice, in 282.3 s and 478.6 s, with a nonexistent holder listed first and current `main` merged in both repositories. Every I2P test passes. `mere-resident` still has one failing test and one failing hook that come from `main`, listed in the [receipts](../../archive_docs/receipts/2026-12-30_i2p_release_holder_plan_receipts.md).
- 2027-01-02: Merged to `main` with Murm on Mark's word. The choices under "Not ruled" merged as built and are still open.
