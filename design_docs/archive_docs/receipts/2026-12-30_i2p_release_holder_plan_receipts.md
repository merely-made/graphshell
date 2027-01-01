# I2P release receiving and web serving in Djinn: receipts

Evidence for the [plan](../../graphshell_docs/implementation_strategy/2026-12-30_i2p_release_holder_plan.md).

## 2026-12-31. Second review pass

Z-PC (Windows 11, 12 threads, 7.5 GB of memory), other builds running for part of the time. Murm from its branch `i2p-in-djinn` at 404c52f through `--config` patch arguments; `cargo metadata --all-features` shows that only Murm packages come from a path outside the checkout. Graphshell `main` merged at bdc4dfcae.

`C:\Users\mark_\Code\worktrees\.cargo\config.toml` patches packages for every checkout under that folder, so cargo ran from a drive letter mapped to this one.

### The new tests on the unfixed code

c3ffae41 with `main` merged, plus the hook that lets a test shorten the waits:

| Test | Unfixed | Fixed |
|---|---|---|
| `a_dead_i2p_holder_keeps_no_other_log_or_hint_from_being_read` | the hint after the dead one was not read | passes |
| `a_dead_i2p_holder_keeps_no_other_holder_from_the_release` | the second holder never got the release | passes |
| `retries_of_a_dead_i2p_hint_slow_down_and_read_no_iroh_log_again` | wrong count of sessions in 12 s | passes |
| `publishing_to_a_dead_i2p_holder_slows_down` | 6 sessions in 12 s | passes, 3 or 4 |
| `a_lost_router_makes_neither_lane_spin` | 211 refreshes and 94,458 status changes in 4 s | passes, at most 1 and 2 |
| `a_log_received_over_iroh_stays_announced_when_i2p_is_turned_on` | not announced | passes |
| `logs_held_before_the_record_existed_count_as_iroh_logs` | not announced | passes |
| `a_log_read_over_a_direct_hint_stays_announced_once_the_hint_is_gone` | not announced | passes |
| `an_unreadable_record_is_reported_and_announces_nothing_unhinted` | no note | passes |
| `a_stranger_on_iroh_is_told_that_an_i2p_log_is_not_held` | acknowledgement, empty push, read and content all answered | passes |
| `a_relay_only_holder_with_direct_entries_opens_and_refreshes_over_iroh` | refused to open | passes |
| `a_relay_only_holder_with_i2p_skips_direct_hints_and_says_so_once` | refused to open | passes |
| `a_log_held_over_i2p_alone_is_not_announced_when_iroh_is_turned_on` | passes (a guard) | passes |

### Suites

- `cargo test -p mere-resident`: 423 unit and 85 integration tests in `all`, and every other target, passed. A first run had 9 failures, all in guest-authority tests whose generated `authority_fixture_guest.wasm` had been deleted from the checkout by something else on the computer; the run after rebuilding it passed.
- `cargo test -p mere-resident --features i2p,tor`: 424 unit and 106 integration tests in `all`, and every other target, passed.

### Public I2P

`cargo test -p mere-resident --features i2p --test all -- --ignored a_held_release_opens_over_public_i2p_after_its_publisher_leaves --nocapture`, with a holder that does not exist listed first:

| Run | Tunnels up | Release confirmed | Read by Murm | Web page read | Result |
|---|---|---|---|---|---|
| 1, 15:40 | 161.0 s | 284.7 s | | | failed at 436 s: the test's own upload of a tampered release lost its connection |
| 2, 15:48 | 126.1 s | 276.7 s | 500.8 s | 553.2 s | passed in 565.0 s |
| 3, 18:20 | 175.2 s | not within 900 s | | | failed |
| 4, 18:45 | 108.1 s | not within 900 s | | | failed, beside control A |
| 5, 19:05 | 106.9 s | not within 900 s | | | failed |
| 6, 19:23 | 99.8 s | not within 900 s | | | failed |
| 7, 19:40 | 110.5 s | not within 900 s | | | failed |
| 8, 19:57 | 110.5 s | not within 900 s | | | failed, beside control B |

The start times are approximate. In runs 3 to 8 each try at the real holder ended in a Noise setup timeout or an unreachable destination.

- Control A: c3ffae41's own code and live test, with no dead holder. Tunnels up at 84.8 s, then no confirmation within 900 s, with the same errors on each try.
- Control B: the `i2p,tor` build of the fixed code. Runs 1 and 2 used that build, before the last merge of `main` and a formatting pass. Tunnels up at 57.9 s, then no confirmation within 900 s.

Code without the fixes failed the same way in the same hours, so these runs point to public I2P as reached from this computer that evening. They do not prove it, and the final tree has no passing live run yet.
