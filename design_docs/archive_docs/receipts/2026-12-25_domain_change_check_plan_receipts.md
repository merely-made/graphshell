# Checking what a save changes: receipts

Evidence for the [plan](../../graphshell_docs/implementation_strategy/2026-12-25_domain_change_check_plan.md).

## 2026-12-25. Signalman's history, saved through Djinn

O-PC, release build, Signalman's own validator, an isolated folder and test custody: `sharing::tests::resident::a_long_history_is_timed` (`retinue`, `apps/signalman-desktop`). "Before" is the change check in Djinn only; "after" adds the application's side.

| Messages | One more kept, before | One more kept, after | Opened again, after | On disk |
|---|---|---|---|---|
| 1,000 | 0.3 s | 0.10 to 0.15 s | 1.0 s | 11 MB |
| 4,000 | 0.86 s | 0.35 s | 1.9 s | 36 MB |
| 10,000 | 2.1 s | 0.81 to 0.91 s | 3.1 s | not noted |
| 20,000 | 16 to 21 s, with other builds running | 1.83 to 1.93 s | 6.8 s | 139 MB |

A first run of "after" at 20,000 took 21 to 25 s for each save, with other builds running. The run in the table followed it with timings printed. At 20,000, one more message was shown in 12 to 22 ms, and all 20,000 were queued and kept in 476 s.

## 2026-12-25. Plain records

`mere-records` fixtures, optimised: 1,000, 5,000 and 20,000 records saved in 8.0, 26.5 and 103.4 ms, with 4.76, 19.0 and 76.0 MB on disk.
