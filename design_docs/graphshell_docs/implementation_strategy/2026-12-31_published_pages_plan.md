# Published pages in Djinn: author-kept Tor and I2P serving and paired keepers

**Status: landed on publish-page, 2026-12-31.** Per-page signed logs, independent onion and I2P destinations, and explicit paired-device keeping in `mere-resident`, paired with `gemot-site` (`published-pages-v1`) and `turnstone/design_docs/2026-12-31_publish_page_plan.md`.

## Decisions

- **D1. One public page per release log, kept up by the author's own devices (Mark, 2026-12-30).** New. "The first version publishes one page, to anyone, kept up by your own devices." Each published page gets its own signed log and store outside `published-site-v1` and outside the third-party holder lane, served directly over Tor or I2P without a relay and never over the computer's own IP address.

  Links: area The stack · draws on mere:release-log D3, mere:release-log D4, mere:release-log D10, mere:release-log D11, i2p-release-holder D1 · plans published-pages · summary Djinn keeps one signed release log per published page and serves it directly over Tor and I2P from this computer or an explicitly chosen paired computer.

- **D2. Turnstone carries the first desktop publish control (Mark, 2026-12-30).** New. "The button is in Turnstone first, for a page or note you have open." Djinn exposes the declared `published-pages-v1` application route and receives only the page title, snapshot bytes, keeper choice, and route list, while Turnstone keeps the private note association in its own profile.

  Links: area The stack · draws on mere:site-publication D1, published-pages D1 · plans published-pages · summary Djinn accepts page content and title over published-pages-v1 without learning which note or local path it came from.

## Constraints and unruled proposals

- **Never serve on the computer's own IP address.** Pages are served exclusively through `release_gateway::Gateway::connection` over Tor (`murm_tor::WebOnion`) and I2P (`transport::i2p::I2pSession`). Failure or absence of Tor or I2P never falls back to a clearnet or loopback TCP listener or to another carrier.
- **Public evidence carries zero linkable metadata.** Signed editions write empty `hints` (`Vec::new()`), empty `Page` author/published/modified fields, and zero persona, computer name, note address, or local path. The edition's `created_ms` publish timestamp is public and disclosed in the Turnstone sheet.
- **Isolation from private device sync.** Paired-device keeping uses its own authenticated ALPN (`mere/published-pages-keeper/v1`) and store, separate from `own_devices` clip/log holding, and announces zero topics on iroh or gossip.
- **Proposed (not ruled):**
  - Separate Tor and I2P addresses and a dedicated single-log `Shelf` per page by default, with an owner setting (`shared_address`) to share one address across pages on the keeper.
  - Pages that were running resume automatically at the same address when Djinn restarts (`resume_on_restart = true` by default, configurable per page).
  - Paired keepers accept published pages from paired devices by default, bounded to 64 pages and 64 MiB per page in owner settings.
  - Richer multi-asset/table snapshot formats beyond Scroll and Gemtext remain follow-on work in Gemot (`PublishedSnapshotV1` stays unchanged).

## Phases and done-conditions

### Phase 1. Shared handoff contract (`gemot-site` and `murm-tor`)

- Add `gemot_site::published_pages` (`published-pages-v1`) to `gemot/crates/site-model` in default features while leaving `published-site-v1` and `PublishedSnapshotV1` unchanged:
  - Status listing: offered routes with availability and reason, paired keepers, vault lock flag, and per-page id, title, log key, edition sequence, snapshot digest, published timestamp, keeper, addresses, `resume_on_restart`, and state (`Saving`, `GettingAddress`, `Reachable`, `NotReachable`, `Stopped`, `KeeperNotAnswering`).
  - Intents: `prepare`, `chunk`, `commit` (64 KiB chunks, 24 MiB snapshot cap, new page or update), `stop`, `start`, and `remove`.
  - Extensible named routes (`"tor"`, `"i2p"`, and arbitrary future route names) that parse without failing and report unknown route names as unavailable with a reason.
- Add `EmbeddedTor::remove_service(&self, name: &str)` to `murm/crates/murm-tor` so removing a published page deletes its Arti hidden-service keystore and state directory entries.
- Done when: `gemot-site` encode, decode, bound, and unknown-route tests pass, and `murm-tor` verifies persistent `.onion` address reuse before `remove_service` and fresh key generation after `remove_service`.

### Phase 2. Local published pages in Djinn (`src/resident_pages.rs`)

- Store published pages under `<data-root>/published-pages/<profile-hash>/pages/<page-id>/`, each holding a `Journal` (shared with `resident_releases` without altering `resident_releases` hints or provenance) and a bounded `page.json` record.
- Start, stop, update, and remove per-page Tor onion services and I2P destinations while Djinn runs, isolating failures per page and per route so one route or page failing leaves the rest running.
- Serve existing pages while the vault is locked; require an unlocked vault for `prepare`/`commit` signing (`mere-resident/published-page-log` unassociated keys) and return a plain locked-vault message when locked.
- On **Stop**, close active Tor and I2P listeners while keeping the folder and keys. On **Remove**, stop serving, delete the Tor onion key via `EmbeddedTor::remove_service`, and delete the page folder (including `i2p/web.key`).
- Reserve `published-pages-v1` in `src/door/projection_offers.rs` and update the release build command in `host/ports/mere-resident/README.md` to enable `--features tor,i2p`.
- Done when: offline fixture tests (`TorFixture` and `SamFixture`) and live ignored tests verify two pages at distinct Tor and I2P addresses answering 404 for each other's log, in-place update preserving the address, restart resuming running pages at the same addresses, stop taking down one page while leaving the other up, dual-route pages staying up on one route when the other stops, tampered snapshots being refused, removal deleting keys, and served evidence containing zero hints, computer names, or personas.

### Phase 3. Paired computer as keeper

- Add an authenticated paired-only protocol on `PersonalSyncHost::stage_transport()` (`mere/published-pages-keeper/v1`) accepting `publish`/`update`, `stop`, `start`, `remove`, and `status` only from `host.is_own_device(&peer)`. Carry signed `editions.bin` and `snapshot.json`, never a signing key.
- Verify incoming releases through `Shelf::put` (`SiteLogHistory::verify`), store them in the keeper's dedicated `keeper-pages/` store (announced nowhere), enforce `OwnerSettings.published_pages` limits (enabled, max pages, max page bytes), serve over the keeper's own Tor/I2P routes, and return the keeper's addresses and reachability.
- Queue updates and stops locally when the chosen keeper does not answer, recording `unreachable_since_ms` and retrying when the keeper reconnects; report pending stops as still up on that computer until reached.
- Done when: a two-resident test publishes from device A to paired keeper B, reads over B's address after A closes, updates and stops through A, refuses an unpaired peer, queues and flushes work across a keeper outage, and serves zero private clips held via `own_devices` on any onion or I2P web gateway.

## Findings

- 2026-12-31: `knot-editor/crates/knot-editor/src/bin/knot_site.rs:88-96` serializes `IntentInvocation.payload` with `serde_json::to_vec`, whereas `PublishedSiteEndpoint::invoke` (`host/ports/mere-resident/src/resident_site.rs:404,428`) decodes intent payloads with `chirograph::wire::decode` (strict CBOR, hardened in `041940c55`). `PublishedPagesEndpoint` and Turnstone's client use `chirograph::wire::{encode, decode}` for all intent payloads and JSON for `PortableCardV1` and typed status resources.
- 2026-12-31: `arti-client` 0.49 in `murm-tor` backs `TorClientConfigBuilder::from_directories(state, cache)` with `ArtiNativeKeystore` at `<state>/keystore/hss/<nickname>/` and `StateDirectory` at `<state>/hss/<nickname>/`. Because `tor-hsservice` 0.49's `Publisher::Reactor::run` (`publish/reactor.rs:662-666`) awaits `wait_for_netdir` while holding `<state>/hss/<nickname>/lock` before selecting on shutdown, `murm` (`e3e735c`) generates the persistent `HsId` synchronously via `TorClient::create_onion_service` and defers `launch_onion_service` until `client.bootstrap()` completes, allowing immediate `Stop` and `Remove` key deletion even before Tor bootstrap finishes.
- 2026-12-31: `release_gateway::Gateway::new(shelf, route, Some(front))` (`host/crates/system/release-gateway/src/service.rs:66-70`) answers `GET /` with `HTTP/1.1 307 Temporary Redirect` to `/<hex32(front)>/` so relative links such as `<release.json>` resolve under the log prefix. Each page gets a single-log `Shelf` so `/<other-log>/` answers `404 Not Found`.

## Progress

- 2026-12-31: plan opened on branch `publish-page` (merging `i2p-in-djinn` `8ac4651ff` and `origin/main` `209988822`).
- 2026-12-31: Phase 1 landed on `publish-page` in Murm (`e3e735c`, `EmbeddedTor::remove_service`) and Gemot (`31709a0`, `gemot_site::published_pages`).
- 2026-12-31: Phases 2 and 3 implemented in `host/ports/mere-resident/src/resident_pages.rs` and verified across Tor, I2P (`SamFixture`), Arti keystore deletion, two-resident paired-keeper tests, the full `mere-resident --features tor,i2p` suite, and a live public Tor and public I2P end-to-end run (`live_published_page_serves_updates_stops_and_resumes_over_tor_and_i2p`).
