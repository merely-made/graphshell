<!-- The Cargo package is mere-resident; installed executable names remain djinn. -->
# Mere resident composition

Djinn is Mere's local desktop resident. It composes the owner-held parts of a
personal device: Personae authority, Graphshell's local browser
and application brokers, personal sync,
[Knot's](https://github.com/merely-made/knot-editor) source/sync/evidence custody,
per-profile Castellan custody (held by `djinn-custodian` under the owner's own
account; Djinn is its client and never holds the vault), and the shared physical blob store.

For the desktop workflow, see [Browse and share a mere in Djinn](mere-graph.md).
See [Common graph and additional Meres](#common-graph-and-additional-meres) for application and owner controls.

Graphshell remains the local session and admission protocol. Knot remains the
Djot editor and document authority. Djinn owns their shared process lifetime
when they use persona-held state.

Identity startup, profile selection, public identity, scoped custody operations
and native-interaction commands come from Dramatis's `dramatis-resident`.
The independent custodian owns the vault and wallet. This package supplies the
graph projections, door wiring, concrete platform dialogs and the lifetime of
the services it composes. Its normal graph contains no custody implementation.

## Named linked-data views

Apps can use the `saved-views` feature of `mere-overmap` to share a named question and the named RDF statements the owner chose for it. `SavedViewsClient::share` checks the session revision and commits the definition, source IDs, original revisions and vocabulary selections together. On each run the caller reads the current disclosure for each source under the saved lens. Changing a source revision retires its older lens projections. Withdrawing a source removes its current statements from every lens.

Build the native command from `host/` with `cargo build -p mere-resident --features saved-views --bin mere-reservoir-view`. Give the application `mere-reservoir-view` an owner grant for the explicit domain it will read. With a running resident, use its configured local endpoint and substitute the domain, session and lens directory you selected.

```sh
mere-reservoir-view rehearsal-notes current list
mere-reservoir-view rehearsal-notes "$session" open "Rehearsal note targets"
mere-reservoir-view rehearsal-notes "$session" run "Rehearsal note targets" /path/to/lens-directory
```

The list includes the attached session UUID. Open prints the portable definition. Run prints its rows grouped by source ID and original revision. A null revision means that this lens currently has no disclosure for that source. The ordinary explicit domain route can create the first empty live session in a served domain. An app that already holds its selected connection can borrow that connection with `SavedViewsClient::borrow_held`, which verifies its attached session before reading the graph.

## Run

The default build links no Reticulum-licensed code. Features
`knot-site-nomadnet` and `moot-site-nomadnet` add NomadNet serving through
retinue and tulle, whose license bars any use that contributes to training or
developing a model.

### Explicit Moot site endpoint

Feature `moot-site` adds a local public Gemini or Scroll endpoint over supplied
Gemot and Eidetic owners:

```text
cargo run -p mere-resident --no-default-features --features moot-site --bin djinn-moot-site -- ENDPOINT_ROOT OWNERS_JSON
```

The versioned owners file names `moot_id`, `moot_directory`, `content_database`,
`retention_revision`, `availability` and `erasure`. Governance is reopened from
signed genesis. It contains no author signing key. This standalone caller uses
redb; an embedding supplies existing owner handles to `MootSiteService`.

Stdin accepts one JSON command per line: `configure` with a `SiteBindingV1`,
`GeminiListenerPolicyV1` and optional `transport` (`"gemini"` or `"scroll"`),
`import` with local signed-record and optional snapshot
paths, `start`, `status`, `stop`, or `shutdown`. Replies describe success, refusal
and endpoint status. Import is explicit local delivery, with signature and
content verification; admission and retention span separate owners and a later
failure does not roll back facts already admitted. Ordinary requests acquire
nothing. An empty or ambiguous selection, lost authority or withdrawal refuses
subsequent requests once the signed updates have been admitted locally.

Omitted transport keeps existing commands and descriptors on Gemini. Scroll
configuration requires a Scroll snapshot; a later collection selection cannot
switch the listener's protocol. Scroll preserves native full/abstract bytes,
UDC class, author, language and date fields. Each path has one declared language;
request preferences do not choose a variant. Static-site requests must name the
actual loopback endpoint without credentials, query, fragment or path parameters.

The binding and TLS identity survive restart. Restart serving requires the
configured opt-in policy and a currently valid selection. `stop` durably clears
the running intent; shutdown/EOF joins listener and connection work while
preserving it. Armillary records actual task outcomes. Local disk I/O and bounded
snapshot decoding run inline and are not preempted by network deadlines.
Desktop publishing controls, the main resident broker's owner attachment,
remote acquisition, hosting promises and Micron listeners remain later
consumer gates. The snapshot-handoff client is Knot's `knot_site`.

### Personal resident

```text
cargo run -p mere-resident --bin djinn -- --dir <personae-vault> --data-root <data-root> \
  --browser-endpoint <endpoint> --app-endpoint <endpoint>
```

The default browser and app endpoints
belong to the installed resident, which the installer launches with
`--installed`. Any other run refuses them and names its own.

`--log-filter <directives>` sets the tracing filter (`info` by default, for
example `info,iroh_gossip=debug`). `--events-file <path>` appends one JSON line
per lifecycle event: `started`, `listening`, `ready`, `stopping` and `stopped`
with its reason. `djinn --resident-status` prints a running resident's status
from its app door, and `djinn --stop-resident` stops it the way Ctrl-C does;
both routes are owner-only.

`--diagnostics-config <path>` opts into an in-memory redacted lifecycle history.
The JSON file requires explicit ingress and retained record/byte/age bounds and
a sampling rate. For example:

```json
{"ingress_records":32,"ingress_bytes":65536,"ingress_age_secs":300,
 "retained_records":32,"retained_bytes":65536,"retained_age_secs":300,
 "sample_rate":1.0}
```

A zero in any ingress or retained bound disables that buffer; `sample_rate`
must be between zero and one. `djinn --resident-diagnostics` reads the bounded
copy through the existing owner-only status route. Absent configuration reports
disabled coverage. Only fixed lifecycle phases and explicit stopped outcomes
are retained; profile/credential/endpoint/error text is excluded before queue
admission. The event file remains separate. This history is neither a durable
journal nor a final stopped receipt after process exit, and it installs no
process-wide capture of other logs. Each reader has an independent cursor. Byte limits use admission accounting,
not JSON output size.

The default configuration continues to read the existing Graphshell
application directory. That is a compatibility bridge for selected profiles,
pairing records, and content-store migrations, not an additional resident.

An enabled personal Knot lane obtains its keys from custody before opening its
store. Knot startup repairs legacy checkpoint storage from authenticated signed
history before Djinn exposes the route. A completed rewrite logs the previous
and rebuilt checkpoint IDs and preserved-key count. Missing history or keys
require recovery; the lane refuses to open. Legacy replacement currently
supports Unix. The [receiving receipt](../../support/family-promotion/knot-checkpoint-intake-20261022.json)
records the imported source and qualification; backups and filesystem snapshots
retain their own cleanup requirements.

## Installation and SSH

Desktop builds ship `mere-panel` beside `djinn`. Build both from `host/`:
`cargo build --release -p mere-resident --bin djinn -p mere-panel --bin mere-panel`.
To let Djinn also use Tor and I2P for releases, add the features:
`cargo build --release -p mere-resident --features tor,i2p --bin djinn -p mere-panel --bin mere-panel`.
The `i2p` feature brings in C code (`libz-sys`).
The Linux and Windows installers pick up the sibling executable when present.
`djinn --show-mere-panel @local` opens the panel with **Browse meres** available.
Use `domain@mere-uuid`, optionally followed by `/session-uuid`, for a
resident-backed pane. A domain with an unverified ID can be shown as a hint
but cannot select an access list.
The calling process receives only the result of requesting a window. The resident refreshes access and graph records over private inherited pipes to its child.
**Open full Mere view** shows saved sessions, nodes and their fields in Djinn.
Selecting a mere from **Browse meres** opens the same read-only graph.
**Open in Turnstone** is a separate launch that requires Turnstone's own direct access.

On Linux, `install-linux.sh` takes prebuilt Djinn and `personae-vault`
binaries. It installs a systemd user unit, enabled at login, without building
on the target. The optional last two
arguments set the resident's memory ceiling and CPU quota:

```sh
bash ports/mere-resident/install-linux.sh /path/to/djinn /path/to/personae-vault 768M 50%
systemctl --user start --no-block djinn.service
```

The native desktop dialog creates or unlocks the vault. Passphrases are not
stored in the unit, environment, or installer. Start from the desktop user's
session so the systemd user manager has its display and session bus environment.
Djinn serves no SSH agent; fleet login stays with the desktop's own agent.
An active resident or another owner's unit is preserved; a stopped unit's
stale app socket is removed only after checking its type, owner, inode and
absence of a listener.

On Windows, `install-windows.ps1` takes prebuilt Djinn and native relay
binaries, with `djinn-custodian.exe` beside Djinn or named by
`-CustodianBinary`:

```powershell
pwsh ports/mere-resident/install-windows.ps1 -DjinnBinary C:\path\to\djinn.exe -NativeHostBinary C:\path\to\graphshell_native_host.exe
```

It stops the installed Djinn and its custodian, puts the new files in place and
registers the `djinn-resident` logon task at normal priority (`-Priority`; the
custodian inherits it). It then starts Djinn, waits for `--resident-status` to
answer, ends Djinn once and waits for the launcher to bring it back. Stopping
the custodian locks the vault, so answer the passphrase box within
`-StartTimeoutSeconds` (300 by default). `-DjinnArguments` adds launcher
arguments such as `--prefer-passphrase`. A native relay or Mere window that is
open keeps its old file until it closes.

### Updating an installed resident

`djinn --version` prints the binary's version, the commit it was built from
and whether that tree was dirty. `--resident-status` reports the same as
`build`. A plain `cargo build` records no commit.

Djinn has no update mechanism of its own. The pushed route (Luggage's SSH
receiver, the `djinn-resident-upgrade` adapter, the release scripts and the
updater accounts) was withdrawn on 2026-12-04 and its code deleted
(Graphshell's long-runs plan, D90). Updates will follow an established tool
used as intended, with at most a thin adapter; which one is not chosen.
Until then a host's resident is replaced by building it there and
installing it again.

`services` in `--resident-status` is what the resident was configured for and
which of it opened: the reservoir (`off`, `unavailable` or `open`), the
resident's own routes, the applications the owner granted, and how many meres
it holds and serves. It gives names and counts only. A mere's routes carry its
domain, so meres are not named, and why a service did not open stays in the
log. The status route is granted to the `djinn` label alone, over the
owner-only door. That label is not pinned to an executable, so any process of
the owner's account can claim it.

`install-windows.ps1` prints the one firewall rule the installed path needs
(D5 (10)) when none names it; the owner creates it once, elevated.

An existing Windows OS-protected vault without a passphrase uses
`djinn --enroll-passphrase --native` for first enrollment. It asks twice in
masked native prompts, preserves the existing root and profiles, and refuses
cancellation, unavailable UI or an already-enrolled vault without a terminal
fallback. A persisted lock must first be opened with Windows Hello. Subsequent
changes use Dramatis's **Change passphrase…** action.

When native authentication is needed, an installed resident may use
`--prefer-passphrase` to open the vault-passphrase box directly, including during
cold startup and Dramatis unlocks. This requires an already-enrolled passphrase for an OS-protected vault;
it does not unlock storage or bypass verification. Without the option, native
unlocks continue to offer OS presence first.

On Windows, `install-ssh-server-windows.ps1` runs elevated to install the inbox
OpenSSH Server, initialize missing host keys, and enable `sshd` automatically.
It permits public-key authentication for one named local account and restricts
the firewall rule to one peer IPv4 address. Existing SSH configuration owned
elsewhere is refused for review. For an administrator account, pass the peer's
public Ed25519 key as `-AuthorizedKeyFile`; enrollment appends it to the
administrator key file and applies the Windows-required ACL. The script is
for an administrator login, as used by this lane. Inspect its public host-key
fingerprints locally before pinning the host at the peer.

Windows' native identity unlock uses desktop Windows Hello with a visible
parent window owned by Djinn. Its UI thread keeps that window responsive
while Castellan verifies presence; the parent closes when verification ends.
There is no SSH agent to unlock. After a lock, use the resident's native
unlock action, or `djinn --unlock` at a terminal; `djinn --lock` locks from one.
`--unlock` asks the resident when one answers, and otherwise finds or starts
the custodian and sends it the unlock directly (the resident follows the lock
fact); `--unlock --native` asks the resident only. The passphrase is read
without echo.

Djinn starts `djinn-custodian` on demand, detached, so it outlives the
resident and Djinn's restarts. The binary is looked for beside Djinn's own
executable, then at the custodian's place under the owner's profile (macOS:
the signed bundle there only); there is no PATH search. With no configuration
yet, Djinn runs `djinn-custodian setup` first. A resident started while the
custodian is locked and nothing can ask waits with identity pending.

On each unlock (the terminal's, the resident's, or one the resident observes)
Djinn has the custodian mint an SSH user certificate for the operator's public
key and writes it beside the key (`id_ed25519.pub` gives `id_ed25519-cert.pub`),
for `CertificateFile` in `ssh_config`. Only the `.pub` file is read. The terms
are every principal the open persona's face carries and the 12 h maximum.
`ssh-certificate.toml` in Djinn's app directory (beside `lock.toml`) may name
another `key`, narrow `principals`, or shorten `valid_minutes`. A missing key
skips the mint, and `--resident-status` reports `ssh_certificate` in words.
Fleet login otherwise uses the desktop's own agent.

These scripts establish SSH execution and custody. The Iroh SSH proxy,
cross-device CA approval, and fleet pairing ceremony remain work in the
device-pairing plan. Installing an SSH server does not establish those grants.

## Saved Gemini sites

Knot's `knot_site` client (knot-editor, feature `site-handoff`) submits an
ordinary saved Knot site to the running resident through its owner-only
application broker, as `knot-editor` under Knot's declaration. The handoff
contract lives in `knot_site::handoff`; this resident owns the listener. Each selected Personae profile has one
publication, its own certificate, and independently retained content.

```text
knot_site publish <site-directory> 1965 --resume
knot_site status
knot_site stop
knot_site remove
```

The port is optional; zero asks the operating system for a free loopback port.
Status reports the bound address, snapshot digest and certificate fingerprint.
Browse `gemini://localhost:<reported-port>/` in Lagrange. The stock 1.21.1 client
passed with this hostname; its IP-literal certificate check refused the same
loopback certificate, so `127.0.0.1` is not an accepted Lagrange URL receipt.
`--resume` explicitly enables serving after a resident restart. Without it,
the saved publication starts stopped on the next run. The default listener is
restricted to `127.0.0.1`. The broker endpoint follows
`GRAPHSHELL_APP_ENDPOINT`, matching the resident's `--app-endpoint` when one is
selected.

Publishing selects saved bytes once. Later source edits become visible only
after another successful publish. Stop releases the listener and retains the
publication. Remove forgets the serving record and releases its storage lease;
status reports retained custody if cleanup needs retrying. The profile's TLS
identity remains available for its next publication. Missing or mismatched
identity files are refused during serving restoration.

The initial caller is a command-line utility. Knot's desktop controls, explicit
certificate rotation, additional protocols, public binding and governed moot
hosting remain separate integration work. Exporting Tabard's Lagrange palette
does not change Gemini page content or this listener's policy.

## Paired devices

`djinn-devices` asks the running resident where each paired device is now,
through the same owner-only application broker. For every device paired in
this profile's personal sync it prints the node id, label, root, pairing id and
time added; whether the device is connected now; every address the transport
holds for it, the live ones marked active; and the last saved dial hint,
decoded into its direct addresses and relay.

```text
djinn-devices
djinn-devices --json
```

The directory is read-only and lists paired devices only. The broker endpoint
follows `GRAPHSHELL_APP_ENDPOINT`, as Knot's `knot_site` does.

## Resident inference

Build with `--features inference` for a CPU model-library lane, or
`--features inference-gpu` for the first discrete GPU. GPU selection is
probed and refused when that adapter class is unavailable. Owner settings
name the exact imported row and output limit:

```json
{"inference":{"model":{"library":{"row":"blake3:<row hash>","device":"gpu","max_tokens":256}}}}
```

The lane requires a `distillery` block and shares its persona's model library.
`esp`'s `import_inference_model` example imports a local checkpoint and declared
template into that library. Its printed settings select CPU; change `device`
to `gpu` for the GPU build. The `inference.ask` route is granted to Turnstone.

Passing a streaming-options JSON file as the import example's sixth argument
stores weights as immutable per-layer artifacts. The same library setting
selects that row on CPU or GPU. The resident reads and verifies one layer at a
time through its existing library owner, releases the library lock before
tensor work, and uses bounded query blocks during prefill. Its execution loader
has a `/layer-stream-v1` suffix, so checkpoints cannot silently resume through
another loader. The native I6 decoder rows qualify a model exceeding GPU
memory and bounded long prefill; the plan records those measurements and the
resident composition regressions separately.

An indexed GPU row can also carry an explicit `weight_cache` block:

```json
{"host_bytes":3221225472,"device_layer_bytes":4294967296}
```

These illustrative numbers are owner limits, not detected free memory. The
optional block belongs inside `library`; absence preserves uncached streaming.
`host_bytes` bounds the retained capacity of verified immutable encoded layer
buffers (at most 128 entries). `device_layer_bytes` bounds additional retained
dense f32 layer-tensor payload during a generation. The owner must separately
reserve shared weights, KV, one transient streamed layer, execution workspace,
allocator overhead and other applications. These limits are not RSS or total
VRAM bounds. Nonzero cache settings are refused for CPU library execution;
device-layer caching currently refuses MoE and reduced-precision rows.

Caches admit a first-fit subset instead of evicting every layer on a cyclic
sweep. Remaining layers still stream. Host hits share their verified allocation;
source errors are not cached and tighter byte limits are rechecked. Device
weights stay inside the inference foreground guard and are dropped before that
guard is released; host buffers belong to the lane and can serve later asks.
Both caches are ephemeral. They change placement and repeated work, while the
original format, prompt, token sampling, checkpoint/session identity and model
content references remain the same. Debug cache counters report logical reads,
hits and payload/capacity bounds without recording prompt or answer text.
Performance qualification also needs an optimized tensor/backend build: an
unoptimized development backend can spend most of its time constructing and
submitting kernels even when the caches hit. Cache counters establish reuse;
measure generation separately from artifact verification, import and prefill.

A GPU ask preempts the GPU trainer through owner reclaim. The offer is
withdrawn while inference waits or runs; inference loads device tensors for
each ask and releases them before returning the GPU. CPU inference retains
its loaded model, with only shared weights resident for layered rows. Library
asks now retain exact token checkpoints in an
append-only encrypted log. Shutdown pauses unfinished asks and joins the actor;
local interrupted asks resume after reopen. Lock refuses the route, pauses at a
token boundary, clears materialized runs and their device-local data key, and
unlock rehydrates and resumes lock-paused work while the device retains a
current execution seat. Unlock also reconciles operations refused while locked.
Explicit pauses remain paused. A GPU pause drops
its KV cache and device tensors before releasing the foreground guard.

A qualified `esp.layer-weights/v2` row selects its declared f16, bf16, Q8 or
Q4 format through the same library setting. CPU rows use Flex for half precision;
GPU rows retain the trainer reclaim path. Imported format candidates must be
measured against bf16 before publication. The measured loader must match the
selected device's loader, and a format change refuses old checkpoints.

The optional `inference-stages` feature also composes automatic execution from
settings. It requires the live keyed personal graph and a layer-indexed library
row. For example, the `model` field can be:

```json
{"automatic":{"row":"blake3:<qualified-row-hash>","device":"gpu","max_tokens":128,"stages":{
  "local_resident_bytes":2147483648,"worker_layer_bytes":536870912,
  "max_peers":8,"max_hidden_bytes":16777216,
  "discovery_timeout_ms":2000,"discovery_every_ms":1000,
  "lease_wait_ms":10000,"call_timeout_ms":60000,"poll_every_ms":25,
  "lease_duration_ms":600000,"heartbeat_ms":10000
}}}
```

These numbers illustrate explicit owner limits. `local_resident_bytes` admits
weights and full-context KV for whole-model residence; zero skips that rung.
`worker_layer_bytes` is the offered layer/KV budget after reserving embedding/head,
RoPE, activations, allocator and backend space. Zero offers no worker. Neither
budget is a process RSS or VRAM limit. The device's existing mesh lending rules
still apply; an explicit resource allowlist must permit its device-addressed
`esp.inference.stage.<mesh-author-hex>/v1` resource and the restart class.

An ordinary ask first tries local residence within that budget, then discovers
current keyed readers offering the exact row, format and backend, posts real
stage leases, and falls back to local layer streaming if placement is unavailable
or leaves mid-answer. Discovery exchanges attested compute endpoints over the
existing personal connection, then uses Distillery's existing endpoint for
stage work. Compute joins a graph-scoped mesh across distinct profile roots.
Ask journals, device IDs and existing history retain their profile-scoped paths.
No prompt enters discovery, reservation, the mesh post or its fixed receipt.

`ResidentDistillery::enable_inference_stages` and the explicit staged actor API
remain available to embedding hosts. Both paths use the existing library and GPU
owner, exact-session guards and current graph seats through `PersonalGraphSeals`.
The vault holder refuses new work and waits for catalog, KV and tensors to drain
on lock. Historical readability does not authorize new stage work. Install the
holder before admitting application sessions. Native I8 rows use independently
rooted software devices/libraries on one physical computer; physical fleet
capacity and inter-computer latency require separate receipts.

The route also takes `distillery.inference/pause-v1` and
`distillery.inference/resume-v1` with the cancel payload's `{"run":"name"}`.
`distillery.inference/ask-sampled-v1` accepts `ask`, `max_tokens`, `temperature`,
`top_p` and `seed`; the owner cap still applies. Every keyed personal-graph
device can read received asks and resume one with the exact model session.
Inference borrows personal sync's existing key group and endpoint; devices
keep separate identity roots. Shared asks refuse until the device is keyed,
then become available through live key agreement. With personal sync off,
asks stay locally durable. Existing local history is imported when keyed.
Revocation excludes future epochs while preserving already received history.
The native/embedded composition can call `configure_inference_recall` with an
already-owned retained corpus and recall limits. Turnstone then uses
`distillery.inference/ask-recall-v1` with `{"ask":{"run":"name","question":"..."},"scope":[]}`.
An empty scope means the composed corpus. The route returns supplied passages,
source-version staleness, validated citations and their answer spans alongside
the run. Citation bases distinguish model markers from exact-quote annotations.
The journal retains exact source versions and selectors through restart and
personal-graph continuation. The desktop binary does not discover or reopen
Turnstone's app-owned browsing database. Turnstone publishes retained text over
the admitted route, with an owner namespace per browsing session, then asks
against that publication. Only supplied passages enter the sealed run journal.
The optional `inference.recall` object sets `chunk_chars`, `max_passages`,
`min_quote_chars`, `max_context_chars` and `max_corpus_chars`. When this object is
omitted, RecallConfig defaults apply. Inline publications above 128 KiB are
refused. The Turnstone native client is qualified through I5, including streaming,
pause/resume, cancellation and exact source reopening after both processes
restart with the origin offline. That gate uses a test-owned native resident;
the installed Djinn binary retains its separate gate.
See the
[resident inference plan](../../design_docs/archive_docs/2026-10-28/2026-10-15_resident_inference_and_recall_plan.md).

## Publishing

`0.0.2` is the source version of this workspace resident, not a crates.io
release. Knot Editor is pinned from its own public repository; the Graphshell
composition still uses workspace-only dependencies, so `cargo package` correctly
refuses it. A public Djinn release needs an installable package boundary and a
staged release of the Mere dependencies it exposes.

## Security boundary

Djinn holds durable authority but does not manufacture public services. Its
default personal-sync policy can use local discovery when the owner has
configured it; relays remain owner-selected transport configuration.

The following deployments are intentionally absent until a forcing consumer
defines their policy and acceptance receipt:

- a public Knot publisher;
- a Misfin receiver;
- a Gemot community host;
- a dedicated relay;
- a Secret Service daemon.

Castellan record and freshness keys are separately derived from the unlocked
Personae identity and opened per Djinn profile. Starting Secret Service also
requires a concrete persona selection and allowed-caller policy, so Djinn does
not guess either from a profile name.

## Lifecycle

Djinn uses Distillery's `lifecycle` module (the `mere-resident` crate until
2026-09-23) for the small rule shared with Distillery: close
resources in a concrete order, attempt every close, and retain every failure.
It does not share product policy, configuration, or service APIs with
Distillery.

## License

MPL-2.0

## Declared applications

An application may carry a declaration on its door hello
(`djinn::door::declaration`): the routes it opens, the projections it offers and
the custody calls and epoch derivations it needs. The owner's grants decide what
it receives; a connection gets only what both name. An undeclared request is
refused as undeclared, a declared but ungranted one as not granted, and an
application with a grant must declare. Knot and Turnstone are declared
applications.

Salts are named as UTF-8 text matched against the salt's bytes (`exact` or
`prefix`), or as `delegation_scope` for the binary-framed delegation signing
keys of a capability domain. `salts` may be released; `acts` are only signed
or attested with inside custody. A declared application's releases are not
drawn from the label release policy, though the floors still hold: never the
master's place, and station salts only for Signalman.

Grants are the `applications` entry of the profile's owner settings. Absent, the
resident uses Mere's defaults in `policy/default_applications.json`; an empty
list admits no application by declaration. Grants name namespaces, so an
application can add a need inside its granted namespace without a resident
change:

```json
{
  "applications": [{
    "app": "knot-editor",
    "routes": [{ "exact": "custody" }, { "exact": "reservoir" }, { "prefix": "mere/" }, { "exact": "published-site-v1" }],
    "custody": {
      "operations": ["status", "roster", "watch_lock", "release_epoch_keys"],
      "epoch": [{ "prefix": "mere.knot." }]
    }
  }]
}
```

When an application that already holds a grant declares a route the grant does
not cover, the owner is asked once per run whether to add it. A yes adds only
the declared routes and keeps the rest of the grant. A no changes nothing.

A declared provider still needs its `projection_providers` permission, and
offers only routes its declaration names. Other applications keep their label
grants (`CUSTODY_APPS`, the resident's first-party route grants and the label
release policy) until they declare. Retained-content payload scopes are still
chosen by label. Declarations, like labels, are statements within the same-user
transport boundary, not executable authentication.

## Approving an application's validator

An application that keeps records in a domain ships a validator: a wasm
component, and a pack signed by its author. Djinn checks every write to the
domain with it, on this device and on arrival from another. Whoever installs
the application approves it, once per persona and again for each new version:

    djinn --approve-domain music.pack --pack-address <hash> \
      --domain-component music.wasm --domain-owner woodshed

Then restart Djinn. The first approval binds the domain to that author's key,
and another author's pack is refused unless `--new-domain-author` is given.
`--approved-domains` lists what is approved, and `--revoke-domain <domain>`
withdraws it.

A validator that claims causal history lets its domain sync between paired
devices. Until personal sync is set up and this device can write to the
encrypted group, Djinn keeps such a domain on this device only. When sync
becomes available, Djinn copies those sessions into the synced store the next
time it opens the domain, and leaves the first store on disk.

The author signs with `cargo run -p mere-resident --example sign_domain_pack`.
It reads the key from a file and prints the pack's address.

## Application identity

The door records what the OS says about each connection's peer, and status
lists each admitted connection with its identity basis and peer account
(`djinn --resident-status`, `connections`). An owner grant may pin a label to
an OS identity with an `identity` entry: `macos` (code signing team and
identifier), `windows` (executable image, the same-user posture of a path,
read by the peer's process id at connect rather than bound to the
connection) or `linux` (an executable and arguments the resident launches). A pinned label
without that identity is refused; a grant without a pin for the running
platform is development mode, which status reports. Mere's defaults pin none.

`djinn --launch <app>` asks the running resident to start an application by
its grant's `linux` launch. The child receives a one-time handle on
descriptor 3 and claims it first in `main` (`djinn::door::launch::claim`),
which closes the descriptor and clears its variable before anything is
spawned; Djinn's door client carries it on every route hello, and the handle
stays live until the child exits.

```json
{
  "applications": [{
    "app": "knot-editor",
    "identity": {
      "macos": { "team": "ABCDE12345", "identifier": "com.merely.knot" },
      "linux": { "executable": "/usr/bin/knot", "args": [] }
    }
  }]
}
```

## Holding other people's release logs

The resident can keep copies of signed release logs and serve them while their
publisher is away. It holds only the logs listed in the profile's owner
settings, and loads the list on restart:

```json
{
  "holder": {
    "max_logs": 64,
    "refresh_minutes": 60,
    "peer_tickets": [],
    "logs": [{
      "log": "<64 hex digits: the log's public key>",
      "hints": ["noise+tcp://203.0.113.7:7000/<peer key>"],
      "max_editions": 256,
      "max_content_bytes": 67108864,
      "hold_until_ms": null
    }]
  }
}
```

`hold_until_ms` is Unix milliseconds; absent or null means until the entry is
removed. A log that is no longer listed is deleted at the next start. The holder
has a network key and a ticket of its own, written to the log when it opens, and
its copies live in `release-holder/<persona>/` under the data root. Without a
`holder` entry the lane stays off.

It keeps the pages the newest editions name too, up to `max_content_bytes` for
each log; older pages go first, and 0 keeps none.

To put some of those logs on the web, add:

```json
{
  "holder": {
    "relay_only": true,
    "web": {
      "listener": { "version": 1, "listen": "127.0.0.1:8970", "public": false },
      "logs": ["<64 hex digits>"],
      "front": null
    }
  }
}
```

`relay_only` is required when `iroh` is enabled (the default), and needs a relay
in `coop_relay_urls`: web pages are allowed only when every enabled way in hides
IP addresses, so the holder never learns a publisher's address and the publisher
never learns the holder's. Relay-only iroh, I2P and Tor hide addresses; a direct
iroh peer ticket or a `noise+tcp://` hint does not. A holder with `web`, or with
`iroh` off, refuses to open with a `noise+tcp://` hint, and one with `web` also
refuses a direct peer ticket. Status names the entry, and the log gives only its
list index. `relay_only` without `web` refuses neither: it hides this computer
from iroh peers, and `noise+tcp://` hints are still followed directly. With `i2p`
on as well, those hints are skipped and `holder_note` says so. When using
iroh, the publisher must be relay-only as well, or its device can still tell the
holder its address through the relay. The relay sees both. See
[`release-gateway`](../../crates/system/release-gateway/README.md) for what is
served and who sees what.

In a build with the `tor` feature, `"onion": true` beside `logs` also serves
them as a Tor onion service, and `listener` can then be left out. The address is
written to the log when the holder opens and stays the same across restarts; its
key is in `release-holder/<persona>/tor/`, readable by whoever can read that
folder. The first start takes a minute or so before Tor can reach it.

In a build with the `i2p` feature (`--features i2p`, or `--features i2p,tor` for
both), Djinn can receive releases, refresh from `i2p:` hints, serve Murm readers
and serve web pages over I2P without any relay or iroh endpoint:

```json
{
  "i2p": {
    "external_sam": null,
    "tunnel_length": 3,
    "tunnel_count": 2,
    "carry_traffic": false,
    "publish_address": false
  },
  "holder": {
    "iroh": false,
    "i2p": true,
    "logs": [{
      "log": "<64 hex digits>",
      "hints": []
    }],
    "web": {
      "i2p": true,
      "logs": ["<64 hex digits>"]
    }
  }
}
```

Turning on `"i2p": true` in `holder` leaves `"iroh": true` on by default unless
you set `"iroh": false` beside it. When both are on, a log that came over I2P
alone stays off iroh: Djinn neither announces it nor looks for it there, and
anyone who asks for it over iroh is told that it is not held. That covers reads,
pages, pushes and acknowledgements. To have a log on both, add an iroh hint
(`peer:` or `noise+tcp://`) to its entry. Holding the same log on both still lets
an observer match the two identities, so set `"iroh": false` (I2P only, as shown
above) when hiding that link matters.

Djinn records which logs came over iroh in `release-holder/<persona>/iroh-logs.json`,
whichever carriers are on. Logs held from before that record existed count as iroh
logs, unless the holder already had an I2P receiving key. If the record cannot be
read or written, `holder_note` in `--resident-status` says so, and a log without an
iroh hint may then stay off iroh. A holder with `i2p` off announces every listed
log over iroh, including those that came over I2P earlier.

Each I2P holder that a hint names has its own wait after a failure, from 15 seconds
up to `refresh_minutes`, so one that is gone does not hold up the others. `i2p:`
hints in `logs` are followed
only when `"i2p": true` is turned on for the holder; when `i2p` is off, `i2p:`
hints are skipped, noted once in `--resident-status` (`holder_note`), and open
zero I2P routers.

The `i2p` block at the top level is optional and configures the single I2P
router shared across Djinn. By default it runs an embedded Emissary router with
transit traffic (`carry_traffic`) and router-address publishing
(`publish_address`) both off, and restarts it with increasing backoff if it
stops (resetting the wait after ten minutes of healthy running). Setting
`external_sam` to a loopback SAMv3 bridge such as `"127.0.0.1:7656"` uses an
external router such as `i2pd` instead. When I2P is slow or down, I2P serving
waits while refresh and publishing move on to any non-I2P work, reporting
`"waiting for I2P"` and router or destination reachability in
`--resident-status` (`i2p`) without falling back to a direct route or to iroh.

The vault creates and signs with unassociated keys, yet never hands out their
secret bytes, and I2P needs secret material to build a destination. The holder
therefore keeps two separate unassociated keys in
`release-holder/<persona>/i2p/`: one for receiving and serving release logs
(`mi2p1.` ticket) and a second for web pages (`.b32.i2p` address). Each file
stores the key that opens its seal beside the sealed keypair, so the only
protection at rest is the `release-holder/<persona>/i2p/` folder's and files'
owner-only access (checked by Unix file mode and Windows access list), readable
by whoever can read that folder. Neither key is derived from or shared with any
persona, device, Tor or iroh key, and both destinations stay the same across
restarts.

What I2P does not hide:

- Your local network and ISP can see that this computer uses I2P and how much
  traffic it sends.
- On its first start with an empty router store, the embedded router fetches a
  signed list of routers over HTTPS from public reseed servers.
- When held pages go online and offline can hint at whose computer is serving
  them.

## Releasing the published site

With a `releases` entry, every site the resident publishes also becomes a signed
release, sent to the holders you name:

```json
{
  "releases": { "holders": ["<an iroh or mi2p1. holder ticket>"], "relay_only": true }
}
```

`holders` accepts `mi2p1.` I2P tickets beside iroh tickets. When every listed
holder is an `mi2p1.` ticket (in a build with the `i2p` feature), the release
lane opens zero iroh endpoints and needs zero entries in `coop_relay_urls`; it
pushes and requests receipts over Djinn's shared I2P router under a fresh
unassociated identity, and waits if tunnels are still building. For each I2P
holder, the hint written into the signed edition is `i2p:<ticket>`. That hint is
part of the signed edition history, so it is public and permanent.

The log's key is made and kept by the vault and links to no persona. The first
release makes it; the site's status card then shows the log, which each holder
has to list before it will take anything. The card says `replication pending`
until every holder has confirmed it keeps both the release and its pages. The
resident tries each holder again on its own schedule, from every 15 seconds up
to every hour, and asks again after a restart. With the vault locked the site still opens, and its release
waits.

`relay_only` is on by default; iroh holders then require a relay in
`coop_relay_urls` so holders never learn this device's address, while `mi2p1.`
holders already hide addresses over I2P without a relay. Stopping or removing
the site does not withdraw a release that holders already have.

## Reading Micron pages in the browser

With the IP address and port of a Reticulum TCP interface in
`reticulum_address`, the extension can read NomadNet pages through Djinn, such as
`<32 hexadecimal characters>:/page/index.mu`. There is no default, and without one
these pages are refused. Djinn makes a new Reticulum identity for each read. It
reads the setting when it starts.

```json
{ "reticulum_address": "127.0.0.1:4242" }
```

## Reading Gemini pages for friends

A friend whose browser has no Djinn can read Gemini pages through this one. In
the Mere window, open **Reading for friends**, turn it on, and answer the
request file the friend sends with a permission file. It is a Dramatis
certificate for one action, `fetch` on `/gemini`, held by that browser's key and
good on this computer until its end date. Withdrawing it there stops the next
read. This computer sees which pages are read, and the sites see its address.

Browsers reach Djinn only through a relay, so at least one is needed in
`coop_relay_urls`. This lane opens no direct connection. The limits are the
owner's, and these are the defaults:

```json
{
  "coop_relay_urls": ["https://relay.example/"],
  "friend_reading": { "pages_per_minute": 30, "at_once": 4, "days": 30 }
}
```

`pages_per_minute` is for each friend. `at_once` is for all of them together, at
most 6, which leaves places free for the owner's own reads.

## App-owned projections

An external application can offer a projection through the existing application
door. Its provider permission and its viewers are explicit owner settings, loaded
on resident restart. For example, add this entry to the profile's owner settings:

```json
{
  "projection_providers": [{
    "provider": "knot-editor",
    "route": "documents",
    "viewers": ["turnstone"],
    "max_sessions": 4,
    "timeout_ms": 5000
  }]
}
```

Merge the entry into the existing document. An empty list permits no providers.
A provider permission grants no custody privileges. Existing explicit route
denials still apply to providers and viewers. App labels identify policy entries;
they are self-declared within the local same-user transport boundary.

With the matching Knot build, run `knot_endpoint projection-provider /path/to/documents documents`.
This requires its `peers,projection-provider` features. The directory belongs to
the application; Djinn neither opens it nor creates a Knot-specific registration.
Clients use the existing projection door client with route `documents`.
Knot's provider is read-only and opens a separate endpoint instance for each
viewer. Its existing stdio modes and Djinn's embedded Knot service remain separate
compositions.

Offers disappear when their provider disconnects, withdraws, violates the
protocol, exceeds its work deadline, or loses permission. The host cancels their
live sessions and rejects late results. An operation already executing inside
an application cannot be rolled back. In-process hosts can replace permissions
through `AppEndpointCatalog::set_provider_permissions`; replacement withdraws
existing offers before their providers register again. Ordinary viewer route
grant or denial updates retain their existing next-connection semantics; replacing
provider permissions cancels the active offered sessions. Settings edits take
effect on restart.

Each permission allows 1–64 simultaneous sessions and a work deadline greater
than zero and at most 300 seconds. The host caps all offered sessions together at
64. Bounded provider work runs outside Tokio runtime workers; each provider
processes one work item at a time. Native frames retain the existing 1 MiB bound
and native-endian length prefix. `projection-offer` exposes portable DTOs;
`projection-provider` adds the native runner without enabling custody.

The independent `djinn` crate in Armillary owns the application door, selected
clients and resident service/task lifetime. This package supplies concrete
Mere services, product policy and protected custody authority. See the
[ownership receipt](../../design_docs/mere_docs/testing/receipts/2026-10-30_djinn_ownership.md).

## Common graph and additional Meres

After association the default home is personal. Each domain keeps its
original partition UUID, route and storage layout. Choosing another home
creates a distinct partition with its own journal, validator and policy.
An app without a persona still follows its own local startup and pairing
workflow; opening a catalog never folds or relocates existing work.

Host startup must await `MereRoutes::load_access` outside
`AppEndpointCatalog::update`, then serve the records in the refreshed catalog.
Registering the reservoir loads permissions only. The private sync services
register their own routes and must be able to acquire the catalog lock.
Shut them down with `MereRoutes::close_domains` before closing the transport.

### Choose a home

An admitted application can connect `resident_reservoir::client::Client`
using its existing declaration. `choices` lists permitted (UUID, name)
pairs. `create_local` takes only a name. It returns the owner-issued UUID
correlated to the request on this connection. Names can repeat. If the
answer is lost, reload the choices instead of repeating the creation.
`DomainClient::open_in` and `domain_store::Attached::open_in` take the
persona and chosen home. Use `DomainClient::route_in` to check a specific
declaration. A legacy `mere/<domain>` permission does not include
`mere/<domain>/<partition UUID>`. An old resident that refuses
`mere.reservoir.ensure-in` must not trigger an open in the default.

### Read and link

`Client::read` returns a selection from `mere.common-graph/v1/<home UUID>`.
The report identifies each disclosed owner's history as on this device,
active in the personal mesh, or unavailable. Active means a history route
is running here, not that every peer has caught up. Coverage can be
incomplete even when other records can still be edited. A locked vault,
an absent validator and an owner-only log do not turn into empty graphs.

Only use a reference from a current owner disclosure. Each reference
identifies a partition, session and typed surface or resource. The resident
reads labels from the permitted owners. It stores the relation with the
source, separately from those labels. A link to a separately accessible
Mere can show that one target; a hidden target has no address, label or
link handle. A hidden source produces no row. `Client::submit` consumes a
selection and a `common::Change`, validates the observed view and resolves
both endpoints again. Refresh after a stale result. Never retry a write
whose confirmation was lost.

### Owner settings

With the resident closed, use the normal Djinn profile and custody options.
These commands take exclusive custody of the same catalog as Djinn:

```text
djinn --meres
djinn --create-mere "Practice" --mere-apps woodshed,hocket
djinn --set-mere <home-uuid> --mere-apps owner
djinn --set-mere <home-uuid> --replicate-mere
```

`--mere-apps` accepts `default` (ordinary admitted access), `owner`
(owner only), or a comma-separated app list. A narrower per-device
denial still applies. Review the paired device list with `--meres` before
enabling replication. New additional homes start on this device. The
personal lane exchanges catalog entries, owner access decisions and the
source ledger. It never carries domain bodies. Eligible histories use
their own existing validators and sealed topics; other records stay in
place. The settings command records the preference, it does not certify
a transfer. On restart check actual coverage in the graph.

If two devices changed access independently, `--meres` shows the choices
and conflict ID. Only the intersection applies. To reconcile, use
`--set-mere <home-uuid> --mere-apps <choice> --resolve-access <conflict-id>`.
A stale conflict ID cannot override a later choice.
