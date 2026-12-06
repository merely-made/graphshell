# Scenograph lane follow-ons

**Status:** 2026-12-06: cut from `2026-08-18_scenograph_lane_handoffs.md`, a dispatch document archived in `archive_docs/2026-12-06/`. Lane C (Rosette for text) completed 2026-08-18. The lanes below are as the handoff left them on 2026-08-19; their entry state has not been re-checked against the repositories.

**For:** the Scenograph lanes the handoff dispatched that no live plan carries. The handoff's verified entry state, rulings (Mark, 2026-08-18) and pitfalls stay in the [archived dispatch](../../archive_docs/2026-12-06/2026-08-18_scenograph_lane_handoffs.md).

**Not here:** backdrops in the Graphshell viewer (B1), linked swatches (S2) and the primitive inspectors (scenograph editor plan); the recipe's dynamics slot (dynamics grammar plan); grammar targets A3 stage two, A5 and Track F (projection grammar plan).

## Open

### A. Woodshed Stage: the rendering half

The data half was founded 2026-08-18 (`StageGraphSnapshot` in `woodshed-core`). What remains is a host that draws and hit-tests fanned relation cells rather than one line per pair.

Done when Stage renders a Set graph through the portable contract with fanned relations, before Woodshed's release. Repository: woodshed.

### B. Backdrops in the scene contract

Nothing behind content can cross the wire. Gate: opens when Isometry or Woodshed touches environment work; prototype against both and ship only the shape both force.

Done when a backdrop crosses the wire and a remote viewer renders content over it with no source access. Tabletop and Atlas wait on this.

### D. The scene register

Gate: the next consumer that selects a named complete recipe beside Rosette founds the smallest recipe surface. A recipe carries every lever it depends on, not a placement id plus defaults. `sceno` never imports it or knows scene names.

### E. Arrangement plumbing

1. Two tables: `arrangements::registry` (the arrangement register) and `CANVAS_LAYOUT_STRATEGIES` (the picker catalog, with dispatchable variant ids). Unify them or derive one from the other.
2. A checkmarked layout picker; today the active arrangement is visible only in the palette.

The `graph_layout:*` ids are persistence keys (Turnstone's `view-intent.json` stores one, pinned by a test); a rename moves stored sessions.

## Held (do not start before the gate)

- L3 common arrangement citation: until a second shipping consumer asks for the same arrangement record.
- L4 projection captures as documents: until a consumer wants yesterday's projection back. Eidetic owns identity and retention.
- L5 motion: until a consumer ships continuous re-projection. The host owns the clock.
- Contract questions: a members-free `SpaceId`-only `Region`; relation endpoints on regions; whether action intents belong in the contract. Answer the last before a second intent vocabulary exists.
- Swatch primitive open questions (§11 of its design): bind when the swatch build is greenlit.

## Progress

- 2026-12-06: cut from the archived dispatch; nothing built.
