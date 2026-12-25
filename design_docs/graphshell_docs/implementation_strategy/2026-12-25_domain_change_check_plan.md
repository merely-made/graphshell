# Checking what a save changes

**Status · 2026-12-25:** plan. Nothing is built.

Djinn gives an application's validator the whole domain for every save, as JSON of at most 16 MB. Signalman's conversations were refused at 16,981,096 bytes, on the way to 20,000 messages (`retinue`, conversations plan, S5), and before that each save costs more as the domain grows. This plan makes a save cost what it changes, however much the domain holds.

Raising the limit was not chosen: the validator's memory (128 MB), its fuel and the time for each save grow with it, and the next domain meets the new number.

## Constraints

- An application's own rules still decide, in the same sandbox, and a refused save leaves nothing behind.
- Each device reaches the same verdict on the same revision, whatever order revisions arrive in and whichever part of the domain it happens to have checked before.
- An approved validator keeps working. One without the new check is given the whole domain as now, with today's limit.
- `castellan` and the approval prompt are untouched. An application whose validator changes is approved again, as for any new version.

## The model

**Reading, not ruled.**

A revision's bases were accepted before it. If each record is right by itself and by the records it names, then only the changed records, and the records that named them, can have become wrong.

The validator gains one optional export, in `mere:script`:

```wit
// Illustrative.
interface domain-changes {
    variant wanted { one(string), under(string) }
    variant answer { accepted, more(list<wanted>) }
    check: func(changed: list<u8>, found: list<u8>) -> result<answer, string>;
}
```

- `changed` is each changed resource by IRI, with what it was and what it is, its facets and outgoing statements included. A removed one has no "is", and an added one no "was".
- `found` starts empty. The validator answers `more` with the resources it has to see: one by name, or all under a prefix. Djinn calls again with those added. Four rounds at most.
- `found` always comes from the graph as it would be after the save. The verdict on one record then does not depend on which others are in the same call, so a domain checked for the first time is cut into calls of at most 4 MB, in any order, and has no size limit of its own.
- One call's `changed` and `found` together stay within the 16 MB of today. A rule that asks for more is refused by name, so that an application learns which rule reads too much.

`mere-records` carries the same thing for the rules themselves. `Merging::validate(&Records)` becomes `check(key, was, is, &mut Look)`, where `Look::one` and `Look::under` answer from the records at hand or note what is wanted. Checking a whole set is checking each of its records, so an application's own check before it saves and Djinn's use one set of rules. A test helper there runs an application's rules both ways over random edits and fails if they disagree.

**Rules that read everything** have to change, because no prefix is small enough for them. Those known: Signalman's voice clips must equal the set its messages name, and all its accounts must have one owner. A voice record can name its message, and accounts are few enough for `under("account/")`. The others are read in C3.

## Phases

### C1. The check and its rules
The export, `authority-host`'s calls with their rounds and limits, `Look` and the rule helper in `mere-records`.
- Done when: a fixture's rules accept and refuse the same edits whole, by change, and cut into calls in any order; a rule that wants too much, asks a fifth time, or traps is refused with its reason; a validator without the export behaves as before.

### C2. Mere passes the change
`pandect`'s `GraphGrammar` and `GraphSession` check with the graph a candidate came from, and with what `MergeGraph::touched` says the edits reach.
- Done when: an edit, a resolution of several heads, a fork and a carried session each give the right "was" and "is"; nothing outside the named resources differs, checked against a full comparison in tests.

### C3. The applications
Signalman, Isocosm, Turnstone, Knot, Woodshed, Redshank and Hocket state their rules by record and export the check.
- Done when: each passes the helper, and the guests are rebuilt.

### C4. The rest of a save
`Vocabulary::write` reads the whole domain twice, and the client fetches it for each change. Both work from what is held and what changed. A stored message takes about 80 KB; find what it is made of and stop keeping what can be rebuilt.
- Done when: a save's time and its growth on disk are flat between 1,000 and 20,000 messages, within a factor of two.

### C5. Proof
- Done when: Signalman's 20,000 messages are saved, reach a second device and are searched, and its S5 closes with the numbers.

## Order with other work

`authority-host`, `authority_guest.rs` and `domain-store` are also in the standards work's reach, and `pandect` in the document checkpoints work's. Both are told before C1 and C2 begin.

## Findings

- 2026-12-25. `GuestRuntime::validate` encodes the whole graph for each call (`host/ports/mere-resident/src/authority_guest.rs`), and `Budget::default` holds the 16 MB and 128 MB (`host/crates/script/authority-host/src/lib.rs`).
- 2026-12-25. `GraphGrammar::apply` has the bases in hand and passes only the result to its validator (`mere`, `crates/system/pandect/src/domain_graph.rs`). Accepted revisions are remembered for each validator (`sync/domain_graph/verdicts.rs`), so a new version of one checks the history again.

## Progress

- 2026-12-25. Plan written.
