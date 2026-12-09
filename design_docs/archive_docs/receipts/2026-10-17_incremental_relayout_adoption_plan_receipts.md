# Receipts: incremental relayout adoption plan

Run evidence moved out of `cambium_docs/implementation_strategy/2026-10-17_incremental_relayout_adoption_plan.md`
on 2026-12-08 (DOC_POLICY section 8). The tables are as the plan held them; the plan keeps a
summary line for each.

## 2026-10-17: retained-path spike (release, macOS, no fonts registered)

Keyed list, one row = row `div` (flex) + 4 cell `div`s + 3 text nodes = 8 nodes. One text node in
the middle row changes. The probe was deleted from the repo; source and raw output were kept in
that session's notes folder (`livery_document_spike.rs.txt`, `spike_results.txt`).

| Rows | Rootstock-equivalent | Retained, block cells (not admitted) | Retained, flex cells (admitted) | Retained phases, flex (style / layout / paint) | Meristem diff |
|---|---|---|---|---|---|
| 100 | 69 ms | 57-61 ms | 26-28 ms | 4.7 / 9.1 / 13.6 ms | 0.15 ms |
| 1,000 | 685 ms | 668-697 ms | 300-311 ms | 52 / 124 / 126 ms | 1.6 ms |
| 5,000 | 3,363 ms | 4,546-4,620 ms | 2,342-2,388 ms | 450 / 1,268 / 618 ms | 10.5 ms |

## 2026-10-17: P1 timing gate (T)

One changed text node in the middle row of the keyed list, through the real frame path (`Harness`
over `GenetAppRunner`, `Host::relayout`; release, macOS, no fonts registered). Median of 5 frames
(3 at 5,000) after one warm-up. "Before" forces `IncrementalStyle::invalidate()` each frame. Times
in ms.

| Rows | Style before | Style after | Layout (full, both) | Extent | `layout_update` before | `layout_update` after |
|---|---|---|---|---|---|---|
| 100 | 11.6 | 0.1 | 36 | 0.2 | 49.7 | 37.2 |
| 1,000 | 133.3 | 1.2 | 396-409 | 3.1 | 546.6 | 424.5 |
| 5,000 | 678.1 | 10.3 | 2,192-2,308 | 18.5 | 2,957.3 | 2,426.9 |

## 2026-11-19: the 10,000-row table (release, Windows laptop)

Medians; other builds were running, so the 95th percentiles are not quoted. Raw runs, scripts and
both positive controls: `Code/testing/graphshell/frame-cost/`.

| ms | unchanged | scroll, strip moves | scroll, window shifts | sort |
|---|---|---|---|---|
| UI total | 21.1 | 75.9 | 111.4 | 73.1 |
| style | 0 | 20.0 | 30.1 | 7.4 |
| layout and text | 0 | 24.3 | 32.0 | 22.7 |
| paint list | 3.3 | 5.6 | 6.8 | 5.0 |
| accessibility publish | 15.3 | 14.3 | 20.9 | 16.8 |
| render worker, off the UI thread | 0.1 | 42 | 42 | 39 |

## 2026-11-20: after Genet steps 2 and 3

Same table, release, one run with the machine otherwise quiet
(`Code/testing/graphshell/frame-cost/after-genet-step3/`). The breakdown is one sampled frame, not
a distribution.

| | before | after |
|---|---|---|
| scroll frame, 95th percentile | 51 to 67 ms | 33.1 ms |
| style in a frame where a row arrives | 20 to 30 ms | 1.2 ms |
| layout and text in that frame | 24 to 32 ms | 11.6 ms |
| accessibility publish in that frame | 14 to 21 ms | 6.6 ms |
| unchanged frame, 95th percentile | 21 ms | 5.3 ms |
| sort to shown | 73 ms median | 84 to 102 ms, ten sorts |

## 2026-11-20: the scroll-batch route

The table, release, a busy machine, the mean of the 142 changed scroll frames of one run each
(`Code/testing/graphshell/frame-cost/scroll-batch-baseline/`, `scroll-batch-2/`). The route was
taken on all 142 frames.

| ms | Genet main | with the route |
|---|---|---|
| layout and text | 19.0 | 3.3 |
| whole UI frame | 46.9 | 31.1 |
| accessibility publish | 11.1 | 11.4 |
| paint list | 4.8 | 4.9 |
| style | 1.8 | 1.9 |
| scroll frame, 95th percentile | 58.7 | 36.5 |
