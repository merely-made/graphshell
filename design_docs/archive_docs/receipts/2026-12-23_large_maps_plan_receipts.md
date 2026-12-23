# Large maps plan: receipts

Run evidence for
`graphshell_docs/implementation_strategy/2026-12-23_large_maps_plan.md`.

## 2026-12-23: the map alone, before the edit path was rewritten

M4 iMac, release, `cartography`'s own table with
`canvas,physics-engine,gpu-nodes`, load about 17. Graph: a jittered grid, three
links per page, 97 sites, 1280 by 800. Time to build one frame, in
milliseconds, middle of nine. Final drawing is not included. "Default" is the
path that sends every mark to the renderer; "GPU" is the node tier.

```text
CARTOGRAPHY_SCALE_SIZES=1000,10000,100000 \
  cargo test --release -p mere-cartography \
  --features canvas,physics-engine,gpu-nodes --lib -- \
  --ignored --nocapture frame_cost_by_map_size
```

| step | default 1,000 | GPU 1,000 | default 10,000 | GPU 10,000 | default 100,000 | GPU 100,000 |
|---|---|---|---|---|---|---|
| first frame | 11.9 | 5.2 | 31.6 | 4.0 | 337 | 15.2 |
| whole map: rest | 0.61 | 0.36 | 3.7 | 0.33 | 18.4 | 6.6 |
| whole map: pan | 2.3 | 2.2 | 3.7 | 0.49 | 21.8 | 5.7 |
| whole map: zoom | 2.9 | 2.8 | 3.7 | 0.49 | 21.8 | 6.5 |
| whole map: select | 2.0 | 1.9 | 6.6 | 1.6 | 26.1 | 9.3 |
| about 4,300 icons: pan | 0.56 | 0.34 | 3.4 | 1.7 | 11.9 | 7.4 |
| about 300 pages in view: pan | 2.0 | 2.0 | 2.3 | 2.2 | 9.2 | 7.8 |

At 100,000 pages the "whole map" rows show a quarter of the map: the zoom floor
of 0.1 kept the rest off screen.

| edit, then the next frame | 1,000 | 10,000 | 100,000 |
|---|---|---|---|
| new title | 0.001 + 0.17 | 0.001 + 0.32 | 0.003 + 4.8 |
| new page | 0.49 + 1.0 | 6.6 + 9.5 | 112 + 127 |

## 2026-12-23: after it, merged with `d1bb9571`

Same machine and command. Load fell from 25 to 8 during the run and another
build was active, so small steps vary by up to double. The "whole map" rows now
show every page, which is four times the marks at 100,000.

| step | default 10,000 | GPU 10,000 | default 100,000 | GPU 100,000 |
|---|---|---|---|---|
| whole map: rest | 5.9 | 0.46 | 102.6 | 6.1 |
| whole map: pan | 8.0 | 1.2 | 97.6 | 5.6 |
| whole map: zoom | 7.9 | 0.75 | 109.0 | 5.3 |
| whole map: select | 10.0 | 2.2 | 120.7 | 8.4 |
| about 4,300 icons: pan | 6.5 | 3.4 | 15.6 | 5.3 |
| about 300 pages in view: pan | 4.9 | 4.9 | 8.6 | 8.8 |
| about 300 pages in view: select | 0.86 | 1.1 | 7.3 | 2.2 |

| edit, then the next frame | 1,000 | 10,000 | 100,000 |
|---|---|---|---|
| new title | 0.007 + 0.59 | 0.008 + 0.94 | 0.020 + 16.0 |
| new page | 0.22 + 1.2 | 1.1 + 2.3 | 16.9 + 16.3 |

Repeating one step under a profiler at 100,000 pages: opening a page and
drawing the next frame took 19.6 ms a round over 612 rounds. Of that, 27% is the
physics step that follows an arrival, 20% sends physics the page list and 16%
its links.

## 2026-12-23: one physics step, before and after Seiche `e63d3ed`

M4 iMac, release, `Simulation::tick` alone, load about 30. The pages start on a
spiral with three links each. Milliseconds, fastest tick; at 100,000 pages only
two ticks were timed. In every cell both versions left all pages in the same
places, compared by a hash of the positions.

| pages | springs | springs and hubs | Flock | Kinds |
|---|---|---|---|---|
| 500 | 0.25 to 0.23 | 0.44 to 0.40 | 0.46 to 0.31 | 0.42 to 0.27 |
| 1,000 | 0.70 to 0.51 | 1.36 to 0.87 | 1.54 to 0.70 | 1.41 to 0.63 |
| 10,000 | 44.5 to 6.3 | 98.7 to 10.0 | 126 to 9.4 | 114 to 8.4 |
| 100,000 | 6,149 to 184 | 11,784 to 256 | 19,439 to 194 | 18,431 to 208 |

## 2026-12-23: how far physics runs part when only the link order differs

Largest distance between a mix of two laws weighted 1 to 0 and the pure law, on
the M4 iMac, ten starting layouts. After 30 steps every value was at most 0.0004
units in both link orders. After 360 steps:

| starting layout | old order | new order |
|---|---|---|
| the test's own (2.399963) | 0.21 | 1.65 |
| 2.3 | 1.09 | 47.2 |
| 2.1 | 3.91 | 1.35 |
