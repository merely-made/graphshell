# uxtree spine plan, continued

**Status:** 2026-12-06: cut from `2026-11-11_uxtree_spine_plan.md` (complete 2026-11-19, P0 to P11), archived with its two briefs and the evidence tables in `archive_docs/2026-12-06/`. Nothing here is in progress.

**For:** what the uxtree spine plan left open: one runtime gate and three questions it recorded and did not answer. Its constraints, rulings (`uxtree-spine D1` to `D10`, which responsa still declares from the archive, marked archived), phases, findings and progress stay in the [archived plan](../../archive_docs/2026-12-06/2026-11-11_uxtree_spine_plan.md). Receipts stay in `archive_docs/receipts/2026-11-11_uxtree_spine_plan_receipts.md`.

**Not here:** human assistive-technology runs and platform acceptance (`2026-10-28_platform_qualification_plan.md`); a node type uxtree owns (ruled out by D1).

## Open

### U1. Browser runtime gate

The complete-tree gate covers native semantic submissions. The plan left browser runtime execution of the same publication path as a later gate (P2, and the 2026-11-19 status).

Done when a browser host publishes a complete semantic tree with envelopes, and the stale-target check refuses a reused node id there as it does natively.

### U2. Does D53's "one ID space" stay? (plan open question 4)

Graft keeps each tree's ids apart under a `TreeId` by design; D3's end state is the pair; `taproot` builds no tree. Whether `mere:engine-split D53` is restated as "one address space", and by whom, is not decided.

Needs a ruling from Mark.

### U3. May an MCP tool invoke a tree node's action? (plan open question 5)

D6 rules a read-only resource only. The first brief's fork 9 option (c) would add a tool through the same route table and stale checks. `graphshell-mcp` lives in Turnstone after D23.

Needs a ruling from Mark. Done when ruled, and if allowed, the tool refuses a stale target the way the native action path does.

### U4. Is the Derived hash pinned? (plan open question 7)

`DefaultHasher` is unspecified across Rust releases; the toolchain is pinned today. D4 calls Derived an address and not a life; no ruling says whether the hash is specified.

Done when ruled, and if specified, the hash is a named function with a test that pins the ids of known paths.

## Progress

- 2026-12-06: cut from the archived plan; nothing built.
