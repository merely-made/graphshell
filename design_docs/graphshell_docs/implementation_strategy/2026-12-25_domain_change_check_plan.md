# Checking what a save changes

**Status · 2026-12-25:** C1 and C2 are built. In C3 the rules are written for Signalman, Isocosm, Woodshed and Redshank; their guests still have to be built with them. C4 is built. Growth on disk is flat, and the time of a save is not: it is ten times shorter than it was at 20,000 messages and still grows with the domain. C5 lacks the second device and the search.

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

The validator gains one optional export, `mere:script/domain-changes` (`crates/graphshell-endpoint/wit/world.wit`), in typed records:

- `changed` is each changed resource by IRI, with what it was and what it is, its facets and outgoing statements included. A removed one has no "is", and an added one no "was".
- `found` starts empty. The validator answers `more` with the resources it has to see: one by name, or all under a prefix. Djinn calls again with those added. Four rounds at most.
- `found` always comes from the graph as it would be after the save. The verdict on one record then does not depend on which others are in the same call, so a domain checked for the first time is cut into calls of at most 4 MB, in any order, and has no size limit of its own.
- One call's `changed` and `found` together stay within the 16 MB of today. A rule that asks for more is refused by name, so that an application learns which rule reads too much.

`mere-records` carries the same thing for the rules themselves (`crates/domain/records/src/changes.rs`). `ByRecord::check(changed, look)` judges a set of changed records; `Look::one`, `Look::under` and `Look::part` answer from the records at hand or note what is wanted. `ByRecord::together` names the records that have to be judged in one call. Checking a whole set is checking each of its records, so an application's own check before it saves (`Vocabulary::check_from`) and Djinn's use one set of rules. `judged_over` runs an application's rules both ways over random saves and fails if they disagree.

**Rules that read everything** have to change, because no prefix is small enough for them. Those known: Signalman's voice clips must equal the set its messages name, and all its accounts must have one owner. A voice record now names its message, and accounts are few enough to ask for together.

**What is still judged whole.** A graph that holds pages, fields, couplings or import records goes to the validator whole, with the 16 MB limit. Turnstone's sessions are such graphs. Hocket's rules read one project whole. Knot's `notes` domain has no application validator.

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
- `Vocabulary::write` checks only what it removed, instead of reading the whole domain back.
- A door tells Djinn which heads it holds (`mere.session.hold`), and is then sent the edits since that head (`SessionGraphChangeV1`) wherever only plain edits lie between, at most 64 of them. A door that says nothing is sent the whole graph, as before.
- Sealed values are postcard behind a version header (`mere`, `crates/system/catchment/src/sealed.rs`), and a line of a `.jsonl` log is that in base64. Values in the earlier JSON form are still read.
- The application's side goes by what changed as well. `domain-store` remembers the last eight versions it read (`Readings`, `host/ports/domain-store/src/attached.rs`) and reads the next from what moved between them (`Vocabulary::read_since`); a save is written over the records already read (`write_over`) and judged from the graph it started from.

- Done when: a save's time and its growth on disk are flat between 1,000 and 20,000 messages, within a factor of two.

### C5. Proof
- Done when: Signalman's 20,000 messages are saved, reach a second device and are searched, and its S5 closes with the numbers.

## Order with other work

`authority-host`, `authority_guest.rs` and `domain-store` are also in the standards work's reach, and `pandect` in the document checkpoints work's. Both are told before C1 and C2 begin.

## Findings

- 2026-12-25. `GuestRuntime::validate` encodes the whole graph for each call (`host/ports/mere-resident/src/authority_guest.rs`), and `Budget::default` holds the 16 MB and 128 MB (`host/crates/script/authority-host/src/lib.rs`).
- 2026-12-25. Sealed values were JSON with each byte written as a decimal number, inside and outside the seal. That made a stored record about ten times its size: 1,000 short records took 34 MB in `causal.redb`, and take 4.8 MB in the postcard form.
- 2026-12-25. Asking for one kind of record at a time runs out of rounds. Rules ask for every kind they need in one `Look::part`.
- 2026-12-25. `GraphGrammar::apply` has the bases in hand and passes only the result to its validator (`mere`, `crates/system/pandect/src/domain_graph.rs`). Accepted revisions are remembered for each validator (`sync/domain_graph/verdicts.rs`), so a new version of one checks the history again.
- 2026-12-25. What is left of a save's cost is the application copying and comparing its whole set of records: `Kept::save` and `Attached::update` clone and compare `Records`, which grows with the domain. No single step holds most of it. Making it flat would take a record set that shares what did not change.
- 2026-12-25. A run at 20,000 messages took 21 to 25 seconds for each save while other builds used the machine, and 1.9 seconds without them. Time a save only on a quiet machine.

## Progress

- 2026-12-25. Plan written.
- 2026-12-25. C1, C2 and C4 built, with the rules of C3 for four applications.
- 2026-12-25. The application's side of C4 built. Timings are in the [receipts](../../archive_docs/receipts/2026-12-25_domain_change_check_plan_receipts.md).
