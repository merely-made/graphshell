# Browser authoring

This is the browser-engine route of [guest-runtime D12](../../../../../design_docs/graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md)
for [common-authoring D2, D6–D11](../../../../../design_docs/graphshell_docs/implementation_strategy/2026-12-29_common_authoring_plan.md).
It uses the same [five single-role components and one joint component](../tools/README.md)
as the native host. The browser can review proposals and apply selected
batches to page-local drafts. Editing an external document requires its
owner's authorization, semantic validation and commit.

## Build and run

Use a recent Node (24 works), installed Chromium and the two guest builds in
[tools](../tools/README.md). From this folder:

```powershell
$env:CARGO_TARGET_DIR = 'C:/t/cargo-targets/graphshell'
$env:CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe'
$env:AUTHORING_OUTPUT = "$HOME/Code/testing/graphshell/persona-authoring-20261231/web"
npm install --ignore-scripts --no-package-lock --no-audit --no-fund
node build.mjs
node qualify.mjs
```

For the optimized guest builds use `node build.mjs --release` and
`node qualify.mjs --release`. Only the generated `dist/` folder is needed
at runtime. Serve it from its own HTTPS or loopback directory, for example
`python -m http.server 8080 --bind 127.0.0.1 --directory dist`. Serve
`.mjs` as JavaScript. Apply the execution and translation worker CSP
headers in [qualify.mjs](qualify.mjs) in deployment. Only the execution
worker needs blob script imports, for the verified generated binding. Neither
worker needs permission to launch nested workers.

A first visit installs one content-checked service worker cache for the
application, translator, license, and prebuilt catalog. Wait for **Available
offline**. Only then is offline reload supported. At quota failure the page
reports unavailable offline storage. Raw file imports run in a separate
translator worker using the local Bytecode Alliance component bindgen. The
reviewer holds imports and supplied material in the current page only. It
does not save user files in the service worker cache. Updating the trusted
build replaces cached assets after older clients finish.

## Embedding

Import `BrowserAuthoring` from the deployed `authoring.mjs`. One instance
admits one active request at a time. The calling application owns the mapping
from role to trusted provider and the lifetime of the tool handle.

- `await host.importComponent(role, file, { expectedDigest, signal })`
  accepts a Wasm component, not a core module or JavaScript. The optional
  expected digest is the owner's lowercase SHA-256 hex string. Check the
  returned handle's digest before granting a new installation access.
- `await host.admitPrebuilt(entry, bytes)` takes a trusted catalog entry
  with `role`, `componentDigest` and `bundleDigest`. The latter covers the
  entire generated package, including binding code and translator version.
  The expectation must come from the application's trusted release, never
  from a user-supplied package. Accept raw components, not prebuilt JavaScript,
  through the file chooser.
- `await host.propose(handle, grant, { authorize, signal })` invokes the
  synchronous owner callback `authorize(handle, stage)` before disclosure
  and before returning the result for review. Capture target identity,
  live permission and revision in that closure and return true only if
  still current. `host.revoke(handle)` invalidates outstanding results;
  aborting the signal immediately terminates a worker. Owner code must
  check again at application time. An empty list is a no-op.
- The browser returns a checked list of local WIT operations. It does not
  turn a successful proposal into an application or durability receipt.

| Role | Host grant |
| --- | --- |
| `text` | `{windows: string[]}`; half-open UTF-8 offsets. |
| `bytes` | `{windows: Uint8Array[]}`; arbitrary bytes. |
| `tree` | `{nodes: [{value, parent?}, ...]}`; one subtree, parents before children. |
| `statements` | `{terms, quads, graphs?}`; terms and quads use WIT slots. Only explicitly listed graph slots permit creation or deletion. |
| `arrangement` | `{ticks, spans: [{startTick, endTick}, ...]}`; relative to the host's private origin. |

WIT u64 fields are JS bigint. Term variants use `{tag, val}`; blank has
no value. The guest gets an invocation number and the WIT arguments
alone. Extra host fields are discarded. The owner supplies disjoint windows
and retains original byte offsets, RDF identities, node IDs and musical
coordinates. It checks record ownership and all domain-specific constraints.

## Review related edits

Open `joint.html` to compare and edit several browser drafts. A local
`joint-tool` component or the built-in joint tool may see the combination
only after **Allow once**. The prompt shows the command, component digest,
every input, its read/write scope and the offered or required result ports.
Keep unrelated material in separate runs. **Offer updated revision** and
**Require earlier revision** link changes by a private draft revision; a
later check must still find that exact revision. The review shows both
versions and dependency edges. A dependent change will not implicitly
select another edit. Drafts and outcomes last until the page is closed
or reloaded. This page does not save to a file, graph or project.

For an embedding with live owners:

1. Admit role `joint` via either import route. Its
   [0.2.0 world](../../../../../crates/graphshell-endpoint/joint-authoring-wit/world.wit)
   is distinct from the five 0.1.0 roles. Pass the returned handle to
   `await host.proposeJoint(handle, targets, {authorize, consent, signal})`.
   `authorize(handle, stage)` must synchronously confirm the current tool and
   grant. `consent({handle, command, targets})` receives copies of the exact
   views and named ports. Ask the user each invocation and return true only
   if accepted. Single-role grants cannot replace this decision.
2. Each target supplies `{key, name, role, writable, snapshot, inputs, outputs,
   check, submit, resolve}`. Supply one canonical owner key per distinct
   resource, a distinct display name, and the snapshot shape above. For
   joint statements, `quads` only authorize withdrawals. Use `assertions`
   for writable new quads and separate graph-slot lists `creates` and
   `drops` instead of the single-role `graphs`. The component receives
   just terms and selected quads. Ports
   are lists of `{name, kind}`, with portable type identifiers as kinds. The
   component only sees positions, typed views, writability and kind strings.
   Each consumer input binds exactly once to a matching output from an
   explicit prerequisite. Receipt values never return to the component.
3. `check({slot, stage, operations?, bindings?, inputs?})` must verify live
   authority and revision at `before-consent`, `before-disclosure` and
   `before-review`. Return true or refuse. For each selected group also
   validate its whole batch at `preflight` (bindings known, inputs unresolved)
   and `before-submit` (with resolved `{input, kind, value}` entries). A
   refusal may return `{state: 'stale', detail}`.
4. Present `review.groups` together, then `await review.submit(selectedSlots)`
   once or `review.cancel()`. The host preflights **all** accepted batches
   before writing. Each owner's `submit(call)` receives the same shape as its
   last check with stage `submit`. Check and commit atomically at the owner.
   Return `{state, detail?, receipt?}`; only `applied` or `durable` permits
   another write. For required outputs the producer must also confirm its
   fresh receipt in `resolve({output, kind, receipt})`, returning a
   structured-cloneable `{kind, value}` of the exact declared kind. Missing
   evidence marks `missingResult` on the confirmed write and stops immediately.
5. Show all outcomes, including `declined` or `unattempted`, and distinguish
   `submitted`, `accepted`, `partial`, `stale`, `refused` and `unconfirmed`.
   An owner exception during submission leaves completion unconfirmed.
   Do not retry or imply rollback across owners.

## Limits and verification

Pass per-host overrides to `new BrowserAuthoring({...})`. The exported
`defaults` cover component and generated bytes, time, linear memory,
table entries, slots, read/write bytes and operation count. Joint runs
share budgets across all grants and groups, with defaults of 64 targets
and 4,096 total prerequisite and binding edges. A separate
worker per call limits lifetime and allows cancellation. The runtime
constrains memory32 and basic reference tables before instantiation and
charges repeated instances. It refuses unsupported memory/table shapes.
Worker wall-clock and linear-memory bounds are not a per-process JS heap
or native compiler memory guarantee. Trusted translator assets must be
deployed together. The execution worker supplies only restricted WASI
imports; guest calls do not receive files, environment data, clocks,
network or command execution.

The Chromium gate reloads offline, compares local and prebuilt byte
digests and typed outputs for all five roles, tests the actual file picker,
and refuses altered bundles, invalid input, unauthorized or stale replies,
out-of-grant edits, cancellation, budget exhaustion, and excess memory
growth. It requires a subsequent worker to succeed. The joint gate also
checks denied reads before worker dispatch, independent and dependent
selection, preflight, revocation, binding uniqueness and types, stale and
missing proof, partial writes and lost replies. It drives consent, review
and draft application offline. Set `AUTHORING_OUTPUT` to a fresh directory
for a compact browser report and screenshots outside the checkout.
