# Occurrence pins

**Status: plan, 2026-12-21.** D1 and D2 are settled. Nothing is built.
Cut from the [Scenograph engine plan](2026-12-19_scenograph_engine_plan.md),
where these were first recorded on 2026-12-19. The work changes the score
format and does not depend on the repository move.

A source can appear more than once in a score. A pin today holds every
appearance. This plan lets a person pin one appearance without losing the
source-wide pin beneath it.

## Decisions

- **D1. Pin scope (Mark, 2026-12-19).** Refines source-wide pinning.
  “Offer both (Recommended). Pin this occurrence or all appearances. Existing pins stay source-wide.”
  Re-parented on 2026-12-21: “D4 draws on D1”. Pins live on
  `HeldPlacement` in `sceno` and work with motion off.

  Links: area The stack · draws on scenograph-engine D1 · summary Offer occurrence and source pins while preserving old source pins

- **D2. Pin precedence (Mark, 2026-12-19).** New.
  “Specific pin wins (Recommended). Keep the source pin beneath it. Removing the specific pin restores the source position.”

  Links: area The stack · draws on occurrence-pins D1 · summary An occurrence pin overrides and preserves the underlying source pin

- **D3. Own plan (Mark, 2026-12-21).** New. “pins get their own plan”.

  Links: area The stack · draws on occurrence-pins D1 · summary Occurrence pins are planned apart from the Scenograph repository move

## Scope and precedence

The two commands are **Pin this occurrence** and **Pin all appearances**.
The latter reaches the source's appearances in this score, not every view
of that source. The inspector must distinguish a direct pin from an
inherited one. Removing a direct pin can leave the item visibly pinned.

| Saved source pin | Saved occurrence pin | Effective target for this appearance |
| --- | --- | --- |
| None | None | Arrangement or applicable motion role |
| S | None | S |
| None | P | P |
| S | P | P. Updating S changes the inherited position, not P. Remove P to reveal the current S. |

**Proposed representation.** Keep the existing source and coordinate on
`HeldPlacement`. Add an optional qualified occurrence key to the pin and
the corresponding `ScoreItem`. Absence on a pin means source-wide. Derive
the key from the owning projection's stable occurrence identity, including
the cell path for a composed facet; verify the source matches. A raw row
number, `InstanceId`, pane handle or physics body cannot be saved as that
key. Without stable identity, report why an occurrence pin cannot be saved;
never broaden it to the source. Keep the current meaning of seeded and
anchored placements. D1 and D2 concern pins.

Resolve a matching specific pin before a source pin, independently of
vector order. Retain both records. An absent occurrence is an unmet pin,
even if a sibling has the same source. A shadowed source pin is not missing.
Return the effective hold for each instance to placement, frame fitting,
Crystal, relaxation, the motion adapter and the hold report. Report a
constraint conflict rather than silently displacing a pin. Unpin, undo,
reorder, fold and reopen must not retarget a sibling.

The repository move alone changes no format. Adding occurrence pins is a
distinct format change. Version it so an older reader cannot ignore the
selector and accidentally pin every appearance. Read old scores through
their existing migration. Carry the same placement record through saved
view state, [citations](../../graphshell_docs/technical_architecture/2026-08-16_shelfmark_format_note.md),
scene reports and the [typed WIT boundary](../../../crates/graphshell-endpoint/wit/world.wit).
Negotiate or refuse an unsupported representation. Use a complete snapshot
when a changed hold report cannot be represented by a diff.

## Feature targets and done-conditions

| Target | Done when |
| --- | --- |
| Pin scope | Keep the existing two-instance source-pin test. In both edit orders put a different pin on one occurrence, change the source pin, reorder, round-trip through save and WIT, then remove the override. The sibling follows the source throughout. The released item returns to the latest source position. A missing occurrence reports unmet and an old reader refuses an unsupported selector. |

## Findings

**2026-12-19.** [Score v6](../../../crates/sceno/src/score.rs) keys holds by
source; `Score::hold_for` takes the first match.
`cambium/crates/cambium/scenes/scenomise/src/solve/tests.rs` deliberately
pins both instances in `pinned_instances_finds_every_instance_of_a_pinned_source`.
The [WIT conversion](../../../crates/graphshell-endpoint/src/values/scene.rs)
knows source, point and role only. [Scenotime's delta builder](../../../crates/scenotime/src/delta.rs)
declines a diff when either hold report changes.

## Progress

- **2026-12-21.** Cut from the Scenograph engine plan with its decisions,
  done-condition and finding. No code has changed.
