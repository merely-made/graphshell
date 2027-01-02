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

## 2027-01-01. Accept loop, and a fast clock

Z-PC, idle during the live runs. Murm from its branch `i2p-in-djinn` with the accept-loop fix, Graphshell `main` merged at 6eb3121ca, and git dependencies refreshed to their current `main`.

### The accept loop

On Murm 404c52f, two new tests in `crates/transport/src/i2p_transport_tests.rs` fail: `an_accept_that_fails_leaves_the_next_dial_answered` (the next dial found the destination unreachable) and `a_closed_session_ends_accepting_with_an_error` (`accept` waited for ever). Both pass with the fix, as do the Murm workspace (419 tests) and `a_holder_still_answers_after_accepts_that_failed` in `release_i2p_waits.rs`.

### Public I2P

Debug builds, the same command as above, a holder that does not exist listed first:

| Run | Outbound tunnels built | Outbound builds failed | Result |
|---|---|---|---|
| 1, 14:55 | not logged | not logged | failed: the holder was not reachable within 600 s |
| 2, 15:06 | 0 | not logged | failed the same way; 12 inbound tunnels built |
| 3, 15:17 | 5 | 543 | failed the same way; 13 inbound tunnels built |
| Diagnostic, 15:34 | 17 | 25 | passed in 275.2 s: tunnels up at 46.4 s, confirmed at 139.9 s, read by Murm at 244.0 s, web page at 272.3 s |

Three NTP servers put the computer's clock 21.8 s ahead. Windows last ran its time sync task on 2026-12-22, and its time service was stopped. Emissary gives a message 8 s to live and drops one that has expired with no allowance for clock error, so on this clock a reply stamped elsewhere can arrive already expired.

The diagnostic run used a scratch copy of Emissary 0928cf3 whose only change subtracts 21.84 s from the system time. It is evidence for the cause and does not count as a pass of the final code. All 3 streams that reached the holder's ticket were accepted, each finished Noise setup in 1.8 to 2.3 s, and no accept failed, so the live runs do not show the accept-loop fault happening.

The clock's offset during runs 3 to 8 of 2026-12-31 was not measured, so it may or may not explain them.

### Suites on the merged code

With Graphshell `main` merged at c0ebd8efe and Murm 781c8acc:

- `cargo test -p mere-resident`: 434 unit tests and 85 integration tests passed.
- `cargo test -p mere-resident --features i2p,tor`: 435 unit tests and 107 integration tests passed.
- `prek run --all-files`: every hook passed.

An earlier try on the same day failed because the disk was full and another program was clearing build folders during the build. Neither failure came from the code.

## 2027-01-02. Live runs with the clock right

Mark set the clock. It was within 3 ms of a public NTP server before run 4 and 0.16 s behind it before run 5. Debug builds, the unmodified router, a holder that does not exist listed first:

| Run | Code | Outbound tunnels built | Outbound builds failed | Result |
|---|---|---|---|---|
| 4, 03:23 | Graphshell 9cc4c464e, Murm 781c8acc | 17 | 14 | passed in 282.3 s: tunnels up at 23.7 s, confirmed at 122.0 s, read by Murm at 225.1 s, web page at 279.9 s |
| 5, 05:01 | Graphshell 9cc4c464e, Murm 7fed0e6 | 15 | 139 | passed in 478.6 s: tunnels up at 128.7 s, confirmed at 393.3 s, read by Murm at 446.2 s, web page at 474.4 s |

Neither run logged a failed accept. In run 5 one accepted stream did not finish Noise setup within its 60 s deadline, and the test still passed. Another program's build ran on the computer throughout run 5, so that run was not on an idle machine.

With Murm `main` merged at d32fbe4, Murm's workspace passes (419 tests) with every hook.

With Graphshell `main` merged at c05204f35, every I2P test passes, but `mere-resident`'s two suites and `prek run --all-files` do not fully pass:

- `registered_domain_validator_survives_ownership_and_refuses_complete_batches` fails in both suites. It expects four projections and `main` now offers a fifth, for local media. This branch changes neither file.
- `coop_takes_joined_machines_and_stops_for_removed_ones` failed once in the `i2p,tor` suite because its store was still open in another handle. It passed in the plain suite and in 13 of 13 runs on its own, so it is probably a timing fault.
- The `house patches` hook reports that two patch tables lack rows Mere has since added. This branch does not change those rows.
- One build stopped with "can't find crate `mere_resident`", with the disk nearly full. The next build of the same code worked.

### Before the merge to `main`

With Graphshell `main` merged at a452ede9b: the plain suite passes 448 unit and 85 integration tests, the `i2p,tor` suite 449 and 107, and every hook passes, `house patches` included. `registered_domain_validator_survives_ownership_and_refuses_complete_batches` still fails in both suites, for the reason above. The live test was not run again after this merge.
