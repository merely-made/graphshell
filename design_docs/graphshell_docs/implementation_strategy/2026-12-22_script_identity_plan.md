# Script identity: a checksum names what ran

**Status: landed, 2026-12-23.** S1 to S4 landed. What is still open is under
Findings.

One identity for everything a person lets in that can act: Lua scripts,
command packs and Wasm components, in Graphshell, Turnstone and Knot. The
[components plan](2026-12-17_wasm_components_plan.md) owns how a component is
inspected, linked and run. This plan owns how any of them is named, how a
change is traced to it, and what an update keeps.

## Decisions

- **D1. The checksum is the identity (Mark, 2026-12-22).** New. "Couldn't that
  just be the identity? I'm not saying that like that arbitrarily changed files
  have to maintain a same identity ... Just that the thing says that the thing
  is what it says it is, and then you can also use that identity, right, in
  order to say that that is the thing that did the thing". No registry, and no
  key per script. An edited file is a different thing.

  Links: area The stack · draws on command-packs D10, mod-projects D2 · plans script-identity S1, script-identity S2 · summary A script, pack or component is identified by its checksum, which also names it as the author of what it did

- **D2. Multihash, SHA-256 by default (Mark, 2026-12-22).** Refines D1. Asked
  how to square SHA-256 with the November ruling on vocabulary packs. Mark
  chose "Multihash with SHA-256 as the default (recommended): matches what
  people publish with downloads and what Wasm registries use, and BLAKE3
  checksums still verify": "this". It covers scripts, command packs and
  components. `mere:linked-data-platform-lessons D22` keeps BLAKE3 as the
  default for vocabulary packs.

  Links: area The stack · amends script-identity D1 · draws on mere:linked-data-platform-lessons D22 · plans script-identity S1 · summary Checksums of executable content are multihash with SHA-256 by default, and recorded BLAKE3 ones still verify

- **D3. Updates apply unless they ask for more (Mark, 2026-12-22).** Refines
  D1. Offered: keep an identity across an update automatically unless it asks
  for more permissions, as a setting. "Well, that sounds like a good idea.
  Sure. Then, if it's doable and reasonable and practicable", and "to not make
  up our own solution to things, and instead to recognize the existing
  standards and use of them."

  Links: area The stack · amends script-identity D1 · plans script-identity S3 · summary An update applies automatically unless it asks for more permissions, as a setting, using existing standards

- **D4. The author's signature marks an update (Mark, 2026-12-22).** Refines
  D3. A checksum cannot say that one file is an update of another. Offered: an
  update signed by the same author, asking for no new permissions, applies on
  its own, and an unsigned one asks first. "yes".

  Links: area The stack · amends script-identity D3 · plans script-identity S3 · summary An update signed by the same author applies on its own when it asks for no new permissions, and an unsigned one asks first

## The model

| Question | Answered by |
| --- | --- |
| What is it? | The digest of its exact bytes |
| Is it what I downloaded? | The same digest, compared with the published one |
| What may it do? | Grants to its subject, checked live |
| Which installed copy? | `ResidentId`, given by the host |
| What did it do? | The change's author: subject and revision |
| Is this an update of it? | The author's signature (D4) |

**Text and bytes.** Text is the OCI digest string, `sha256:<hex>` or
`blake3:<hex>`. Bytes are the multihash. `proofs::Hash` is the one type for
both and reads the multicodec name `sha2-256` too. Hex with no name in front is
BLAKE3, because that is what every such stored value was.

**Subject.** Servitor's `Subject` is 32 bytes with no function name, and
certificates are issued to it. A script holds no key and signs nothing, so its
subject is a name rather than a public key: the raw digest of the body at
install. `BodyRevision` holds the named hash and is what a run checks.
A subject is never rewritten, since its certificates, its file names and its
node address all contain it.

## What the switch does to existing installs

Replacing the function alone would have broken three things. Each now verifies
under the function it was recorded with.

| Stored | A bare switch | Now |
| --- | --- | --- |
| Turnstone installs | `rebuild` compares the body's hash with the subject, so every earlier install would load as revoked | Keep subject, certificates and records |
| The same pack installed again | A second copy beside the first, both answering the same watch | Finds the earlier install |
| `InstallRecord` hashes | "Component changed", until re-admitted | Verify. Re-admission of the same bytes records SHA-256 and keeps the build |
| Saved WASI command bindings | Back to inspection | A BLAKE3 key is checked with the first formula, a SHA-256 key with the second |

## What stays on BLAKE3

- Content addresses: blobs, manifests and anything Iroh fetches.
- Vocabulary packs, by `mere:linked-data-platform-lessons D22`.
- The resident's authority guests (`mere-resident/src/authority_guest.rs`).
  They are signed `mere.pack/2` files addressed by the pack's canonical digest,
  and D22 covers those. The pinned component hash follows the pack.
- Identifiers derived from text, such as certificate nonces.

## Phases

### S1. Checksums

- `proofs` holds the multihash type; Eidetic re-exports it.
- New installs, admissions, builds and bindings use SHA-256.
- Done when: the digest shown for a new install equals `sha256sum` of the file,
  tests cover each row of the table above from its BLAKE3 form, and changed
  bytes are still refused under both functions.

### S2. Every change names what made it

Before this phase, a run's journal entries for Turnstone's scripts and
components carried `Author::script(subject, revision)`, and a pack's were
credited to the person. Turnstone's journal is held in memory, so neither
survived a restart. Knot kept the last 32 pack edits in memory.

- A pack is a manifest and its files, so one file's checksum does not cover
  it: the grants are in the manifest. Name the pack by the digest of an
  [OCI image manifest](https://github.com/opencontainers/image-spec/blob/main/manifest.md)
  that lists each file with its own digest. That is the standard form for
  content in several files.
- `installed.json` records that digest. A conformant pack whose files changed
  on disk is refused at load, as a component is. Today it holds only the path
  and level, so an edit made while the app is closed loads as if admitted.
- An invocation from a pack carries the pack's author entry into the journal.
- Each run the app acted on goes in `command-packs/runs.jsonl`: the pack's
  digest, the command, what it changed and, in Knot, the edit receipt. The
  pack's bytes go in `command-packs/store`, an
  [OCI image layout](https://github.com/opencontainers/image-spec/blob/main/image-layout.md).
  The last 1000 runs are kept by default, and a pack no kept run names is
  removed.
- Turnstone's scripts and components use the same log, one per session, in
  `denizens/changes.jsonl`. Their bytes are already in the session.
- A dev-mode run is named by its files as they were read for that run, under
  the `mod.toml` that was loaded. A list saved before packs were pinned loads
  once as it is and is pinned then.
- Done when: after a restart, a change made by a pack, a script and a
  component each lead back to the exact bytes that made it, and an edited
  conformant pack is refused until re-admitted.

### S3. Updates

**The signed file.** A release is one of Eidetic's signed pack files
(`mere.signed-pack/1`): a COSE_Sign1 signature by an Ed25519 key over a header.
A command pack keeps it in `pack.signed` beside `mod.toml`, and a script or
component in `<file>.signed`. No format is added. The
[Wasm signature format](https://github.com/WebAssembly/tool-conventions/blob/main/Signatures.md)
calls itself a work in progress and describes modules only.

- The header's one part holds the SHA-256 of the code: a pack's OCI manifest,
  or the file itself.
- The header's id is the author's `did:key` and the name, as
  `did:key:z6Mk...#tidy`. A reader rebuilds it from the key that signed, so a
  key cannot sign under another author's id.
- The header's version is a SemVer version.
- Permissions are not repeated in the header. They are read from the code it
  covers, so the two cannot disagree.

**The rule.** The app remembers the release a person let in. A later one is an
update of it when the author and the name are the same.

| The new release | What happens |
| --- | --- |
| Same author, newer, asks for nothing new | Applies, when the setting is `apply` |
| Same author, asks for more | Waits, and says what it asks for |
| Same author, not newer | Waits, so an old release cannot be put back unseen |
| Another author, or unsigned | Not an update. A changed pack is held, and a script is a separate install |

- The setting is `apply` (the default), `ask` or `never`. Packs, scripts and
  components in one app share it, in `command-packs/updates.json`.
- While a pack's update waits, the version let in keeps running from its copy
  in the store. The person accepts the exact checksum they were shown.
- A signature found later beside a pack already let in is ignored until a
  person admits the pack again. Otherwise anyone able to write to the folder
  could sign it and then choose its updates.
- Going back returns to the version the last update replaced. The version left
  behind stays on offer and does not apply again by itself.
- A script or component keeps its node, `ResidentId`, subject, world and history. Its
  revision and generation change, its old certificates are withdrawn and new
  ones are issued. The subject is then the checksum of the first version, and
  the admission record names the current one. This is option B's outcome in
  `resident_delegation_petition_note` P2 with the subject still made by
  Turnstone; custody deriving it stays with that note.
- Scripts and components update when a person chooses the new file. They have
  no folder to look in.
- Done when: an update with the same grants keeps history and permissions, one
  asking for more waits, one signed by another key is treated as a stranger,
  and going back to the previous version works.

### S4. Seeing and managing them

One list of everything let in, under "What you've let in" in Turnstone's
Settings. It reads the records above and adds no store of its own.

**A row.** Name and kind (script, component or command pack), whether it is
running, paused or stopped and why, its checksum, its author and version, what
it may do, and what it changed on this map: how many runs, how many pages, and
the latest pages by name.

| Button | Script or component | Command pack |
| --- | --- | --- |
| Pause, Resume | Its triggers are skipped and counted | Its commands leave the menus and do not run. Kept across a restart |
| Undo its changes | Every run on this map that can still be undone, newest first | The same |
| Update, Go back | As in S3 | As in S3 |
| Remove | Withdraws its permissions and takes it off the list | Takes it off the list. Its files stay |

Something removed stays on the list while it has changes that can be undone.

**Undo.** `revert_change` in `incipit-graph` already works out the reverse of a
change and leaves alone what somebody else changed since. It needs the map
before, after and now, which the app does not have after a restart.

- When a run ends, the app takes the reverse edits and, for each, the value the
  run left behind. For a page the run added, that includes its links.
- They go in the run's saved record, in `receipt`. A run whose undo is over
  64 KB is saved without it, and the row says so.
- Undoing applies an edit only where the map still holds the value the run left.
  Anything changed since is kept, and the result says how many were.
- An undo is the person's own change in the journal. The run's record then says
  when it was undone, so it is not offered twice.
- Undo covers the map. A page opened, a file written or a message sent is not
  taken back, and the row says that.
- Knot's document undo already takes back a pack's edit as one step, so Knot
  gets Pause and Resume only.

- Done when: a script, a component and a pack each appear with their checksum,
  author, permissions and changes; a paused one does nothing and stays paused
  after a restart; undoing after a restart removes what a run added and keeps
  what the person changed since; and a removed one can still be undone.

## Findings

- 2026-12-22: why BLAKE3. Eidetic chose it on 2026-05-09
  (`eidetic/design_docs/eidetic_docs/research/2026-05-09_eidetic_design_pass.md`
  §11) because Iroh's blobs use it and it can verify part of a large download.
  Neither applies to a small installed file. The component code took it on
  2026-11-25 (`8a12d45d`) with no reason recorded.
- 2026-12-22: the [OCI image specification](https://github.com/opencontainers/image-spec/blob/main/descriptor.md)
  registers both `sha256` and `blake3`. Support for SHA-256 is required and for
  BLAKE3 optional. `wasm-pkg-tools`, which writes `wkg.lock`, accepts only
  `sha256:`.
- 2026-12-22: no installed scripts, components or command packs were found on O-PC. The
  rest of the fleet refused the login or did not answer, so it was not checked.

- 2026-12-22: a change that a request makes later, such as a page load the pack
  asked for, is still credited to the person in Turnstone's journal. The author
  is set only while the requests are carried out. Scripts already had this limit.
- 2026-12-22: uninstalling a component in Turnstone deletes its file, so its
  earlier changes then lead to its checksum and no longer to its bytes.

- 2026-12-23: signing needs the author's Ed25519 key itself. Custody signs
  with derived keys and does not hand one out for this, so the apps have no
  "sign" action yet. The `sign_pack` example in `command-packs` signs a pack from a key file.
- 2026-12-23: an update to a script writes its admission record at once and its
  node when the session is saved. A crash between the two leaves the script
  refused until it is installed again.
- 2026-12-23: a person's tags on a page live on the content the page shows, and
  not on the page itself. An undo that compared only the page removed one the
  person had tagged. It now compares those tags too, and leaves a kept page whole.
- 2026-12-23: a relationship the person adds between two pieces of content, other
  than a tag, does not keep a page a script added. The page goes to the recycle
  bin and can be recovered.
- 2026-12-23: runs saved before S4 carry no undo, so they are listed with
  their changes and without the button.
- 2026-12-23: the S4 tests use a script and a pack. A component takes the same
  path as a script and was not run on its own.

## Progress

- 2026-12-22: plan written; D1 to D3 recorded. S1 landed in Eidetic's
  `proofs` and in Graphshell, with their tests passing. Turnstone needs
  `servitor::BodyRevision` to hold the named hash, which Distillery's
  `athanor` also constructs, so those two wait together.
- 2026-12-22: S1 finished. Turnstone names a new install by its published
  checksum and keeps the identity of one made under BLAKE3. Distillery labels
  its workshop revision as BLAKE3, with its records unchanged.
- 2026-12-22: D4 recorded. S2 finished in Graphshell, Turnstone and Knot. A pack
  edited while the app is closed is listed as not loaded, with its reason, until
  it is admitted again or forgotten. Turnstone's inspector lists the latest
  saved runs that changed a node.
- 2026-12-23: S3 finished in Graphshell, Turnstone and Knot. All three read
  Eidetic's signed pack file. The pack controls in Turnstone and Knot show the
  author and version, a waiting update and its reason, "Go back", and the
  setting.
- 2026-12-23: S4 finished. Turnstone's Settings has one list of scripts,
  components and packs, with Pause, Undo its changes, Go back and Remove. Knot's
  pack list has Pause and Remove. The saved undo is `KeptUndo` in
  `incipit-graph`. The page was drawn from the real Settings pane with test
  scripts. Installing a script in the whole app needs an unlocked identity, so
  that was not run.
