# Raster retention follow-ons

**Status:** 2026-12-06: cut from `2026-11-04_qualified_raster_retention_plan.md` (R8 complete 2026-11-05), archived in `archive_docs/2026-12-06/`. Nothing here is in progress.

**For:** the work the qualified raster retention plan left open toward the 16.7 ms host frame budget. Its phases R1 to R8, findings, frozen working source and receipt links stay in the [archived plan](../../archive_docs/2026-12-06/2026-11-04_qualified_raster_retention_plan.md).

**Not here:** physical refresh, wider platform and old/new hardware qualification (the presentation qualification owner); no local result claims them.

## Open

### F1. Share fresh query data

The R7 measurements favour immutable query sharing over target pooling. A follow-on must admit actual map and revision changes before mutable copy-on-write access, keep per-frame camera and stamp facts, and protect accepted and in-flight ownership. Cloning the current `Arc` or calling `make_mut` before every refresh does not remove the initial capture cost.

Done when an old/new run on the R7 fixtures shows the effect of shared query data, with draw cost attributed before any further resource change is chosen.

### F2. Target pooling

Only if F1's measurements leave target cost worth taking.

### F3. Complete CPU/GPU attribution

Actual GPU duration was unavailable on the Vega56 adapter. Done when an adapter with timestamp queries attributes GPU duration per frame on the same fixtures.

### F4. R4, wing and shared-stack receiving

Mesocosm receives the shared mechanism. VTT and Eponym still need explicit transactional source and producer opt-in, accepted-fact snapshots and their own fixtures; legacy sources are not staged implicitly. Keep rendering demand separate from simulation pacing.

Done when each receiving product has a declared fixture and source cohort, and paused, active and interacting cases keep native save/replay results and show bounded scheduling.

### F5. C5 Didgeridoo (conditional)

Didgeridoo may bind immutable native queries and explicit intents to these source and lifetime contracts. VM fuel alone does not supply dependency or publication semantics.

## Progress

- 2026-12-06: cut from the archived plan; nothing built.
