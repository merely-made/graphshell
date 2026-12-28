# Long runs: the heavy tests, what a lane spends, Linux runs over SSH, and the installed resident kept current

**Status:** 2026-12-04: L1 to L4 and the Burn pre.3 move (D29) landed. L5's update route is withdrawn (D90): the upgrade crate, its release scripts and the Luggage dependency are deleted from Graphshell, and its rulings are history. L6 is next. Forks ruled D1 to D91.

**For:** the long background work of the engine-split lanes stops costing what it costs today. Single-host tests stop
tripping the Windows firewall; main's red tests go green so a lane needs no baseline run; a lane's build spends less
disk and time; Linux runs go to a Linux host over SSH; and the resident installed on Windows, macOS and Linux is kept
current through a real update route, so app and LAN runs use a binary at a fixed path with one firewall rule.

Mark, 2026-11-28: "is it necessary to trip the windows firewall with every build or whatever? seems like that puts a
real cramp on things happening quickly ... maybe I should just build the relevant apps on linux hosts via ssh, so
mere_resident or carriage_commissioning can run unencumbered, or install it on the windows host and update it in a
realistic way (which would be dogfooding the update process and should be done across all three hosts anyway)".

**Not here** (each stays where it is and is cited, not copied):
- the remote runner itself and the harness walls: `2026-10-28_djinn_test_harness_plan.md` H5, ruling 4 ("bundle,
  separate worktree, run, fetch the record"). L4 below is its first real use;
- Djinn updating itself through the platform launcher, the policy grammar and staged offers:
  `2026-10-28_family_update_resident_plan.md` phases A to D. L5 below does not wait for them (D3);
- a resident on every machine, pairing and the fleet roster: `2026-10-28_device_pairing_plan.md` D2;
- the custodian's installers and macOS signing (its Luggage SSH update route is withdrawn with this one, D90):
  `dramatis/design_docs/2026-11-05_fleet_custody_rollout_plan.md` and `dramatis/crates/djinn-custodian/README.md`;
- removing the 1,650 stale firewall rules: `Code/testing/firewall/remove_stale_build_rules.ps1`, Mark's to run elevated;
- Knot's and Turnstone's 22 wide-bind call sites: a note to each once Murm's main carries the setting (D5 (11)).

## Constraints

- **Loopback bind (D1).** Single-host tests and fixtures bind 127.0.0.1/::1; real runs keep the wildcard default;
  LAN tests bind wide and run on a Linux host or an installed build.
- **Builds** (`~/.claude/CLAUDE.md`, memories `feedback_frugal_builds`, `feedback_cleanup_after_phase`): one build
  directory per worktree, never shared (F183); debug info off; check before test; at most three cargo builds at once,
  `-j 4`; C: stays at or above 500 GB free; a lane's worktree, branch and build directory go when it lands.
- **No locks** (`Code/CLAUDE.md`, D139): nothing tracked, nothing `--locked`, family rows `{ git, branch = "main" }`.
- **Hooks**: `.pre-commit-config.yaml` is written by `house hooks` and never hand-edited; no hook is skipped.
- **Remote sync is already ruled** (harness ruling 4): bundle, separate worktree, run, fetch the record.
- **Update invariants** (family update plan, Constraints): manifest and artifact verified before staging; `Applied`
  means the new binary reported its version; no general elevated update service.

## Phases

### L1. Main's seven red resident tests go green
Four of the seven are one defect: `tests/personal_facts.rs:49-52` and `tests/saved_views.rs:104-107` name their app
door `/tmp/<x>.sock` on every platform, and on Windows that string goes verbatim to `create_pipe_instance`
(`armillary/crates/djinn/src/door/local_endpoint.rs:62-66`), which refuses it with os error 123. Their siblings
already carry the Windows arm (`tests/embedded_reservoir_two_process.rs:55-60`). The other three
(`inference_route.rs:220` twice, `inference_automatic.rs:385`) never print os error 123: the client cannot open the
door, and the server's result is thrown away (`let _ = serve_app_broker(..)`, `inference_route.rs:201`,
`inference_automatic.rs:370`), so the cause is not in any log.
- Done when: `personal_facts` and `saved_views` pass on O-PC with a pipe name on Windows and their socket path
  elsewhere; the three inference tests report the server's error when the door does not open, the cause is in
  Findings with its file and line, and they pass or are refused by name with a reason; `cargo test --all-features -p mere-resident`
  at main reports 0 failed on O-PC (five of the seven compile only with features, D6); the resident's door sends its
  typed refusal (D6).
- Needs: nothing. Rulings: D5 (2), lands before L2; D6 to D10.

### L2. Single-host tests bind loopback (the ruled fix)
Murm first: the builder setting, passed to the fork's existing `.config(IrohConfig)`
(`crates/p2mere/p2panda-net/src/iroh_endpoint/config.rs:7-43`, `builder.rs:99`; the fork needs no change for the
bind, and gains a portmapper switch, D13), wildcard
by default with a test that pins the default. Then Graphshell: every single-host test and fixture selects loopback,
which includes the three places `mere-resident` builds a transport inside a host
(`src/sync/carriage_host.rs:169-174`, `src/sync/personal_sync_host.rs:279`, `src/resident_projection.rs:129`), since
the tests Mark named reach the transport through those hosts and not through the builder.
- Done when: on O-PC, a full `cargo test --workspace` in Murm and `cargo test -p mere-resident` in Graphshell add
  zero Windows firewall rules, counted before and after with `Get-NetFirewallApplicationFilter` (paths and firewall
  events 2097/2099 beside the count), and in the same run a control test that binds wide adds at least one (the
  positive control); a socket sampler over the test processes finds no non-loopback socket, and a held wide UDP bind
  in the same run shows in it (D11); a test pins the wildcard default for real
  runs; each test that keeps a wide bind or mDNS says so by name and carries its home (Linux host or installed
  build); Graphshell resolves the Murm commit from `branch = "main"` with no pin.
- Needs: L1. Rulings: D1; D5 (3), (4), (11); D11 to D18; D20; D21.

### L3. A lane's build spends less
- The hooked commit builds in the worktree's one build directory, not a third one (`l7f-gs-hooks` beside
  `l7f-graphshell`), and the lane's disk watchdog stops its own process tree, not every `cargo.exe`, `clippy-driver.exe`
  and `rustc.exe` on the machine as `l7f/gs_commit.sh` did. L2's brief already did both from a session scratchpad;
  `house watch` carries them from here (D22).
- One ordinary resident build is run with `--timings`, and the test executables under
  `b/debug/build/mere-resident/*/out/` are sized, so D5 (6)'s second step is decided with measurements.
- The 15 `[[bin]]` targets with no tests stop producing a test executable each (`test = false`, D5 (6)).
- `house` prunes cargo's git checkouts older than 48 hours, keeping the three newest per repository, at most once a
  day, from the post-commit `house resolved record` (D19, D23). The same hook keeps a shared build folder under its
  size limits (D91).
- Baselines stop once main is green (D5 (5)). T-PC's standing build directory moved to L4 (D24).
- Done when: a lane's hooked commit under `house watch` leaves no second build directory; the watchdog control (a dummy
  cargo in another directory survives a triggered kill) passes; Findings carries the per-crate compile times and the
  executable sizes; D5 (5) and (6) are carried out and the next lane's summary shows the difference in seconds and GB.
- Needs: L1 (a green main). Rulings: D5 (5), (6), (8); D19; D22 to D28; D91.

### L4. Linux runs on a Linux host
The harness plan's H5 runner, used for real: a bundle per changed repository to T-PC, a worktree there with its own
build directory, the run, and the record fetched back. Multi-repo lanes carry their path patches as a generated
`.cargo/config.toml` in the remote worktree root, as `C:/t/<lane>/.cargo/config.toml` does locally. The standing
T-PC worktree and build directory (D5 (7)) is set up here, by its first user (D24).
- Done when: Murm's workspace suite and the three mDNS tests run on T-PC from a bundle of an unpushed branch and the
  fetched record names the commit, the dirty count and the counts; the same Murm suite on O-PC and T-PC agree test
  for test; the cold and warm wall time and the build directory size on T-PC are in Findings; nothing on T-PC's
  installed resident (`djinn.service`) moved during the run, checked by its PID and start time before and after.
- Needs: L2 for the mDNS tests' home. Rulings: D2; D5 (7), (8); D24; D31 to D33.

### L5. The installed resident is kept current on three hosts (withdrawn, D90)
Withdrawn 2026-12-04. What was built for it (the `djinn-resident-upgrade` crate, the release scripts under
`host/ports/mere-resident/release/`, the Luggage dependency) is deleted at df4c9427 and stays in history under the
tag `save-2026-12-04`. The goal stands: an installed resident at a fixed path on each host, kept current. How it is
kept current is not designed here. It follows an established tool used as intended, with at most a thin adapter
of ours, and gets its own assessment (Open questions).
- Still wanted from the old done-condition and not tied to the route: the resident reports its version and commit
  over `--resident-status` (built, D41); one firewall rule for the installed path on O-PC; a two-host LAN run with
  the installed binaries and no prompt (D54 to D57, D60).
- Rulings: D90. D3, D4, D34 to D40, D42 to D53, D59, D73 and D76 are history.

### L6. Old-state code goes
Code whose only work is to carry forward state an older build wrote leaves Graphshell, Knot, Mere, Turnstone and
Dramatis (D70, D74). It runs after L5's repairs and before its LAN probe and macOS leg.
- Done when: each piece found is listed with what it reads, what still calls it and which reachable host still holds
  such state; Mark has ruled on any that still has a holder, or that touches custody or signed records; the rest is gone
  from all five mains with their suites passing; and a file in an old form is refused with an error that names it, never
  read as empty or rewritten.
- Needs: L5's repairs. Rulings: D70, D74, D76 to D89.

## Decisions

- **D1. Single-host tests bind loopback; real runs keep the wildcard (Mark, 2026-11-28):** Windows asks once per new
  executable path that listens on TCP off loopback or whose socket hears the LAN (D12), and a test executable gets a new hashed path every build: 1,206 rules for
  `deps\*-<hash>.exe` had piled up. Murm's transport builds p2panda-net's endpoint with no `.config(IrohConfig)`
  (`murm/crates/transport/src/p2panda_transport.rs:771-784`), whose default bind is `UNSPECIFIED`
  (`crates/p2mere/p2panda-net/src/iroh_endpoint/config.rs:36-38`). "Loopback bind for tests (Recommended)": Murm's
  builder gains a bind-IP setting, single-host tests and fixtures bind 127.0.0.1 and ::1, real runs keep the wildcard
  default, and LAN tests bind wide and run on a Linux host or an installed build; it lands after L7 lane 2 ("After
  lane 2 lands (Recommended)"). Against moving the network tests to Linux alone, which keeps the cause in the code,
  and against silencing the firewall's notice, which makes Windows LAN tests fail silently. Outcome: *New.*

  Links: plans long-runs L2 · summary Single-host tests bind loopback, so Windows never prompts for them; real runs keep the wildcard.

- **D2. The Linux host takes work additively (Mark, 2026-11-28):** L7 lane 2 spent 9,317 s of cargo time, 56% of it on
  Graphshell, and one Graphshell tree is 17 GB, which O-PC's 516 GB free cannot hold above its 500 GB floor. T-PC has 8
  threads, 14 GB, 410 GB free and cargo 1.99.1; Graphshell's host has 211 `cfg(windows)` lines. "Additive
  (Recommended)": Murm's suite, the mDNS and LAN tests and a Graphshell Linux cross-check go to T-PC, O-PC keeps the
  full Graphshell suite, and T-PC's measured cost comes back before anything more moves. Against T-PC as the lane's
  gate, which finds a Windows-only regression at the end, and against no remote runs. Outcome: *New.*

  Links: plans long-runs L4 · summary The Linux host adds runs; no Windows coverage leaves O-PC.

- **D3. The resident updates over Luggage's SSH route now (Mark, 2026-11-28):** the custodian already updates over
  Luggage's operator-pushed SSH route (`eidetic/crates/luggage`, `luggage-ssh-publish`, `luggage-ssh-update`) with
  Dramatis's per-platform adapters; the resident has no adapter, and `install-linux.sh:27-29` refuses an active
  resident. "Luggage SSH route now (Recommended)": the resident gets an upgrade adapter per platform, O-PC receives
  through the same receiver run locally, and the family update plan's self-update phase D stays later. Against
  re-running the installer, which exercises install and not update, and against waiting for phase D. Outcome: *New.*

  Links: plans long-runs L5 · summary The installed resident goes N to N+1 over Luggage's existing SSH route.

- **D4. Mark triggers each dogfood push, signed with a development key (Mark, 2026-11-28):** the fleet publisher key and
  its DPAPI-protected passphrase sit in O-PC's profile, and the family update plan holds release keys as offline
  product keys. "You trigger, dev key (Recommended)": the lane prepares the signed bundle and the one command, Mark
  runs it, and a separate development publisher key, enrolled only in a development policy on his machines, signs it.
  Against the fleet key signing development builds, and against a lane pushing to hosts on landing. Outcome: *New.*

  Links: draws on long-runs D3 · plans long-runs L5 · summary Dogfood releases are Mark's to push and carry a development key, never the fleet key.

- **D5. The rest of the plan's forks take the recommendations (Mark, 2026-11-28):** "Take all (Recommended)", under
  his "accept the recommendations unless there are significant forks". (1) The plan lives here, citing the harness,
  family update, pairing and Dramatis fleet plans, with a cross-reference line in each; Murm has no `design_docs/`.
  (2) L1 lands before L2, so L2 shows "no new failures" against a green main. (3) A test selects loopback through an
  explicit builder method and a field on each host's config, defaulting wide, about 91 one-line edits; against a
  feature-gated constructor and an environment variable that would make a real run's bind depend on its environment.
  (4) Host configs carry discovery beside bind; single-host tests turn mDNS off (`carriage_host.rs:171` turns it on
  unconditionally); the three deliberate mDNS tests (`p2panda_transport/tests.rs:207`, `:241`,
  `tests/seed_residue.rs:138`) run on Linux and are ignored on Windows by name. (5) Once main is green a lane compares
  against zero failures and runs a baseline only for a failure it did not expect (baselines were 4,353 s of 9,317 s).
  (6) The 15 `[[bin]]` targets with no tests take `test = false`; the 43 integration files are measured before anything
  folds them. (7) A standing lane worktree and build directory on T-PC is reused lane after lane (811 of 935 units are
  third-party and identical); O-PC stays fresh per lane. (8) A remote build is one of the agent's three tasks, one
  cargo build at a time on T-PC, not counted against O-PC's three. (9) A development build is `0.0.3-dev.<n>`, ordered
  by semver, nothing published. (10) O-PC carries one inbound allow rule for `%LOCALAPPDATA%\Djinn\bin\djinn.exe`,
  Private profile, which Mark creates once elevated and the installer prints. (11) Knot (10 sites) and Turnstone (12)
  get a one-line note once Murm's main carries the setting, not edits. (12) L5 runs on O-PC, Q-PC and T-PC, each
  building and installing its own. Outcome: applies D1, D2, D3.

  Links: draws on long-runs D1, long-runs D2, long-runs D3 · plans long-runs L1, long-runs L2, long-runs L3, long-runs L4, long-runs L5 · summary The plan's remaining forks were taken as recommended.

- **D6. The inference tests declare, and the resident's door says why it refused (Mark, 2026-11-28):** the
  inference tests' helper opens with a hello that declares nothing (`tests/common/inference_door.rs:50-57`), which
  Armillary has refused since a333f51 (2026-10-30, capability door D22/D24; `djinn/src/door/app_admission.rs:128-129`
  at ec1f543). The client sees only `Closed` because the resident's door returns the admission error with `?`
  (`src/door/app_broker.rs:320-356`) and logs it (`:271`), never calling djinn's `refuse()`
  (`djinn/src/door/server.rs:90`), which sends the typed frame D24 describes. "Declare + typed refusal
  (Recommended)": the helper declares exactly `INFERENCE_ASK_ROUTE`, as `tests/app_projection_offers.rs:84` does, and
  the door sends the refusal before the stream ends, so every refused client reads `Admission(..)`; the assertions that
  expected `Closed` name the refusal instead. Against the helper's declaration alone, which leaves the next missing
  declaration as silent as this one, and against capturing the server's log in tests, which explains a failure to the
  test and not to the client. The counted run is `--all-features`, the form main's seven came from. Outcome: *New.*

  Links: plans long-runs L1 · summary A refused app is told why; the inference tests declare their route.

- **D7. L1 fixes the staged-lease defect before it lands (Mark, 2026-11-29):** with D6 in, the counted
  `--all-features` run fell to one failure: `inference_automatic` gets through the door, and both staged workers then
  refuse their lease with `LeaseNotHeld` (distillery `crates/mesh/src/remote.rs:247` at d17c505), so the ask runs
  locally and the assertion at `tests/inference_automatic.rs:561` fails; 2 of 2 runs, about 85 s each, no record of
  it passing on Windows, hidden by the door refusal since about 2026-11-01. "Fix it in this lane": L1 widens to the
  defect, in distillery or mere-resident wherever the cause is, and L2 waits. Against ignoring it by name and
  assessing it apart, and against landing with one known failure. Outcome: *New.*

  Links: draws on long-runs D6 · plans long-runs L1 · summary L1 finds and fixes the staged-lease refusal before main goes green.

- **D8. Murm tags a fetched blob before the fetch, not after (Mark, 2026-11-29):** the staged-lease failure is a
  race in Murm. `fetch_from_named` (`murm/crates/transport/src/blobs.rs:769-778` at 3705ef3) fetches first and tags
  second, and the worker's store collects untagged bytes every second (distillery `resident.rs:86`; the test's 1 s at
  `tests/common/mod.rs:153`), so a fresh input can be collected in between; the tag then fails `NotFound`
  (`blobs.rs:627-630`), the stage fails on a missing blob, and `LeaseNotHeld` follows. 6 of 8 runs failed at 1 s, 4
  of 4 passed at an hour; production's 300 s makes it rarer, not absent. "Murm: tag before fetch (Recommended)": L1
  widens to Murm, `fetch_from_named` holds its tag across the fetch and drops it on failure, fixing every transport
  caller at once; distillery's `release_reason` (`mesh_host/inflight.rs:86-90`) matches through `Resource(..)`, so a
  missing input reads `InputUnavailable`. Against distillery tagging in its courier, which copies a transport concern
  into a consumer, and against a longer test interval, which hides the race. Outcome: refines D7.

  Links: draws on long-runs D7 · plans long-runs L1 · summary A fetched blob is tagged before the fetch, so collection cannot take it.

- **D9. The staged-inference test switches the idle rule off (Mark, 2026-11-29):** with D8 in, `inference_automatic`
  still failed 4 of 8: the workers hand leases back as `ForegroundActivity` (distillery `mesh/src/policy.rs:161-163`)
  because the shared posture `tests/common/mod.rs` `lending()` sets `min_idle_ms: 1`, and a sensed idle time beats a
  stated one (`src/conditions.rs:279-285`), which on an interactive Windows desktop reads 0 ms after any input in the
  tick. "Own posture, idle off (Recommended)": the test builds its own posture with `min_idle_ms: 0`, since it is about
  placement and recovery, and `lending()` keeps the rule other tests rely on (`tests/distillery_lane.rs:62-67`).
  Against letting stated conditions beat sensed ones in tests, which changes the resident's settings semantics, and
  against leaving it red whenever the machine is in use. Outcome: *New.*

  Links: draws on long-runs D8 · plans long-runs L1 · summary The staged-inference test does not depend on nobody touching the machine.

- **D10. Every fetch that tags afterwards holds its tag across the fetch (Mark, 2026-11-29):** Graphshell's personal
  sync host fetches and then leases on a collecting store (`ports/mere-resident/src/sync/personal_sync_host.rs:532`),
  the window D8 closed in Murm, and `ports/moot/examples/capsule-library.rs:474` also fetches untagged. "Fix in L1
  (Recommended)": both go through Murm's tagged fetch, one implementation, with a control on the sync host; other
  repositories' callers are listed, not edited. Against ledgering it for later. Outcome: applies D8.

  Links: draws on long-runs D8 · plans long-runs L1 · summary No family fetch leaves its bytes untagged on a collecting store.

- **D11. A counted L2 run shows both the firewall count and the sockets (Mark, 2026-11-29):** L2's probes showed the
  count cannot see the bind D1 is about: of the lane's probes, only a TCP listener (906 to 908, event 2097 by svchost
  at +0.18 s) and an mDNS socket drew a rule; wide UDP binds, sends and multicast joins drew none (906 to 906), and
  Murm's transport broken to bind wide drew none (902 to 902), since iroh's QUIC is UDP only. "Count + socket sampler
  (Recommended)": a counted run records zero new rules by count, paths and events 2097/2099, and zero non-loopback
  sockets from a 100 ms sampler over the test processes; the same run's positive controls are a TCP probe for the
  count and a held wide UDP bind for the sampler, and the report says the sampler can miss millisecond binds and shared
  ports. The code carries the rest: every test bind calls `.loopback()`, and a runtime test asserts the bound sockets.
  Against the count alone, which is blind to a wide iroh bind, and against WFP bind auditing (events 5158), a security
  setting only Mark can change. Outcome: refines D1.

  Links: draws on long-runs D1 · plans long-runs L2 · summary L2's zero is shown by the firewall count and by the sockets, each with its own control.

- **D12. D1 stands on corrected evidence (Mark, 2026-11-29):** a transport bound to loopback with mDNS `Active` drew a
  rule in about 2 s (900 to 902) while its own sockets were 127.0.0.1 and ::1, because the mDNS socket binds
  0.0.0.0:5353 and hears the LAN; a plain wide UDP bind stays silent until off-machine traffic reaches it. So the 1,206
  rules most likely came from `carriage_host.rs:171`'s unconditional mDNS and from TCP listeners, not from iroh's bind.
  "Record it, keep D1 (Recommended)": Findings and D1's evidence say so, and the ruling stays, since a wide QUIC socket
  draws a rule once a LAN packet reaches it; turning mDNS off in single-host tests (D5 (4)) carries the most weight.
  Against reopening D1. Outcome: applies D1.

  Links: draws on long-runs D1, long-runs D11 · plans long-runs L2 · summary What draws a Windows rule is a TCP listen or a socket that hears the LAN; loopback stays the fix.

- **D13. p2mere gains a portmapper switch, off for a loopback bind (Mark, 2026-11-29):** with Murm's bind setting in,
  `cargo test --workspace` passed 301, failed 0, added no firewall rule, and both controls fired, but the D11 sampler
  saw 47 wide IPv4 UDP sockets, one per endpoint: iroh's portmapper, on by default, searches for a UPnP gateway from
  0.0.0.0:0 (portmapper 0.20.2 `upnp.rs:75`, igd-next 0.18.0 `options.rs:54`); a probe showed one such socket with it
  on and none with it off. p2mere's actor builds the iroh endpoint and its `IrohConfig` has no switch. "p2mere gains a
  switch (Recommended)": `IrohConfig.portmapper: bool`, default true, applied as `PortmapperConfig::Disabled` when
  false; Murm sets it false for a loopback `BindIps`; p2mere goes to 0.12.2 on crates.io in lockstep (D16), published
  as its own step. Against the fork turning it off by itself whenever both binds are loopback, a rule Murm cannot see or override,
  and against recording the probes as the sampler's exception, which leaves macOS's SSDP dialog untested. Outcome:
  refines D1.

  Links: draws on long-runs D1, long-runs D11 · plans long-runs L2 · summary A loopback endpoint opens no wide socket, the portmapper's included.

- **D14. seed_residue skips only its mDNS shapes on Windows (Mark, 2026-11-29):** Murm's `tests/seed_residue.rs` runs
  nine shapes without the test harness, three of them with mDNS. "Skip the three mDNS shapes (Recommended)": those
  three skip on Windows by name and print that they run on the Linux host; the other six run on Windows on loopback,
  keeping Windows allocator coverage. Against skipping the whole binary on Windows. Outcome: applies D5 (4).

  Links: draws on long-runs D5 · plans long-runs L2 · summary Windows keeps six of seed_residue's nine shapes.

- **D15. Murm's bind setting lands before the portmapper switch (Mark, 2026-11-29):** "Commit now, portmapper after
  (Recommended)": Murm's bind setting lands on main green, Graphshell's half of L2 starts against it, and Murm's
  portmapper commit follows p2mere-net 0.12.2. Against holding Murm until the release. Outcome: *New.*

  Links: draws on long-runs D13 · plans long-runs L2 · summary Murm's bind lands first; the portmapper follows its release.

- **D16. p2mere releases in lockstep (Mark, 2026-11-29):** p2mere's `RELEASE.md` says "one version per release for
  all crates", and 0.12.1 (987f7e2a) moved all eleven `p2mere-*` packages together, while D13 named p2mere-net alone.
  "All eleven to 0.12.2 (Recommended)": every package and workspace row goes to 0.12.2, and the changelog says the ten
  others carry no change. Against p2mere-net alone, which breaks the repository's release rule. Outcome: refines D13.

  Links: draws on long-runs D13 · plans long-runs L2 · summary p2mere's portmapper release moves all eleven packages to 0.12.2.

- **D17. L2 widens to distillery's resident bind (Mark, 2026-11-29):** Graphshell's counted run against Murm
  b614121 passed 427, failed 0, ignored 25, and added no firewall rule, but the D11 sampler saw 40 wide UDP sockets
  (26 IPv4, 14 IPv6) from six test executables (`distillery_chronicle_route`, `distillery_lane`, `distillery_trainer`,
  `distillery_trainer_gpu`, `inference_automatic`, `inference_route`): `ResidentDistillery` calls distillery's
  `InstalledAuthority::bind_resident`, which binds Murm's transport with no bind setting (distillery
  `crates/distillery/src/installed.rs:331` at d916d6d). "Widen L2 to distillery (Recommended)": the settings
  `bind_resident` takes gain a bind field, defaulting to the wildcard; `ResidentDistillery` passes loopback in tests
  and the wildcard in real runs, and the sampler reads zero. Against recording the 40 as an exception and giving
  distillery its own pass later. Outcome: applies D1.

  Links: draws on long-runs D1, long-runs D11 · plans long-runs L2 · summary Distillery's resident bind takes the setting, so no single-host test binds wide.

- **D18. Graphshell's remaining wide binds take a bind parameter (Mark, 2026-11-29):** two binds no counted test
  reaches stay wide: `resident_projection::bind_dial_transport`, which has no callers, and graphshell-host's
  `coop::network::bind` / `bind_with_relays`, used in production by `resident_mere_coop.rs:115` and by two
  graphshell-host tests outside the counted run. "Both get a bind parameter (Recommended)": each takes `bind:
  BindIps`; production passes the wildcard, the two coop tests loopback. Against leaving both and listing them.
  Outcome: applies D5 (3).

  Links: draws on long-runs D5 · plans long-runs L2 · summary Every Graphshell transport bind names its addresses.

- **D19. Old git checkouts are pruned now and by `house` from here on (Mark, 2026-11-30):** C: fell from 548 to
  386 GB free during L2. A drive survey found `~/.cargo/git/checkouts` at 494 GB in 896 copies (genet 93 at 221 GB,
  murm 45 at 89, graphshell 215 at 63, mere 126 at 58), against 17 GB in `git/db`: with no locks (D139) every family
  commit a build resolves leaves a full checkout, and cargo's own collection waits months. 830 copies were last
  written over 48 hours before. "Keep the newest few per repo too": copies older than 48 hours were deleted except the
  three newest of each repository (691 copies); a build that names a deleted commit checks it out again from `git/db`.
  "house prunes checkouts (Recommended)": Eidetic's `house`, which every commit's hooks already run, prunes by the same
  rule at most once a day (L3). Against deleting every old copy, against a scheduled task on O-PC only, and against
  pruning by hand. Outcome: *New.*

  Links: plans long-runs L3 · summary Cargo's git checkouts stay pruned to two days and three per repository.

- **D20. L2 makes Turnstone's one-line distillery fix itself (Mark, 2026-11-30):** distillery's `ResidentSettings`
  gains a required `bind` (D17), and the type deliberately has no `Default`, so every literal names it. The one
  literal outside distillery and Graphshell is Turnstone's `src/distillery_installed_surface.rs:149`, behind its
  `inference` feature, which would fail on its next fresh resolve. "L2 adds Turnstone's one line (Recommended)": the
  lane adds `bind: BindIps::WILDCARD` there, checks it with the feature, and it lands right after distillery, so
  Turnstone is never red. Against a note to Turnstone's owner, as D5 (11) does for the wide-bind sites, which leaves
  its build red until someone applies it, and against a serde default on the field, which breaks the type's rule that
  every caller states its settings. Outcome: refines D5 (11): a dependency change that breaks a consumer's build gets
  the consumer's one-line fix in the same landing; a note covers only what still builds.

  Links: draws on long-runs D5, long-runs D17 · plans long-runs L2 · summary A change that breaks another repository's build lands with that repository's fix.

- **D21. The resident's bind reaches distillery through an explicit parameter (Mark, 2026-11-30):** no test calls
  `ResidentDistillery` directly; it is reached through `DjinnResident::open` and `open_deferred_inference`, called by
  two production binaries and 27 times in tests. "A bind parameter (Recommended)": both take `bind: BindIps`; the
  binaries pass the wildcard, the tests loopback; nothing persisted changes. Against a `#[serde(skip)]` field on
  `OwnerSettings` defaulting to the wildcard, a runtime knob on the owner's settings type that defaults silently.
  Outcome: applies D5 (3).

  Links: draws on long-runs D5, long-runs D17 · plans long-runs L2 · summary The resident's callers say where its distillery endpoint binds.

- **D22. `house watch` carries a lane's disk watchdog and build directory (Mark, 2026-11-30):** L2's brief ran the
  hooked commit in the worktree's one build directory and stopped only its own process tree by Windows PID, so L3's
  first two items already held in practice, but only from a session scratchpad, and its free-space read calls
  `powershell.exe`, which T-PC has no use for in L4. "`house watch` in Eidetic (Recommended)": a `house` subcommand
  runs a command with the worktree's one build directory set and a free-space floor, and stops only that command's
  process tree when the floor is crossed; it builds on Windows, macOS and Linux and is installed wherever `house` is.
  Against scripts in `Code/testing`, which no repository versions, and against pasting the scripts into each brief.
  Outcome: refines L3's first two items: the lane script becomes a `house` command.

  Links: plans long-runs L3, long-runs L4 · summary A lane's watchdog and build directory come from `house watch`.

- **D23. `house resolved record` runs the daily checkout prune (Mark, 2026-11-30):** 18 repositories carry a config
  written by `house hooks`, and `house hooks --check` fails a commit when one drifts. "Inside resolved record
  (Recommended)": the post-commit `house resolved record` prunes by D19's rule when its stamp is over 24 hours old,
  and `house checkouts prune` runs the same rule by hand; no repository's hook config changes. Against a new generated
  hook, which regenerates and commits all 18 configs. Outcome: applies D19.

  Links: draws on long-runs D19 · plans long-runs L3 · summary The post-commit hook already present prunes checkouts once a day.

- **D24. T-PC's standing worktree is set up in L4 (Mark, 2026-11-30):** nothing in L3 runs on T-PC, and L4's runner is
  the standing worktree's first user. "Move it to L4 (Recommended)". Against setting it up in L3, unused until L4.
  Outcome: refines D5 (7): the standing T-PC worktree and build directory is L4's.

  Links: draws on long-runs D5 · plans long-runs L3, long-runs L4 · summary T-PC's standing build directory arrives with its first user.

- **D25. On Windows, a dying `house watch` takes its build with it (Mark, 2026-11-30):** as first built, the command
  runs in a job object of its own, and if `house watch` itself is killed (a stopped task, a closed shell) the build
  runs on with no floor. "Kill-on-close on Windows (Recommended)": the job carries kill-on-job-close, so the watcher's
  death ends the whole tree; Unix keeps its own process group and SIGKILL, since Linux would need another mechanism
  and macOS has none. Against leaving the command running on every platform. Outcome: refines D22.

  Links: draws on long-runs D22 · plans long-runs L3 · summary No build outlives its watchdog on Windows.

- **D26. One windows-sys, by removing a dependency and patching dirs-sys, not by skips (Mark, 2026-11-30):**
  windows-sys 0.101.0 was published during L3, and dirs-sys 0.5.0, whose requirement is an uncapped `>= 0.59.0`,
  takes it on a fresh resolve while about twenty holders are on 0.61.2 at their latest releases (D137 has nothing to
  bump). The duplicate windows-sys and windows-link failed the bans hook for every commit to Graphshell and Eidetic.
  Mark first said "The skips should be in place now", then asked "Is there no way to eliminate the duplicate", and
  chose "Luggage drops dirs + dirs-sys patch (Recommended)": Luggage, Eidetic's one route to dirs (one
  `dirs::cache_dir` on the Linux AppImage path), reads `XDG_CACHE_HOME` or `HOME/.cache` itself; Graphshell, which
  reaches dirs-sys five ways (wasmtime's `directories`, catchment, djinn-testkit, pelt-desktop, rudof), takes the
  patch-only fork `mark-ik/dirs-sys-rs` branch `mark-ik/0.5` (85b9a33: crates.io 0.5.0 with `windows-sys >= 0.59.0,
  < 0.62`), retired when the holders take 0.101; the two stopgap skips another session landed meanwhile (5de10a4e)
  went with it (72d942aa). Against stopgap skips, and against the patch in Eidetic too.
  Outcome: applies the one-version rule: a patch gets to one version where a skip would only admit two.

  Links: plans long-runs L3 · summary A fresh windows-sys release is held to one version by a patch, not a skip.

- **D27. Graphshell patches cubecl-core until Burn releases on CubeCL pre.3 (Mark, 2026-11-30):** CubeCL published
  0.12.0-pre.3 during L3; Burn's 0.23.0-pre.2 crates require `cubecl = "=0.12.0-pre.2"`, but cubecl-core pre.2 asks for
  `cubecl-macros ^0.12.0-pre.2`, which resolves to pre.3, whose generated code names `side_effects::MemoryLocation`
  that cubecl-ir pre.2 lacks (E0433). No Burn pre.3 exists; Burn's git main takes CubeCL from git at a matching rev.
  Mark said "Check git", then chose "Patch cubecl-core, cap macros (Recommended)": cubecl-core pre.2 under
  `host/support/patches` beside cubek-matmul, identical to the release but for cubecl-macros bounded below pre.3,
  ledgered and retired when Burn releases on pre.3. cubecl-ir pre.2 carries the same caret row for
  cubecl-macros-internal, whose `cube_op` output failed the same way, so it is patched alike (Graphshell 72d942aa). Against taking Burn from git main in distillery and conatus,
  which brings unreleased Burn changes into two more repositories, and against waiting. Outcome: *New.*

  Links: plans long-runs L3 · summary A prerelease that breaks its own set is held to that set by a patch until its consumer moves.

- **D28. Thirty-three of mere-resident's integration files fold into one harness (Mark, 2026-11-30):** measured
  for D5 (6)'s second step on a clean `--all-features --no-run --timings` build after `test = false` (Graphshell
  46b235db): the 43 integration files link the resident once each, 3.21 GB of the 3.41 GB of test executables and
  851 to 872 s of 4,123 s summed unit time, on every clean lane build. Ten re-launch their own executable as a child
  (`current_exe` or `CARGO_BIN_EXE`); 33 run in one process. "Fold the 33, measure (Recommended)": the 33 become
  modules of one `tests/all/main.rs`, the ten stay, a file that turns out to need its own process stays and is named,
  and the same protocol measures before and after, with the suite's test names unchanged. Against leaving them, and
  against folding all 43 with a rework of the child entry point. Outcome: applies D5 (6).

  Links: draws on long-runs D5 · plans long-runs L3 · summary Single-process integration tests share one link.

- **D29. The family moves to Burn 0.23.0-pre.3 in a lane of its own, right after L3 (Mark, 2026-11-30):** Burn
  published 0.23.0-pre.3 during L3. distillery pins `burn =0.23.0-pre.2` in eight manifests, but burn-optim pre.2
  asks for `burn-derive ^0.23.0-pre.2`, which resolves to pre.3 (burn-einsum, burn-backend-extension and
  burn-instrument-macros float too), and pre.3's `RecordState` derive calls `StateSource::restore_tensor`, which
  burn-optim pre.2 lacks (E0599 in `optim/decay.rs:16` and others), so Graphshell main is red on a fresh resolve.
  Burn pre.3 requires `cubecl =0.12.0-pre.3`. "Move to Burn pre.3 (Recommended)": distillery's rows, its
  burn-remote patch and any other family row naming Burn go to pre.3, and Graphshell drops D27's cubecl-core and
  cubecl-ir patches; until it lands, lanes measure on a recorded resolve. Against holding Burn at pre.2 with more
  vendored patches, and against doing the move inside L3. Outcome: retires D27 when it lands.

  Links: draws on long-runs D27 · plans long-runs L3 · summary A prerelease break is fixed by moving the family forward, not by holding it back.

- **D30. The Burn move's duplicates go on the convergence watch list (Mark, 2026-11-30):** burn-autodiff
  0.23.0-pre.3 alone takes parking_lot 0.13 (only `Mutex` and `MutexGuard`), while Burn's own cubecl-environment,
  wgpu 30.0.2, dashmap, string_cache and acto hold 0.12 at their latest releases, so distillery's duplicate ban failed
  on parking_lot, parking_lot_core, lock_api and redox_syscall. Graphshell's hook became `house convergence` the same
  day (208905b9, Eidetic's convergence plan P3), which fails only a duplicate inside the convergence set; parking_lot
  is outside it. "Distillery adopts convergence (Recommended)": distillery runs the same check (it landed as c8a459b
  from the one-version rollout), and the duplicate is watch-listed in `duplicates.toml`, not patched or skipped.
  Against a burn-autodiff patch held to 0.12 as D26 held dirs-sys, and against four stopgap skips. Outcome: refines
  D26: a duplicate outside the convergence set is watched, not patched; D26's dirs-sys patch is for the
  one-version rollout to revisit. Seiche's conatus moves with the family under D29.

  Links: draws on long-runs D26, long-runs D29 · plans long-runs L3 · summary Duplicates outside the convergence set are watched, not patched.

- **D31. The remote runner is `house remote` (Mark, 2026-11-30):** the harness plan's ruling 4 names a runner
  (bundle, separate worktree, run, fetch the record) that does not exist yet, and its rulings 2 and 5 put logic and
  records in Rust with shell only to launch. L4's first user is Murm, which depends on nothing in Graphshell.
  "`house remote` in Eidetic (Recommended)": a `house` subcommand bundles the branch, unpacks it into the host's
  standing worktree, runs the command there under `house watch`, and writes a versioned JSON record (commit, dirty
  count, test counts, wall time, build directory size) that comes back with it; any repository can use it, and it is
  installed wherever `house` is. Against a binary in djinn-testkit, a dev-dependency library the other repositories
  would need a wrapper to use, and against a script per lane. Outcome: applies the harness plan's rulings 2, 4 and 5.

  Links: draws on long-runs D22 · plans long-runs L4 · summary Remote runs go through `house remote`, a Rust runner every repository can use.

- **D32. T-PC's lane builds stop at 150 GB free (Mark, 2026-11-30):** T-PC had 351 GB free on 2026-11-30 (410 in
  D2's probe), and one Graphshell tree is about 16 GB. "150 GB (Recommended)": `house watch` on T-PC takes
  `--floor-gb 150`. Against 100 GB, closer to the edge of a laptop in daily use, and against 250 GB, about 100 GB of
  room for lane work. Outcome: *New.*

  Links: draws on long-runs D31 · plans long-runs L4 · summary T-PC's lane builds keep 150 GB free.

- **D33. A remote run survives a dropped connection, and its record is fetched later (Mark, 2026-12-01):** as first
  built, `house remote` ran the command inside the host's `house`, so an ssh drop (the laptop sleeping, a Wi-Fi blip)
  killed that `house`; on Unix the build's process group then ran on unwatched (D25 left Unix as it was), and the run
  lock went with `house`, so the next run could start beside an orphaned build. Mark chose "Detached runs + fetch":
  the host run detaches into its own session with its supervision and lock, the connected client streams the log and
  takes the record as before, and `house remote fetch` brings back a record after a drop. Against setting
  `PR_SET_PDEATHSIG` so the build dies with its connection on Linux (Recommended), and against leaving it documented.
  Outcome: refines D31.

  Links: draws on long-runs D25, long-runs D31 · plans long-runs L4 · summary A remote run outlives its connection; its record is fetched later.

- **D34. Luggage's receiver is ported to Windows for O-PC (Mark, 2026-12-01):** a read of Eidetic and Dramatis main
  found `luggage-ssh-update` Unix-only (a fixed Unix `PATH` and working directory `/` for the adapter,
  `luggage/src/ssh.rs:143-151`, run as a sudo forced command) and no Windows receiver or adapter anywhere; Dramatis
  treats O-PC as the sender only. D3 had assumed O-PC "receives through the same receiver run locally". "Port the
  receiver to Windows (Recommended)": the receiver gains a Windows build that Mark runs locally, with the same
  signature and version checks, and a Windows resident adapter stops the `djinn-resident` task, swaps `djinn.exe`
  keeping the previous one, restarts it, checks the version it reports and rolls back on failure. Against a Windows
  script with no signed manifest or publisher-key check, and against O-PC waiting for the family update plan's phase
  D. Outcome: refines D3.

  Links: draws on long-runs D3 · plans long-runs L5 · summary O-PC takes resident updates through a Windows build of Luggage's receiver.

- **D35. L5 lands Linux, then Windows, then macOS (Mark, 2026-12-01):** each host carries work of its own: T-PC has
  the receiver but is not enrolled (enrolling needs sudo, Mark's password) and its resident is a user unit
  (`djinn.service`, `install-linux.sh:73-96`), not the root service Dramatis's adapters drive; O-PC needs the receiver
  port (D34); macOS has no resident installer. "Linux, then Windows, then macOS (Recommended)": three landings in
  that order, each closing its host's part of L5's done-conditions, the resident's commit report and the development
  key arriving with the first. Against one landing once every host passes, and against Windows first. Outcome:
  refines D5 (12).

  Links: draws on long-runs D5 · plans long-runs L5 · summary L5 lands one host at a time: Linux, Windows, macOS.

- **D36. Mark generates the development publisher key (Mark, 2026-12-01):** D4 signs dogfood releases with a key of
  their own; none exists (the only Luggage key is the Djinn fleet key, its passphrase DPAPI-protected on O-PC,
  `dramatis/support/sign-djinn-fleet-release.ps1:17-32`). "You generate it (Recommended)": the lane gives one command
  writing the key under `%LOCALAPPDATA%\Merely\release-keys\djinn-dev` with Mark's passphrase DPAPI-protected as
  the fleet key's is, and the lane only ever sees the public key. Against the lane generating it and holding the
  secret. Outcome: applies D4.

  Links: draws on long-runs D4 · plans long-runs L5 · summary The development signing key is Mark's to make; lanes see only its public half.

- **D37. macOS dev builds are signed with Mark's Apple Development certificate at Q-PC (Mark, 2026-12-01):** Graphshell
  has no macOS resident installer, and Dramatis's macOS adapter pins a codesign requirement (team, identifier,
  certificate; `upgrade-macos.py:152-174`). "Apple Development cert at Q-PC (Recommended)": L5's macOS leg adds an
  installer and an adapter pinning that certificate, and Mark unlocks Q-PC's signing login when a build is signed.
  Against ad-hoc signing with only a manifest hash check, and against deciding when macOS comes up. Outcome: *New.*

  Links: plans long-runs L5 · summary macOS dev builds carry Mark's Apple Development signature.

- **D38. One updater account serves every product through an allowlisting dispatcher, now (Mark, 2026-12-01):** T-PC
  is already enrolled for the custodian's route: account `djinn-updates`, an sshd `Match User` block whose
  `ForceCommand` runs Luggage's receiver with the custodian's one policy (fleet publisher key), as Dramatis's
  `enroll-fleet-updater.sh` sets it. `ForceCommand` applies per matching account and overrides a per-key `command=`,
  and the receiver takes exactly one policy path, so the resident's development route could not share the account.
  Asked "Which is standard practice for an application like this?": one account per job is the least-privilege norm
  when an account has one task; one account whose forced command dispatches on the client's request against a fixed
  allowlist (as git-shell, gitolite and rsync or borg endpoints do) is the norm for many products, which the family
  update plan will have. Mark chose "Dispatcher now": Luggage's receiver serves allowlisted policies through one
  account, and the custodian's enrollment is redone on every enrolled host to use it. Against a second service account
  (`djinn-resident-dev`) now with the dispatcher later (Recommended), and against per-key forced commands. Outcome:
  *New.*

  Links: draws on long-runs D3, long-runs D34 · plans long-runs L5 · summary One updater account, one dispatcher, an allowlist of products.

- **D39. The fleet operator key may push development builds (Mark, 2026-12-01):** "Reuse the fleet operator key
  (Recommended)": `djinn-fleet-updates@O-PC`, already in O-PC's Djinn agent, logs in for the resident's development
  product too; a push still needs the development publisher signature (D36) and lands only in that product's policy.
  Against a dedicated development operator key and its passphrase step. Outcome: applies D4.

  Links: draws on long-runs D4, long-runs D38 · plans long-runs L5 · summary One operator key; the publisher key decides what installs.

- **D40. The resident's upgrade adapter is a Rust crate in Graphshell (Mark, 2026-12-01):** "Rust crate in Graphshell
  (Recommended)": `host/ports/resident-upgrade`, binary `djinn-resident-upgrade`, with no resident dependencies,
  built on each host; the Linux arm first, the Windows (D34) and macOS (D37) arms sharing its journal, rollback,
  health check and tests. Against Python scripts per platform beside the installer, as Dramatis keeps the custodian's.
  Outcome: applies the harness plan's rulings 2 and 5.

  Links: plans long-runs L5 · summary One Rust adapter for the resident, an arm per platform.

- **D41. A dev build's version and commit come from its build script, the version from the commit's time (Mark,
  2026-12-01):** a `build.rs` reading git would rerun on every HEAD move and recompile mere-resident's library and
  everything on it (about 785 s of unit time in L3's clean build). "Build script + commit time (Recommended)": a
  committed build script computes the commit, whether tracked files are dirty, and `0.0.3-dev.YYYYMMDDHHMMSS` from the
  commit's UTC committer time, and passes them as environment variables read only in the `djinn` binary, so only it
  recompiles; a plain `cargo build` reports no commit; a real 0.0.3 supersedes every dev build. Against the
  first-parent commit count, which numbers an earlier-cut branch lower, and against a `build.rs`. Outcome: refines D5
  (9).

  Links: draws on long-runs D5 · plans long-runs L5 · summary A dev build names its commit and is ordered by that commit's time.

- **D42. T-PC's stale receiver backup is removed only if it is the known original (Mark, 2026-12-01):**
  `/usr/local/libexec/.luggage-ssh-update.previous` on T-PC is the receiver from the 2026-11-16 migration (296b9fc9),
  and Dramatis's receiver-replace script refuses a host whose backup differs from the current receiver (3c43db9b).
  "Delete it only if it's that exact file (Recommended)": the approval step deletes it only when its hash is 296b9fc9,
  and the replace keeps 3c43db9b as the new backup. Against rotating older backups aside in the script, and against
  Mark removing it by hand. Outcome: *New.*

  Links: draws on long-runs D38 · plans long-runs L5 · summary A stale backup goes only when it is exactly the one expected.

- **D43. The Linux leg redirects all three enrolled Linux hosts (Mark, 2026-12-01):** enrolled today: T-PC, Y-PC and
  S-PC (Linux, receiver 3c43db9b on each) and Q-PC and the M4 iMac (macOS, receivers a5227500 and d19249fe); R-PC and
  X-PC did not answer. "All three Linux hosts (Recommended)": Y-PC and S-PC take the T-PC-built dispatcher receiver
  after T-PC passes, each with its own sudo step by Mark; the Macs move in the macOS leg, which needs a receiver
  replace script of its own. Against T-PC alone now, and against writing the macOS replace script in this leg.
  Outcome: applies D38.

  Links: draws on long-runs D38, long-runs D35 · plans long-runs L5 · summary The Linux hosts move to the dispatcher together; the Macs with their leg.

- **D44. The lane runs the dispatcher's live checks with the fleet operator key (Mark, 2026-12-01):** the checks log
  in to T-PC with the key in O-PC's Djinn agent and install nothing: the custodian's current release refused as not
  newer (dispatch still reaches it), an unknown product refused, and after enrollment the resident's product
  answering. "The lane runs them (Recommended)", before and after Mark's sudo step; if the agent asks, Mark approves
  each use. Against Mark running them. Outcome: applies D39.

  Links: draws on long-runs D39 · plans long-runs L5 · summary Refused probes with the operator key are the lane's to run.

- **D45. Dev builds strip symbols (Mark, 2026-12-01):** the first dev build was 129,597,880 bytes against Luggage's
  128 MiB artifact cap (134,217,728, which also bounds the receiver's memory); the installed build, stripped, is
  84,862,976. "Strip symbols in build-dev.sh (Recommended)": the build script strips, as the installed build was,
  leaving about 45 MB under the cap. Against shipping 4.6 MB under the cap, and against raising the cap. Outcome:
  refines D41.

  Links: draws on long-runs D41 · plans long-runs L5 · summary Dev builds are stripped to stay well under the update cap.

- **D46. Y-PC and S-PC also take the resident's development product (Mark, 2026-12-02):** both run the resident as a
  user service, and L5's done-conditions name one Linux host, which T-PC met. "Also enroll the resident": each host's
  one sudo step swaps the receiver, redirects to the dispatcher (D43) and enrolls `djinn-resident-dev` with the
  upgrade adapter and a baseline digest of its own installed resident, so a push can update its resident. Against
  redirecting only (Recommended), which would have left their residents as installed. Outcome: refines D43.

  Links: draws on long-runs D43 · plans long-runs L5 · summary Every Linux host's resident can take dev pushes.

- **D47. S-PC's resident folder is made 755 by hand (Mark, 2026-12-02):** the upgrade adapter refuses a binary whose
  directory is group- or world-writable, and S-PC's `~/.local/share/djinn/bin` is 775 (umask 0002; the group is
  markik's own, with no other members), where T-PC and Y-PC are 755. "You chmod it to 755 (Recommended)": Mark runs
  `chmod 755 ~/.local/share/djinn/bin` on S-PC as markik, and the adapter's check stays as it is. Against the adapter
  accepting group-write for a private group, and against S-PC taking only the redirect now. Outcome: *New.*

  Links: draws on long-runs D46 · plans long-runs L5 · summary The adapter keeps refusing a writable folder; S-PC's is fixed by hand.

- **D48. The adapter refuses to install while the resident is locked (Mark, 2026-12-02):** S-PC's custodian vault is
  locked; its agent answers a list request with a failure, which the health check read as not answering, and a
  restarted resident would wait at the unlock prompt, so every push to a locked host would fail and roll back. "Refuse
  while locked (Recommended)": the adapter counts an agent's failure reply as answering (only an unreachable socket
  fails), and `install` refuses while the resident's status says locked, telling Mark to unlock first; it lands before
  S-PC enrolls. Against Mark unlocking before every push with the check unchanged, and against S-PC taking only the
  redirect now. Outcome: refines D40.

  Links: draws on long-runs D40, long-runs D46 · plans long-runs L5 · summary A locked resident is refused up front, not swapped and rolled back.

- **D49. On Windows the update machinery lives in a per-user, locked-down folder (Mark, 2026-12-02):** on Linux the
  policy, feed and adapter are root-owned; on O-PC the resident itself (`%LOCALAPPDATA%\Djinn\bin\djinn.exe`) is
  writable by Mark's user, so an admin-owned policy would guard nothing the binary does not already expose. "Per-user,
  locked-down folder (Recommended)": `%LOCALAPPDATA%\Merely\luggage\` holds the receiver, publisher, product list,
  feed and adapter, its access limited to SYSTEM and Mark like the development key's folder, and no step needs
  elevation. Against an admin-owned `%ProgramData%` layout with an elevated step for every receiver or adapter update,
  and against a folder beside the resident. Outcome: refines D34.

  Links: draws on long-runs D34, long-runs D38 · plans long-runs L5 · summary O-PC's update machinery is Mark's own, locked to him and SYSTEM.

- **D50. A resident that will not stop within 30 s is ended (Mark, 2026-12-02):** "End it and say so (Recommended)":
  the adapter ends it and says so on stderr, as `install-windows.ps1` already does with `Stop-Process -Force`. Against
  refusing the update and restarting the old resident. Outcome: *New.*

  Links: draws on long-runs D34 · plans long-runs L5 · summary An update ends a resident that will not stop.

- **D51. The Windows health check compares the running image's headers with the installed file (Mark, 2026-12-02):** on
  O-PC, after a running executable's hard link is replaced, both `QueryFullProcessImageName` and `GetMappedFileName`
  still name the replaced path, so a stale process reads as the new file by name. "Path + parent + PE headers
  (Recommended)": the process was launched from `djinn.exe` by the `wscript.exe` loop and its in-memory PE headers equal
  the installed file's, the image base aside; a control catches a replaced file. It does not stop a forgery by the same
  user, which is outside the threat model. Against the process's start time after the swap, which rename times do not
  record reliably. Outcome: refines D40.

  Links: draws on long-runs D40 · plans long-runs L5 · summary On Windows the running image is matched by its headers, not its name.

- **D52. On Windows the adapter refuses links and junctions only (Mark, 2026-12-02):** Linux refuses a group- or
  world-writable resident folder (D47); on Windows the adapter runs as the owner, so an access-list walk guards no
  boundary. "Refuse links and junctions (Recommended)": the binary and its folder may not be symbolic links, junctions
  or other reparse points. Against also walking the access lists. Outcome: refines D40.

  Links: draws on long-runs D40, long-runs D47 · plans long-runs L5 · summary The Windows adapter refuses redirection, not permissions.

- **D53. Lanes run development pushes themselves (Mark, 2026-12-02):** D4 had Mark run every dogfood push. With
  the route proven on T-PC (N to N+1 installed, a broken N+2 rolled back) and O-PC's install needing neither
  elevation nor a secret, Mark asked "Why can't you run it, then? Why make me the bottleneck?" and chose "Lanes run
  dev pushes (Recommended)": the coordinator or a lane runs the install and send commands for development-key
  releases, saying so before each one restarts a resident; the fleet key and anything elevated or under sudo stay
  Mark's. Against running only O-PC's two pushes, and against keeping D4. Outcome: refines D4.

  Links: draws on long-runs D4, long-runs D36 · plans long-runs L5 · summary Dev pushes are the lanes' to run; elevation and the fleet key stay Mark's.

- **D54. The LAN run pairs the installed residents on a throwaway graph and undoes it (Mark, 2026-12-02):** neither
  installed resident has sync configured (`sync: null` on O-PC and T-PC), and with none a resident starts no transport
  or mDNS (`personal_sync.rs:152`). "Throwaway graph, then undo (Recommended)": both settings files are saved, set to a
  graph `long-runs-l5-lan`, and the residents paired node to node as the two-instance tests do (no ticket, relay or
  hint); each restarts, told first; the run passes when both see each other on an active direct LAN path within 90 s;
  then the settings are restored, both restart again, and the empty graph stores go. Against staying paired, which is
  the pairing plan's ground, and against deferring the run to it. Outcome: *New.*

  Links: draws on long-runs D1 · plans long-runs L5 · summary The LAN check pairs the real residents briefly and leaves them as they were.

- **D55. Both residents run one commit for the LAN run (Mark, 2026-12-02):** T-PC ran b41979d2 and O-PC 8ce8544a, 27
  Graphshell commits apart, the sync host among them. "Push 8ce8544a to T-PC first (Recommended)": the lane builds it on
  T-PC and pushes it under D53, its version newer than the broken release in T-PC's feed; the login is the fleet
  operator SSH key, as D44's checks used, and the fleet publisher key is not involved. Against a run across both
  commits, whose failure would not say which side caused it. Outcome: applies D53.

  Links: draws on long-runs D53, long-runs D44 · plans long-runs L5 · summary The two residents meet at one commit.

- **D56. If T-PC's firewall keeps mDNS out, Mark opens it (Mark, 2026-12-02):** T-PC's firewalld zone opens UDP and
  TCP 1025 to 65535 but not the `mdns` service (5353); avahi answers O-PC's queries, but the resident's own socket is
  not shown to hear O-PC. "Bring you the sudo command (Recommended)": if it does not, the lane returns with the
  evidence and `sudo firewall-cmd --permanent --zone=FedoraWorkstation --add-service=mdns && sudo firewall-cmd
  --reload` for Mark. Against counting a relay-only connection, which is not mDNS first contact. Outcome: *New.*

  Links: draws on long-runs D54 · plans long-runs L5 · summary A missing mDNS opening on T-PC is Mark's sudo step, not a relay workaround.

- **D57. The Windows leg lands before the LAN run, and both residents run that main commit (Mark, 2026-12-02):** D55
  named 8ce8544a, which no longer builds on a fresh resolve: Mere's `ApplicationSettings` gained four fields (E0063 at
  `settings_store.rs:134` on T-PC), repaired on Graphshell main by 67a5e0d5. O-PC's feed also refuses 8ce8544a now,
  holding the newer broken N+2. "Land first, then use main (Recommended)": the lane runs the break-and-restore
  controls it had not run (the PE-header, relaunch and machine checks, the apply script's refusal, `ProgramData`), the
  coordinator lands Luggage's and Graphshell's Windows work, and each host builds and takes that main commit, one
  restart each, before the LAN run. Against a merge commit on the lane's branch, and against running across b41979d2
  and 8ce8544a. Outcome: refines D55.

  Links: draws on long-runs D55, long-runs D53 · plans long-runs L5 · summary The LAN run uses a landed commit on both hosts.

- **D58. T-PC is repaired forward, on a copy first (Mark, 2026-12-02):** the first development update closed T-PC's
  reservoir and lost its Knot route (Findings). The reservoir file was last written as the old resident shut down.
  "Fix forward, on a copy first (Recommended)": the reservoir is backed up, a one-shot redb 2 to v3 upgrade is proved on
  a copy with the new build and then applied, and `knot-editor` is installed on T-PC; both stay unavailable there until
  then. Nothing is pushed to Y-PC or S-PC before it. Against putting c5387a88 back from Y-PC, alone or before the fix.
  Outcome: *New.*

  Links: plans long-runs L5 · summary A store the new build cannot read is migrated on a copy before the real one.

- **D59. An update must keep the services the resident had, and the last different build (Mark, 2026-12-02):** the
  adapter's health check read the version, ready, the agent and the running file, so it passed two residents that had
  lost services; and it keeps one previous binary, so the broken N+2 replaced O-PC's original e8609ccb with N+1.
  Mark took both: "Compare services": the resident reports what it offers (reservoir, routes, admitted applications)
  over `--resident-status`, and the adapter rolls back when the new one lost any; "Keep the last different build": a
  failed install does not replace the kept binary, and the build from before the first development update is kept until
  Mark says otherwise. Outcome: refines D40.

  Links: draws on long-runs D40, long-runs D51 · plans long-runs L5 · summary Healthy means nothing the resident offered is missing.

- **D60. The LAN failure is probed after the repairs (Mark, 2026-12-02):** the two residents made no contact in 90 s
  (Findings). "After the repairs, probe O-PC (Recommended)": then a small probe on the same mDNS crate, with debug
  logging, shows which interface it sends from; it is a new program on port 5353, so a firewall rule and perhaps a
  prompt are expected. D56's `firewall-cmd` is not to be run: T-PC heard O-PC's mDNS. Against raising the installed
  resident's log level, and against closing the leg without the run. Outcome: refines D54 and D56.

  Links: draws on long-runs D54, long-runs D56 · plans long-runs L5 · summary The mDNS silence is found with a probe, once the residents are whole.

- **D61. The LAN run's leftovers go at the next restart (Mark, 2026-12-02):** D54 did not name `content/scope-owners.json`
  (both hosts, new, naming only the throwaway graph), nor O-PC's empty `receipts\inbox\processing` folder and 0-byte
  `default.json.lock`. "Delete at the next restart (Recommended)": removed while the residents are stopped for the
  repairs, each checked again to name only the throwaway graph. Against leaving them. Outcome: refines D54.

  Links: draws on long-runs D54 · plans long-runs L5 · summary What the LAN run left is removed with the residents stopped.

- **D62. Djinn's consent prompt is made readable on Windows, then Mark answers it (Mark, 2026-12-02):** O-PC showed
  "Djinn · New application" with the text "INVALID MESSAGE WITH QUOTES OR BACKSLASH": `identity_ui.rs` puts the
  application's name in double quotes and the Windows dialog replaces any message holding a quote. O-PC's settings name
  no applications, and bea89a3b (2026-11-01) replaced the built-in defaults, Turnstone among them, with asking. "Fix the
  prompt, then you answer (Recommended)": the name and what it asks for become readable, with a Windows test; the fix
  reaches O-PC as a development push, whose restart drops the open box unanswered; Mark then answers for each
  application when it asks, a yes being pinned to that program's path. Against adding Turnstone's grant by hand as well,
  and against the settings entry alone. Outcome: *New.*

  Links: draws on long-runs D53 · plans long-runs L5 · summary A grant is asked for in words Mark can read.

- **D63. T-PC's empty reservoir is set aside (Mark, 2026-12-02):** D58 ruled a conversion before the repairs lane read
  the file: one table, 0 records. "Set the empty file aside (Recommended)": it moves out of the way, the new build
  creates a fresh v3 reservoir sealed from its first write, and the backup stays. Against converting the empty file.
  Outcome: refines D58.

  Links: draws on long-runs D58 · plans long-runs L5 · summary An empty old-format store is replaced, not converted.

- **D64. Knot's supervised program serves its route with sync off (Mark, 2026-12-02):** on T-PC `knot_sync_host` would
  exit with no sync settings, its store (6 records) is redb 2, and T-PC grants no `knot-editor` and names no provider for
  it; the old resident served Knot with sync off. "Serve it with sync off (Recommended)": Knot changes so the program
  serves its route with no sync configured; its store is converted, the provider entry added, and Mark grants it on
  T-PC. Knot's repository is in scope for this. Against turning Knot off there, and against an empty sync section, which
  would start a peer transport. Outcome: refines D58.

  Links: draws on long-runs D58 · plans long-runs L5 · summary Moving Knot out of the resident keeps what it served with sync off.

- **D65. A small Eidetic tool converts the old stores, O-PC's included (Mark, 2026-12-02):** "Same tool, convert O-PC's
  too": an unpublished program beside muniment, in which redb 2.6.4 upgrades a copy and redb 4 verifies it, while
  muniment still does not migrate; it converts T-PC's Knot store and, on O-PC, the personal-sync graph `acc74007` (25
  records) and `receipts/blobs.redb` (5), each on a copy first with a backup kept. Against leaving O-PC's two for the
  pairing plan (Recommended), and against no tool. Outcome: refines D58.

  Links: draws on long-runs D58 · plans long-runs L5 · summary Every redb 2 store Mark still uses is converted, on a copy first.

- **D66. The No on isocosm is cleared with the prompt's fix (Mark, 2026-12-02):** O-PC's Djinn logged isocosm
  `granted=false` at 12:37:33 and `refused_applications` holds it, so Djinn would not ask again. Mark: "I clicked no
  because you said it didn't work correctly with the description text". "Clear it with the fix (Recommended)": when the
  readable prompt is installed and the resident is stopped, the settings file is saved and only isocosm leaves the list;
  Djinn asks again and Mark answers; nothing is granted. Against keeping the No. Outcome: refines D62.

  Links: draws on long-runs D62 · plans long-runs L5 · summary An answer given to an unreadable prompt is asked for again.

- **D67. Turnstone's Yes is asked again with the prompt's fix (Mark, 2026-12-02):** O-PC's Djinn logged turnstone
  `granted=true` at 19:45:48, through the old prompt, which was probably blank. The grant holds what Turnstone declares
  (the lane's fixture), pinned to `C:/t/cargo-targets/turnstone/debug/turnstone.exe`. Mark pressed it: "Me; ask again
  with the fix (Recommended)". It stays until O-PC's update; then, with the resident stopped and the settings file
  saved, Turnstone's entry and isocosm's No both leave, and Mark answers both in the readable prompt. The settings read
  SHA-256 `D01A179B...8298` after the Yes, in place of D66's; if it differs at the update, the lane stops. Against
  keeping the grant. Outcome: refines D66.

  Links: draws on long-runs D66, long-runs D62 · plans long-runs L5 · summary A Yes given to an unreadable prompt is asked for again too.

- **D68. The consent prompt names the program's path (Mark, 2026-12-02):** the landed prompt says "pinned to the
  executable that asked" and not which one; the name is the application's own claim, so any program asking as
  "turnstone" would show the same box. "Show the path (Recommended)": the Identity line gains the path, written with
  forward slashes, with a test and a control, before O-PC's update. Against leaving it to the settings file. Outcome:
  refines D62.

  Links: draws on long-runs D62 · plans long-runs L5 · summary The owner sees which program is asking, not only its claimed name.

- **D69. Cleromancy's Yes is asked again with the prompt's fix (Mark, 2026-12-03):** O-PC's Djinn logged cleromancy
  `granted=true` at 00:08:26, through the old prompt. The grant holds the routes `reservoir`, `identity`, `mere/` and
  `ambient/mere/`, no custody, and no pinned program. Mark pressed it: "Me; ask again with the fix (Recommended)". As
  D67 ruled for Turnstone's: it stays until O-PC's update, then leaves with the resident stopped and the settings saved,
  and Mark answers it in the readable prompt. The settings now read SHA-256 `879D1EB4...6C9D` (3,375 bytes), in place of
  D67's; if it differs at the update, the lane stops. Against keeping the grant. Outcome: refines D67.

  Links: draws on long-runs D67 · plans long-runs L5 · summary Every Yes given to the unreadable prompt is asked for again.

- **D70. No converter; the old stores are let go (Mark, 2026-12-03):** asked where a converter holding redb 2.6.4 and
  4.6.0 could sit, since `house convergence` refuses the pair as a root member and as its own workspace, Mark answered:
  "why do we need a converter for old stores for prototype apps that have no users? what old store are we maintaining?
  what else are we maintaining out of inertia and fear of letting go of unnecessary redundancies? let go of them". The
  converter is dropped, and D58's, D64's and D65's conversions with it. Which files are deleted, and what else in this
  plan and the tree carries old state forward, comes back to Mark as a list first. Outcome: contradicts D58 and D65;
  refines D64.

  Links: draws on long-runs D58, long-runs D64, long-runs D65 · plans long-runs L5 · summary Old stores of prototypes with no users are not carried forward.

- **D71. The old stores are deleted (Mark, 2026-12-03):** shown each file with its record count, that some may be the
  only copy, and that nothing comes back, Mark chose all three groups: "7 stores with 0 records", "8 stores with
  records" and "3 October djinn.exe builds". The files beside them (keys, seeds, wallets, `documents.json`) stay. T-PC's
  reservoir and Knot store go at its next planned restart. Supersedes D63, which set the reservoir aside and kept its
  backup. Outcome: refines D70; contradicts D63.

  Links: draws on long-runs D63, long-runs D70 · plans long-runs L5 · summary Fifteen redb 2 stores and three October builds are deleted, not converted or kept.

- **D72. T-PC's `knot` record goes, and D64's Knot change with it (Mark, 2026-12-03):** nothing found on T-PC uses Knot,
  and the record is what makes the resident retry a program that is not installed. "Remove the record, drop D64
  (Recommended)": it goes at T-PC's next planned restart, settings saved first; no Knot change, install or grant there.
  Step C is gone. Against keeping D64. Outcome: contradicts D64.

  Links: draws on long-runs D64, long-runs D70 · plans long-runs L5 · summary Knot is not kept on T-PC, where nothing uses it.

- **D73. D59 keeps its core (Mark, 2026-12-03):** "Keep the core, drop the rest (Recommended)": the services report,
  rollback when a newer build loses a service, and a failed install not replacing the kept binary stay. The comparison
  with a resident that has no report, and keeping the build from before the first development update, go; support for a
  resident that reports no version goes once Y-PC and S-PC are updated. Against only the kept-binary fix, and against
  all of D59. Outcome: refines D59.

  Links: draws on long-runs D59, long-runs D70 · plans long-runs L5 · summary The updater compares two reporting builds and carries no older ones.

- **D74. Old-state code goes from five repositories, in this plan (Mark, 2026-12-03):** "All five repositories here":
  Graphshell, Knot, Mere, Turnstone and Dramatis, before the LAN probe and the macOS leg (L6). Against the resident's
  now with the rest in its own session (Recommended), and against not now. Outcome: applies D70.

  Links: draws on long-runs D70 · plans long-runs L6 · summary Migration and legacy code is removed across the five repositories that hold it.

- **D75. O-PC's `default.json.lock` is deleted all the same (Mark, 2026-12-03):** D61 named it as a leftover of the LAN
  run; the lane found that `muniment` creates it on every guarded settings write and keeps it on purpose. "Delete it
  anyway": it goes while the resident is stopped, and comes back on the next such write. Against leaving it
  (Recommended). Outcome: applies D61.

  Links: draws on long-runs D61 · plans long-runs L5 · summary The settings lock file goes with the LAN run's leftovers.

- **D76. The updater rolls back every lost service, dropped on purpose or not (Mark, 2026-12-03):** "Keep it strict
  (Recommended)": no new code now; if L6 finds a route or application to remove, that release comes back to Mark with
  the actual case. Against releases that name what they drop. Outcome: refines D73.

  Links: draws on long-runs D73 · plans long-runs L5, long-runs L6 · summary A release that removes a service is ruled on when there is one.

- **D77. The uncalled old-state code goes (Mark, 2026-12-03):** "A, C-G1, C-D1, C-D2 (Recommended)": the 20 group A pieces
  (no holder found on O-PC or the T-PC paths read), Graphshell's journal migration (C-G1) and Dramatis' grant re-issue
  (C-D1, C-D2), which have no production caller found. The hint naming an old grant file stays, as do shapes the merge
  rules use. Where deletion would make an old file read as empty, a refusal naming the file replaces the code. Against
  leaving out Dramatis, and against group A alone. Outcome: applies D74.

  Links: draws on long-runs D70, long-runs D74 · plans long-runs L6 · summary Group A and three uncalled C pieces are removed.

- **D78. D70 overrides Mere's old-session rulings (Mark, 2026-12-03):** Mere's engine-split D252, D260 and D269 keep old
  sessions opening, and D273 keeps the stored legacy shapes. "D70 wins; give the session up (Recommended)": the old-session
  readers go (C-M2, C-M3, B-T1). O-PC's live Turnstone session (14 nodes, 20 edges, last saved 2026-11-17) is refused by
  name and stays on disk until Mark rules on deleting it. Shapes current files still store or hash stay. Against testing a
  re-save on a copy, dropping only the translation hook, and keeping the four rulings. Outcome: refines D70; contradicts
  engine-split D252, D260 and D269, and D273 in part; Mere's own record is updated when the Mere removal lands.

  Links: draws on long-runs D70, long-runs D74 · plans long-runs L6 · summary Old sessions stop opening, O-PC's live Turnstone one included.

- **D79. Four old data folders are deleted (Mark, 2026-12-03):** Mark chose all four shown: O-PC's `Roaming/mere/sessions`,
  `Local/mere` and `Roaming/graphshell` but for its identity folder, and T-PC's `~/.local/share/mere/graph.json`. The raw
  seeds and the wallet stay. Deletion cannot be undone; some may have been the only copy. Outcome: applies D70.

  Links: draws on long-runs D70, long-runs D71 · plans long-runs L6 · summary The known holders of the old session and snapshot forms are deleted.

- **D80. Knot's old single scroll is dropped without a refusal (Mark, 2026-12-03):** Knot wrote one scroll per saved place
  in commits from 2026-10-24 17:25 to 18:57, inside `preferences.json`, whose version did not change; a current build can
  copy that section along unchanged. No holder was found: O-PC's Knot settings folder has no `preferences.json`, and no
  Knot folder was found near home on T-PC, Y-PC, S-PC or Q-PC (off Windows Knot keeps settings in the folder it starts
  from, so that search is not complete). "Let the scroll go (Recommended)": A-K1 goes; places, selection and history
  still open and only the old scroll is dropped, without a message. Against refusing the whole place history by name,
  and against keeping the reader. Outcome: refines D77, an exception to its refusal for this piece.

  Links: draws on long-runs D77 · plans long-runs L6 · summary Knot's old scroll field is ignored rather than refused.

- **D81. Knot's `collection.json` import goes, with a refusal (Mark, 2026-12-03):** the desktop wrote the file only on
  2026-09-30, from 16:51 to 17:38, and no current Knot build was found writing it; Knot's retention plan (2026-11-02)
  keeps it as an import source. "Go, with a refusal (Recommended)": A-K2 goes; the import button stays, and with the file
  present it names it, imports nothing and leaves it alone. Knot's plan records the override. Against dropping the
  button too, and against keeping the import. Outcome: applies D77; contradicts Knot's retention plan on that file.

  Links: draws on long-runs D77 · plans long-runs L6 · summary The old collection file is refused by name, not imported.

- **D82. The pre-L7 text forms go everywhere (Mark, 2026-12-03):** C-M3's edge readers also decode signed
  personal-sync events (C-M5; Q-PC holds a store) and Graphshell's journal claims (C-G2), Turnstone's codicil import
  still writes `UNKNOWN_LEGACY_ASSERTER_IRI`, and Graphshell uses C-M3's items in production. "Drop text forms everywhere
  (Recommended)": C-M3, C-M5 and C-G2 go together across Mere, Graphshell and Turnstone; signed events and journal entries
  from before L7 become unreadable; Turnstone's import stops using the placeholder asserter; O-PC's Turnstone session is
  refused in the snapshot reader. Against a strict reader for stored graphs only, and against holding C-M3. Outcome:
  applies D78.

  Links: draws on long-runs D70, long-runs D78 · plans long-runs L6 · summary Pre-L7 text predicates are dropped from stored graphs, signed events and journals alike.

- **D83. The merge test's publishable branch is looked for first (Mark, 2026-12-03):** without the translation hook,
  `source_transaction_refuses_after_another_handle_redoes_merge` fails, since its source branch was publishable only
  through the old translation. "Search for a route first": the lane looks for a current way to make a branch publishable
  before the test is rebuilt or cut. Against rebuilding it with the plain half only (Recommended), and against deleting
  it. Outcome: refines D78.

  Links: draws on long-runs D78 · plans long-runs L6 · summary A current route to a publishable branch is sought before the merge test changes.

- **D84. The merge test keeps its plain half (Mark, 2026-12-03):** the search D83 asked for found no current way to make
  a branch publishable: only root sessions get a placement, and merge refuses those. "Rebuild, keep the plain half
  (Recommended)": `source_transaction_refuses_after_another_handle_redoes_merge` is rebuilt on fresh sessions and keeps
  the `transact_deltas` refusal; the published half goes. Against deleting it. Outcome: refines D83.

  Links: draws on long-runs D83 · plans long-runs L6 · summary The merge test drops its published half, which no branch can reach today.

- **D85. An assertion with no asserter is an old form (Mark, 2026-12-03):** the placeholder asserter D82 drops is
  stamped on load by Mere, Graphshell and Turnstone, not only by the import; every current writer sets a real asserter.
  "Refuse it as an old form (Recommended)": a stored graph, journal entry or imported codicil holding one is refused by
  name; `UNKNOWN_LEGACY_ASSERTER_IRI` and `normalize_legacy_asserter` go, and a row already naming that IRI reads as an
  ordinary asserter. Against leaving it unset, and against keeping a renamed stamp. Outcome: refines D82.

  Links: draws on long-runs D82 · plans long-runs L6 · summary Asserter-less assertions are refused rather than stamped.

- **D86. Minted legacy assertion IDs read as ordinary IDs (Mark, 2026-12-03):** records re-saved in the current form
  still carry `urn:mere:legacy-assertion:v1:` IDs that `legacy_family_attribution.rs` repairs on replay. "Read as
  ordinary IDs (Recommended)": the repair and that file go, such records keep their stored asserter, and the legacy
  replay minting for old selector deltas goes with the text forms; undo attribution (engine-split D251) stays. Against
  refusing them, and against keeping the repair. Outcome: refines D82.

  Links: draws on long-runs D82, long-runs D85 · plans long-runs L6 · summary Legacy-minted assertion IDs lose their repair and read as they are stored.

- **D87. C-M5 loses its text forms only (Mark, 2026-12-03):** "Text forms only (Recommended)": the pre-L7 predicate text
  and the unreachable `assertion_version: None` path go; plaintext operations, still written without a keyring, and
  operations from before the header carried parents or attestation still read. Against refusing those old headers too.
  Outcome: refines D82.

  Links: draws on long-runs D82 · plans long-runs L6 · summary Signed events lose only their pre-L7 text readers.

- **D88. The rest of L6 takes the recommendations (Mark, 2026-12-03):** shown what that settles, Mark answered "Yes,
  take the recommendations": each further L6 fork takes the recommended answer and is recorded here as taken under
  this ruling, unless new evidence shows its premise false. Settled by it: B-G1 to B-G5, B-K1, B-K2, B-M1, B-M2, C-M1
  with `adopt_legacy_identity`, C-G3, C-G4, C-M4, C-T1, C-K1, C-K3 to C-K5, Knot's `wide` key and `preview_present` are
  refused by name and removed; C-G5 is reshaped; C-G6 and C-M6 stay; the custody readers C-D3 to C-D7 are kept and
  listed as kept when L6 closes; C-K2 goes and T-PC's `documents.json` stays on disk; the four
  `embedded_reservoir_validation` firewall rules on O-PC are removed. Not covered, and still Mark's: updating Y-PC and
  S-PC (B-G6, B-G7 and D73's parts wait on it), deleting O-PC's old folders, its Turnstone session or raw seed files,
  anything elevated, and grants. Outcome: applies D70, D74.

  Links: draws on long-runs D70, long-runs D74 · plans long-runs L6 · summary Remaining L6 forks take the recommended answer; host updates, deletions, elevation and grants stay with Mark.

- **D89. O-PC's Turnstone session and five raw seeds are deleted (Mark, 2026-12-03):** shown the `sessions` folder
  (35 files, 0.3 MB), `current_session`, the three Graphshell identity seeds of 2026-03-10 and Mere's node and comms
  seeds (32 bytes each), and that nothing comes back, Mark answered "Yes, delete the session and seeds". Each was
  matched by size first; the folders left empty went too. Turnstone's cookies, `chrome-layout.json`,
  `gemini_identities.json` and `Local/turnstone` stay, as do S-PC's October leftovers, which were shown and not chosen.
  Supersedes D79's keeping of the seeds. Outcome: applies D78; contradicts D79 in part.

  Links: draws on long-runs D78, long-runs D79 · plans long-runs L6 · summary The refused Turnstone session and the unread raw seeds are gone from O-PC.

- **D90. No update system of our own; established standards, used as intended (Mark, 2026-12-04):** L5 had grown an
  operator-pushed route: a signed feed, an SSH receiver under a hidden updater account with a forced command, an
  allowlisting dispatcher, a Windows port of the receiver and a per-product upgrade adapter (about 3,400 lines in
  `host/ports/resident-upgrade`, about 3,700 in Eidetic's Luggage). Mark: "we are not doing this weird bespoke
  approach. We are going to rely upon established standards as intended for these simple tasks, not overengineer
  replacement implementations. Plenty of other things to do, just trying to follow the standards, such that we don't
  need to make work out of nothing". Earlier the same day: "I don't think anybody should be making hidden accounts",
  "It's like trying to build a postal service to deliver a package", "we do need basically an adapter, and that's
  what these crates should be", and "I am one guy. I don't need to make a fucking fleet enterprise management
  layer". A crate of ours in this territory is a thin adapter over an existing tool; a generic layer of our own is
  justified only where it spans several open protocols, as Murm does. Deleted at df4c9427, after the tag
  `save-2026-12-04`: `host/ports/resident-upgrade`, `host/ports/mere-resident/release/`, the workspace's Luggage
  dependency and the status test that read the adapter. No account, key or SSH configuration is made for updates.
  Not ruled here: which tool carries an update. Named by Mark as places to look, none chosen: Reticulum's `rngit`
  and `rnsh`, and how MeshChatX, iroh, I2P, Yggdrasil and Tor projects update. Not done by this ruling: removing the
  updater accounts, receivers and policies already installed on fleet hosts. Outcome: contradicts D3, D4, D34, D38,
  D39, D40, D49 and D53, and retires the rulings that only shaped that route (D35 to D37, D42 to D48, D50 to D52,
  D59, D73, D76).

  Links: contradicts long-runs D3, long-runs D4, long-runs D34, long-runs D38, long-runs D39, long-runs D40, long-runs D49, long-runs D53 · plans long-runs L5 · summary No update system of our own: established tools used as intended, thin adapters at most, no accounts made for updates.

- **D91. Build caches are pruned by size, by the hook that prunes checkouts by age (Mark, 2026-12-23):** O-PC gives
  every checkout its own cache in one folder, `C:/t/build` (`CARGO_BUILD_BUILD_DIR`), and cargo never deletes one. On
  2026-12-22 it held 394 GB in about 70 caches, 116 GB of it Graphshell main's, with 571 GB free on C:. The caches idle
  for over a day held 0.3 GB, so an age rule like D19's would have freed nothing. "Do all of it", to a daily cleanup
  that clears any cache over 60 GB, then the least recently used until the folder is under 300 GB, skips any cache in
  use, and has both limits adjustable. Eidetic's `house builds prune` does it: the post-commit `house resolved record`
  starts it once a day (D23), and the limits are in the folder's own `house-builds.toml`. A cache is in use while a
  cargo holds its lock, a program runs from it, or anything in it was written within the last six hours. A machine
  without a shared build folder is untouched, and so is a Mac, where a running program cannot be told. Outcome: refines
  D19.

  Links: draws on long-runs D19, long-runs D23 · plans long-runs L3 · summary O-PC's shared build folder stays under 300 GB, with no idle cache over 60 GB.

## Open questions

- Five hand-run Turnstone scenarios (`p4_tree_grouping`, `_wrong_partition`, `p4_tree_role_groups`, `p4_tree_schedule`,
  `_wrong_stage`) type pre-L7 codicils and are refused since D82; nothing regenerates them. The container-fork
  facet-carry check (engine-split D134) lost its old-store premise and was not rebuilt.
- The four `embedded_reservoir_validation` rules on O-PC need an administrator to remove (D88); `murm-overlay`'s tests
  in another session's worktree drew two more rules at 21:33 on 2026-12-03.
- Turnstone: an unreadable or newer pane file opens on the default panes, and the next save writes over it. It did so
  before L6; unruled. No test was found naming `scene_refused`, the state a refused saved scene leaves.
- The Dramatis custody readers (L6: C-D3 to C-D7) are not ruled. Asked, Mark answered "Do we lose anything important,
  starting a fresh wallet?" on 2026-12-03; see the L6 finding on O-PC's wallet.
- Does replacing `djinn.exe` in place keep its firewall rule? Expected, since rules key on path (1,206 rules for
  hashed paths piled up); L5's done-condition checks it.
- T-PC's build times.
- How an installed resident is kept current (D90): which established tool, used as intended, and what thin adapter
  it needs. Unassessed. Updates over Reticulum on the local mesh, pulled from a git source, are what Mark asked
  for; `rngit` on Windows and its fit with the Rust Reticulum stack are unverified.
- The updater accounts (`djinn-updates`, `_djinnupdates`), receivers, sudoers and sshd drop-ins and product policies
  already on T-PC, Y-PC, S-PC and O-PC: still installed, Mark's word needed before they are removed.
- The hooked commit's own duration: only an upper bound was read (Findings).
- **For the macOS leg:** on macOS a confirmation that fails can still be kept as the owner's No. `cambium-dialog`'s
  AppleScript backend returns 0 both for No and for a box that failed, and `checked.rs`'s `show` reads 0 as an answer
  there (on Windows it is `NoDecision`). For a new application that writes `refused_applications`, and Djinn does not
  ask again until the entry is removed. Read from source, not run on a Mac. Done when a failed box on macOS is refused
  and not remembered, with a control, and the consent, signing and quarantine text is read back from a real box there.
- **Right-to-left names in Djinn's consent prompt:** letters outside ASCII are shown as they are, so two names in
  right-to-left letters side by side in a list may display in swapped order. Untested on every platform, and not fixed
  with D62's change.
- `cambium-dialog`'s doctest at `lib.rs` line 62 fails: upstream's Chinese prose is read as Rust. It fails with step A's
  files put back to HEAD too.
- On Windows, an application whose path cannot be read can still be granted, unpinned, where one whose path is read is
  pinned. The prompt now says so before the answer; whether such a request should be refused instead is unruled.
- The refusal "is not granted the resident route" also covers a granted route that is not being served.
- `embedded_reservoir_validation`, a single-host test of `mere-resident`, drew firewall rules on O-PC on 2026-12-02 at
  21:23 (event 2097, from `C:/t/build/l5r-graphshell`), against D1, and two more on 2026-12-03 at 16:46 from the L6
  lane's target. Unfixed.
- Wide binds L2 listed and left: p2mere's own suite (spaces, api, groups, p2mere-net's tests and two doctests; 14
  rules on O-PC); distillery's tests outside `bind_resident` (`authority`, `mesh_host_blob_delivery`,
  `mesh_host_supervised_reclaim`, `record_ingress`, `resident`); real-run paths wide on purpose (mere-cli
  `carriers.rs:80`, `:143`; moot's capsule-library example).

- `house remote`'s record counts hard-linked build files twice (about 4% over `du`) and keeps each host's path
  separator in doc-test names, so a cross-host comparison normalizes them; both are small `house` changes, unruled.

- `house remote` refused a commit the host's clone already held ("Refusing to create empty bundle") instead of sending
  no bundle; the Windows lane then built on T-PC over plain SSH, outside the run lock and the record, which its brief
  forbade and it reported. The refusal is a `house` defect, unruled.
- `murm-overlay`'s tests and some repositories' doctests bind wide on O-PC (Findings), against D1; theirs to fix.

- Old readers the L6 lanes found off the list and left (D88 covers listing, not removal): sporran
  `wallet_store::load_device_grant` and `save_device_grant`, vault `SealedSearchRecord::Unidentified`, ContextAnchor's
  `source_present` and `view` defaults, tabard's `dark` without `theme_choice`, Knot desktop's collapse-defaults
  migration, and the Graphshell resident's legacy blob migration.
- Knot's `relation_intake` fails three tests on Windows on a file lock, on main before L6 and after.

## Findings

All 2026-11-28, read from source and from lane 2's logs (session scratchpad `l7f/logs/`), nothing rebuilt.

- **Lane 2's cargo time: 9,317 s** across 35 commands (`summary.txt`): baselines 4,353 s, lane runs 4,265 s, controls
  699 s. By repository: Graphshell 5,246 s, Cleromancy 3,432 s, Mere 639 s. Compile was about 5,700 s of it: resident
  test builds 12 m 04 s and 14 m 55 s, the seven-crate set 8 m 16 s and 8 m 51 s, Cleromancy 17 m 18 s and 17 m 39 s,
  one control 8 m 22 s.
- **Disk:** free space went 522 to 514 GB over the seven-crate build and to 505 GB over the resident build (17 GB for
  one tree); the lane's second Graphshell test run was killed by the watchdog at 499 GB and rerun. Now 516 GB free of
  1,862.
- **A known-red test costs 188 s a run:** `inference_automatic` waits out its 180 s deadline (`:380-388`).
- **The hooked Graphshell commit** ran three clippy passes in its own build directory; script written 18:37:53, log
  closed 18:48:42, so at most 10 m 49 s; free space 513 to 510 GB.
- **os error 123** is the two hard-coded `/tmp` endpoints, not the build directory's path: four of the seven failure
  lines (two parents, two children). The lane's Progress line calling all seven "real-process failures, os error 123"
  was wrong for the three inference tests; it was corrected (Mere c0f78d194).
- **Which tests need a real network.** In `mere-resident`, the two that do are already ignored
  (`mdns_first_contact_two_instance.rs:115`, `device_directory_two_instance.rs:41`). `blob_door` (three binds,
  peers added by address) and `carriage_commissioning` (two hosts joined by ticket) are single-host. No default-run
  resident test names a relay.
- **The prompt's cause** is as briefed: `murm/crates/transport/src/p2panda_transport.rs:771-784` builds the endpoint
  with no `.config(..)`, and the fork's default is `UNSPECIFIED` (`config.rs:36-38`). The resident's own listeners
  are loopback (`resident_site.rs:1003`, `micron_site.rs:334`).
- **What draws a rule on O-PC** (L2, 2026-11-29, fresh executables, count and paths before and after, events
  2097/2099): a TCP listen on 0.0.0.0 (rule at +0.18 s, added by svchost, no prompt answered) and an mDNS socket, even
  with the transport bound to loopback (+2 s). A wide UDP bind, a datagram received over loopback, a send to
  224.0.0.251:5353 and a multicast join drew none. So the prompt's cause above is the bind default plus what reaches
  it: iroh's wide UDP socket is silent until a LAN packet arrives, and mDNS brings those packets.
- **The inference tests' cause** (L1, surfaced by a test subscriber): the server logged `first-party session failed
  error=turnstone is admitted by its declaration, and its hello declared nothing`, 65 times in `inference_route` and
  6,296 in `inference_automatic`, nothing else. `saved_views` (`saved-views`), `inference_route` (`inference`) and
  `inference_automatic` (`inference-stages`) compile only with their features, so a default run holds none of the five;
  main's seven came from lane 2's `--all-features` run (421 passed, 7 failed, 25 ignored). Graphshell's sweep that made
  every door client declare (bea89a3b, e6f06268, 2026-11-01) ran default features.
- **`LeaseNotHeld` was a symptom** (L1, traced runs): the worker's board showed the lease released `Failed` before
  the first refusal, and the coordinator called the dead lease about 600 times before its deadline. The failure is
  intermittent, not deterministic as first reported: 6 of 8 runs.
- **Installed on O-PC:** `djinn.exe` written 2026-11-02, running since 2026-11-23 under task `djinn-resident`,
  `sync: null`, five live Turnstone connections; the SSH agent endpoint is the custodian's pipe, so a resident
  restart does not take the agent with it. No firewall rule names it.
- **Hosts, probed over SSH:** T-PC 8 threads, 14 GB, 410 GB free, cargo 1.99.1, `djinn.service` active. Q-PC 16
  threads, 245 GB free, cargo 1.99.1, `org.merely.djinn` and the custodian running. S-PC 8 threads, 5 GB, 100 GB
  free. Y-PC 4 threads, 7 GB, 213 GB free. R-PC did not answer.
- **Update parts that exist:** `eidetic/crates/luggage` (`luggage-ssh-publish`, `luggage-ssh-update`, commit
  `a78a49e`); Dramatis's `upgrade-linux.py`, `upgrade-macos.py`, `support/send-djinn-fleet-release.ps1`; Graphshell's
  `install-windows.ps1` and `install-linux.sh`. No resident adapter, no Graphshell macOS installer.
- **D19's rule can delete a copy in use** (L3, 2026-11-30): a copy over 48 hours old and not among its repository's
  three newest can be deleted while a build of that old commit still compiles from it. That build fails; a rerun
  checks the commit out again from `git/db` (shown in a fake cargo home). Accepted as a known risk.

- **A clean resident build, measured** (L3, 2026-11-30, `cargo test --all-features -p mere-resident --no-run
  --timings` from a clean build directory, 4 jobs, debug info off, under `house watch`): 1,365 units, 1,112 s wall,
  4,123.5 s summed unit time, 17.62 GB of build directory. The top crates by unit time: mere-resident 1,544.1 s,
  aws-lc-sys 170.4, cubecl-tile 64.1, cubecl-ir 59.3, cranelift-codegen 54.9, burn-dispatch 54.8, wasmtime-wasi 45.1,
  cubek-matmul 42.9, windows 37.2, burn-flex 35.2. mere-resident's 83 units: 43 integration tests 872.4 s, 16 bins
  348.6 s, 16 bin test harnesses 133.6 s, the lib harness 100.0 s, 6 examples 63.7 s, the lib 25.8 s. Its 60 test
  executables were 3.70 GB: the lib harness 180.7 MB, 16 bin harnesses 310.6 MB, 43 integration executables 3,209.1
  MB (0.7 to 176.9 MB, median 43.0). Per-unit times move with the machine's load (the lib harness read 100.0 s and
  then 60.1 s with no change), so only unit counts and bytes are exact.
- **What L3's two changes saved** (same dependency set throughout): `test = false` on the 15 test-free bins took 15
  harnesses (16 units at 133.6 s to 1 at 14.9 s) and 0.28 GB of executables; folding 32 integration files into
  `tests/all` took mere-resident from 68 units to 37, 1,354 s to 785 s of unit time, 395 s to 243 s wall, 45 test
  executables (3.41 GB) to 14 (1.48 GB). A clean build went from 1,365 units, 1,112 s and 17.62 GB to 1,318 units,
  917 s and 12.75 GB: 0.68 GB from `test = false`, about 4.19 GB from the fold, which also removes each test crate's
  intermediate files. The suite went from 474 s to 251 s and 203 s wall, 427 passed, 0 failed, 25 ignored, its 452
  test names and outcomes identical before and after. custody_payload stays its own target (its helper re-launches
  its own executable by test name), with the ten D28 named.
- **Prerelease carets float** (L3): a crate released at a prerelease that names its sibling with a caret
  (`^0.12.0-pre.2`) takes the sibling's next prerelease on a fresh resolve, while the family's `=` row holds the rest
  of the set back; CubeCL pre.3 and Burn pre.3 each broke Graphshell this way within hours of release (D27, D29).
- **The real cargo home was pruned once by a test** (L3, 13:07:40): an existing `house` test ran `house resolved
  record` with no `CARGO_HOME` of its own, and the new daily prune ran on `~/.cargo` before checkpoint 1 approved it,
  by D19's rule, in six repositories' checkouts. The test now points `CARGO_HOME` at a directory that does not exist.

- **T-PC's cost for Murm** (L4, 2026-12-01, `house remote`, 4 jobs, debug info off): first contact a full bundle of
  1,142,295 bytes; `cargo check --workspace --all-targets` 93.2 s and 0.51 GB; `cargo test --workspace` cold for the
  test profile 326.7 s (2 m 07 s compiling 415 crates), warm 203.4 s (4.7 s compiling, 0 crates), 2.45 GB of build
  directory by `du` (the record's 2.56 GB counts cargo's hard links twice); `cargo test -p murm-webrtc --features
  native` 80.2 s. The same workspace suite on O-PC took 437 s (3 m 40 s compiling, after a 142 s check), 2.6 GB. Most
  of a warm run is the transport lib suite, about 151 s on both hosts.
- **What an ssh drop does on T-PC** (L4): sshd does not signal a non-pty session's processes when the client drops,
  and logind's `KillUserProcesses` is unset with linger off; an attached run dies only when it next writes to the dead
  connection (cargo exited 101). The detached run (D33) finished and was fetched.
- **`native_loopback` is not in Murm's workspace run**: its `required-features = ["native"]` keeps `cargo test
  --workspace` from building it on either host, so webrtc-carrier's two wildcard tests are absent there, not ignored;
  they run under `cargo test -p murm-webrtc --features native`.

- **std drops privileges before `pre_exec` runs** (L5, 2026-12-01): a child given a uid and gid through `Command`
  has `setgid`, `setgroups(0)` and `setuid` applied by std before any `pre_exec` closure
  (`library/std/src/sys/process/unix/unix.rs:296-345`, closures at `:388`), so a closure calling `setgroups` runs as
  the target user and fails with EPERM. Tests run as a normal user never take that path; the adapter's first root run
  on T-PC did. std's own order already leaves no supplementary groups.
- **What a resident update costs on T-PC** (L5): a stripped dev build is 90.7 MB (129.6 unstripped, against Luggage's
  128 MiB cap) and takes 1,103 s to build there from a warm tree; the swap and restart took under a minute; the
  broken build's failed health check and rollback left the resident down about 67 s.

- **Whether O-PC's two updates raised a firewall prompt was not observed** (L5, 2026-12-02): asked, Mark said "Hard to
  say, since there have been so many". What was measured: 976 application filters before N+1, after it and after N+2,
  one naming `djinn.exe`; and in the firewall's log (events 2097 and 2004) from 10:55 to 11:05, rules only for
  `murm-overlay` test executables (11:02:34, 11:03:01; the worktree `murm-overlay-flip`), with `djinn.exe` appearing
  only at 10:43:06, when Mark made its rule. L2 found that a listener that raises the prompt draws a rule with no
  answer, and the log was recording in that window. Over two days the log also names many `rustdoctest*\rust_out.exe`
  doctests, so single-host tests outside L2's repositories still draw rules on O-PC.
- **The agent's `ssh-add -L` output changes while its keys do not** (L5): `ssh-add -l` listed the same two keys, each
  with a certificate, at every reading on O-PC, and the `-L` hash differed at every reading, restart or none.
  Re-issued certificates are the likely cause, not a checked one; the key fingerprints are what the check compares.

- **The development updates cost both residents services, and the checks passed them** (L5, 2026-12-02):
  - T-PC, from N+1's start at 2026-12-01 23:52:12: "resident reservoir unavailable ... written by redb 2 (file format
    v2)", since muniment refuses it and does not migrate (Eidetic b793dd1, 2026-11-13). The old resident logged the
    reservoir and the Knot route open on 2026-11-28. `reservoir.redb` is 3,686,400 bytes, last written 23:52:12.881
    (sha256 0886a764), between the old resident's shutdown line and the new one's first. Knot left the resident for a
    supervised `knot-editor` on 2026-11-08 (b925dcfc); T-PC has none installed, and the resident retries about 640
    times an hour.
  - O-PC, after N+1 at 10:58: "turnstone is not an application this device admits" 241 times, 11:05:29 to 11:42:20, and
    nowhere earlier in a log from 2026-10-23. Turnstone was not running when this was read, so whether 0ea0ef3e refuses
    it too is not known. The "native messaging JSON failed" lines start on 2026-11-26 and are older.
  - The old builds: c5387a88 is on Y-PC and S-PC, both still running it. O-PC's e8609ccb was not found in
    `%LOCALAPPDATA%\Djinn`, nor by its size within six levels of `Code/testing`, `archive`, `worktrees`, Dramatis,
    Graphshell and `C:/t`.
- **The LAN run** (L5, 2026-12-02, the lane's measurements): both residents on 0ea0ef3e, graph f538696f, paired node to
  node, no relays or hints; at 90 s O-PC's directory showed T-PC not connected, with no path, and each log's one peer
  line said `addressed=0 connected=0`. In 45 s T-PC heard 20 mDNS packets from O-PC's Windows resolver, 117 from its own
  resident and none of `_p2pandav1` from O-PC's. Why is not known, nor whether O-PC hears T-PC. T-PC's `djinn-devices`
  is from 2026-11-01 and fails against this resident, so its side was never read.

- **What the repairs assessment found** (L5, 2026-12-02; the lane's readings unless marked checked):
  - T-PC's `reservoir.redb` holds 0 records; its backup `reservoir.backup-20261202` has the same hash (checked).
  - Redb 2 stores the new builds refuse: T-PC `vault/knot/sync.redb` (6 records); O-PC `acc74007` (25) and
    `receipts/blobs.redb` (5) under the resident's data root; others outside it (a Roaming reservoir with 0 records, a
    mailbox, a moot, six Signalman files). Y-PC and S-PC: none found, and no persona wallet in custody.
  - redb's `Database::upgrade()` exists only in 2.6.x and writes v3; 4.6.0 refuses v1 and v2 (read, not run). Sealing
    (122aa889) is in 0ea0ef3e, not in T-PC's N+1; it retires plaintext, with no unsealing code.
  - The supervised program is `knot_sync_host`; "knot-editor" in the log is its label.
  - Turnstone's 241 refusals on O-PC were all against 8ce8544a. 0ea0ef3e has the same settings and has not been tried.
  - On an update where the old resident has no services report (D59), the adapter warns about configured services that
    did not open and continues (taken under Mark's standing "accept the recommendations unless there are significant
    forks"); refusing would also block Y-PC and S-PC.

- **Two causes stopped the repairs lane at the disk floor** (L5, 2026-12-02): `house watch` counts GiB, so "500 GB" is
  537 GB. A Codex session's `sem context` held 42.3 GiB of private memory for two hours; Mark approved ending it, and C:
  went from 479.3 to 513.9 GiB free while the page file shrank by about 10 GiB, so the rest is unexplained. O-PC then
  held 585 GiB of marked Cargo output; Mark approved deleting what had not been written that day.

- **`personal_facts` is red on main, with or without step A** (L5, 2026-12-02): "the persona wallet has no released
  sealing key", on O-PC with fresh and recorded locks and on T-PC. 122aa889 (2026-11-30, after L1) seals the reservoir
  and gave the sibling tests a fixture wallet (`tests/support/fixture_wallet.rs`); `personal_facts` has none. That this
  is the cause is read from the code, not shown by a run. The lane fixes the test as its own commit.
- **The box tests hung, and Windows' text services are why** (L5, the lane's runs): with text services on, 10 of 10
  single-threaded box runs failed and 10 of 20 parallel ones; off, 0 of 60. The asking thread now turns them off, and
  each box test runs in a child ended after 45 s. Whether a real prompt on the normal desktop can stall this way is
  untested.

- **`personal_facts` was red for want of a released wallet key** (L5, 2026-12-03): shown by run. With the fixture wallet
  its siblings use, it passes on O-PC and T-PC; with the child's unlock removed it fails with main's error. 122aa889 as
  the commit that turned it red is still only read from the code.
- **Cleromancy's grant on O-PC is unpinned, and its reservoir route is refused** (L5, 2026-12-03):
  - The grant's identity is empty. By the code, that happens when Windows does not give the asking program's path; why
    it did not here is not known. A Codex session was starting and closing Cleromancy for a window check at the time.
  - The seven later refusals, "not granted the resident route reservoir", come from a check that also refuses a granted
    route nothing serves, and the settings have the reservoir disabled. That this is the cause is read, not shown.

- **Code that carries old state forward** (L5, 2026-12-03, a survey by file name on each repository's main, not a reading
  of what still needs it): files named for legacy or migration work hold at least 7,600 lines, tests included: Graphshell
  5,100 (`incipit`'s resource, content and family migrations, `mere-resident`'s `reservoir_migration`), Knot 1,100, Mere
  660, Turnstone 380, Dramatis 380. Eidetic, Armillary and Murm have no file so named. Functions inside other files are
  not counted.

- **The old stores, and what went** (L5, 2026-12-03; the inventory is the lane's, sizes, dates and format bytes checked
  for all 15): no redb 2 store found is designed to hold a key, wallet or membership secret, by the code; contents were
  not read.
  - Deleted on O-PC, each matched by size, date and format first: under `Local`, `acc74007`, `receipts/blobs.redb` and six
    Signalman stores; under `Roaming/mere`, a reservoir, `mailbox.redb` and the demo moot; and `djinn.exe` from three
    `Djinn/rollback` folders. Those folders also hold vault and settings copies, which stay.
  - Deleted on T-PC: `reservoir.backup-20261202` and the old root's `acc74007` (13 records). Left for its restart: the
    reservoir (0) and `vault/knot/sync.redb` (6).
  - Not known: how a fresh personal-sync store behaves beside the old `.keys` folder, which is kept on O-PC. Sync is
    unset on both hosts.

- **What the services report shows, and to whom** (L5, 2026-12-03, read and tested): the reservoir's state, the
  resident's own routes and the granted applications by name, and meres as two counts, since a mere's route carries its
  domain (counts taken over names under Mark's standing "accept the recommendations unless there are significant forks").
  The status route is granted to the `djinn` label alone, which is not pinned: any process of the owner's account can
  claim it, and can already read the settings file. A rollback for a lost service names it on the adapter's standard
  error, which, from the code, reaches whoever sends the release.

- **An interrupted install was recovered by the next call** (L5, 2026-12-03): O-PC's first install was cut off when Mark
  stopped the coordinator's call, after the resident was stopped and before the swap. The resident was down from 06:29 to
  07:50. The journal, the rollback copy and the candidate were intact; the same command run again put the old build back,
  started it, then installed the new one. It had been run in the foreground, where a stopped turn ends it; installs run
  in the background from here.
- **A resident restart asks for no passphrase** (L5, 2026-12-03): on T-PC and O-PC the custodian held the vault unlocked
  across every restart in step E. The steps given to Mark said each host would ask twice, which was wrong.
- **A grant is pinned to one path** (L5, 2026-12-03): O-PC's log at 03:05 has Djinn refusing a Turnstone that was not the
  pinned `C:/t/cargo-targets/turnstone/debug/turnstone.exe`. A build in another folder is refused in the same way.

- **L6's list** (2026-12-03, the lane's, read from the five mains, nothing compiled): 57 pieces, roughly 880 code lines in
  group A, 1,120 in B and 6,970 in C, the C figure an upper bound. Kept on O-PC as
  `Code/testing/graphshell/long-runs-l6/2026-12-03_l6_list.md`, with its corrections at the top. Not checked: R-PC, X-PC
  and iMac-M4 (no SSH answer), the custodian folders (not readable without elevation), and T-PC's desktop state in full.
- **O-PC's wallet folder looks unused by the resident** (L6, 2026-12-03, read, not run): `Roaming/mere/identity` was last
  written on 2026-07-09. With a custodian, the resident's host takes the wallet path and ignores it
  (`custody_host/remote/resident.rs`); only an in-process host reads it. The log says the SSH agent is served by the
  custodian. Outside Dramatis, only fixtures, tests and receipt binaries were found calling the wallet functions.
  This weakens the lane's statement that removing C-D4 or C-D6 makes Mark's live wallet unreadable: it is true of the
  files, not shown of anything running. Not known: whether the custodian holds a copy of this wallet, and what it would
  need from it. C-D6 also reads Hocket's identity, Signalman's station and the `Local/personae` profile, so a fresh
  wallet alone would not clear it.

- **Turnstone's old readers and what replaced them** (L6, 2026-12-03): 18 refusals name the file and the old form. With any
  one switched off, its own test fails and the rest pass, but two switches each cover a pair of files. Read in the code,
  not run: a current build writes none of the forms I checked (tags held on the node, scroll state in `graph.json`,
  `Apparatus` in a version 2 pane file). O-PC's session was never opened, so its refusal is inferred.
- **Refused overlays** (L6, 2026-12-03, the lane's reading): on restore, a refused overlay now refuses the whole saved
  scene, through Cartography, and is no longer recorded by itself.
- **Turnstone does not resolve fresh quickly** (L6, 2026-12-03): `cargo update` for Graphshell alone stopped at a 120 s cap
  and for four repositories at 300 s. A first build with no lock sat in the resolver for over 460 CPU-seconds and,
  inferred, held up other sessions' cargo for about 11 minutes. Cause not established. Turnstone was tested on the
  versions recorded for its main (Graphshell 19b24fb6, Genet 95b61833), not on current family mains.

- **The consumer checks did not resolve offline** (L6, 2026-12-03): for Graphshell's removals, `cargo check --offline`
  of Turnstone 74908bce and Knot a47cb42 on locks restored from their notes, patched to the lane's worktree, was still
  resolving at 5 minutes (294 and 316 CPU-seconds); so was an unpatched `cargo metadata --offline` of Turnstone. Cause
  not established. In their place, a search of the four other mains found no use of any removed or renamed item.

- **Locks moved by hand instead of a fresh resolve** (L6, 2026-12-03): Turnstone's lock was pointed at Graphshell
  cefabf62 and Genet dae52cc9, and Graphshell's at Mere 1a6c44004, by replacing the recorded revision, after checking
  that no manifest those packages read had changed in between. Turnstone needed Genet's newer text-paint API from
  Graphshell main. Each built without a resolve.
- **O-PC runs 0.0.3-dev.20261203131838 (29865c8d)** (L6, 2026-12-03, measured): installed at 09:52, not recorded here
  before; its resident and adapter code are 39022065's. Earlier entries saying O-PC runs 39022065 are corrected.
- **Y-PC and S-PC can take T-PC's release** (L6, 2026-12-03, the lane's reading): `C:/t/l5r/release-tpc` (39022065)
  names no host and needs at most GLIBC 2.39; both run c5387a88 with adapter 69ea743c, both unlocked, both hold
  `"knot": null`, neither has Knot or old stores. Taken under D88 over per-host builds. The new adapter dfe00291 is
  staged in each home folder for Mark's sudo step.

- **Knot's kept forms under D88** (L6, 2026-12-04): `preview_present` stays, as it carries the anchors D80 kept
  (written 2026-10-24, after 36bdcae), and A-K1's test reads it. C-K3 gets no refusal of its own: stored operations from
  the retired writer still fold, and new ones meet the admission refusal already there. The relation and predicate serde
  defaults read today's omission of empty fields, not an older form, and stay.
- **A lane stopped at the disk floor** (L6, 2026-12-04): C: fell to 509 GiB at 01:30 under other sessions' release
  builds and `house watch` killed a Knot commit inside its hooks. prek had set the unstaged work aside and, killed, did
  not put it back; the lane reapplied it from prek's patch. Nothing was lost. The coordinator finished the commits at
  the 500 floor, removing landed lane targets when C: reached 493 GiB.

## Progress

- 2026-11-28: planned from a read-only pass (Findings); its forks were ruled (D1 to D5). Nothing is built.
- 2026-11-29: L1 landed. Graphshell a4b101c2: the two socket tests name a pipe on Windows, the inference tests
  declare their route, the resident's door sends its typed refusal (D6), the staged-inference test switches the idle
  rule off (D9), and the sync host fetches through Murm's tagged fetch (D10). Murm b5bb67c holds a temporary tag across
  `fetch_from_named` (D8; the family's `constant_time_eq@0.4.2` stopgap skip added); distillery 913e1dd reads a
  wrapped missing input as `InputUnavailable` (D8); genet 51ea15a takes quick-xml 0.42, our own holder of the 0.41
  that plist 1.10.5 left duplicated (D137; the family's wayland-scanner skip added). `cargo test --all-features -p
  mere-resident`: 427 passed, 0 failed, 25 ignored; `inference_automatic` 8 of 8 at the 1 s interval (6 of 8 failed
  before). Every fix was broken and restored: socket path, declaration, typed refusal, fast-fail on refusal, declared
  denial hellos, Murm's tag hold (4 of 4 broken), `release_reason`, the idle rule (24 h floor), the sync host's fetch.
  Left for their owners: Knot's `door_evidence.rs:146-154` fetches untagged into a 5 s collecting store; Knot and
  Turnstone clients that read `Closed` as a refusal now get `Admission(..)`.
- 2026-11-30: L2 landed. Murm 8d2bf68 (`BindIps`, `.loopback()`, a bind on `P2pandaHostPolicy`, `bound_sockets()`;
  64 test binds on loopback) and b614121 (a loopback bind turns iroh's portmapper off, D13); p2mere 0.12.2 published,
  all eleven crates (f83bb990, `IrohConfig.portmapper`, D13, D16); Graphshell 70c246df (host configs carry bind and
  mDNS; production stays wide with mDNS on, tests loopback with mDNS off; the coop and dial binds take a bind, D18)
  and e6fc1664 (`DjinnResident::open` takes a bind for its Distillery lane, D21); distillery a40dcc6
  (`ResidentSettings.bind`, `BindIps` re-exported, D17); Turnstone a9ed6e38 (its one `ResidentSettings` literal, D20).
  Counted runs, firewall count with paths and events beside a 100 ms socket sampler, each with a TCP-probe and
  wide-UDP-probe control in the same run (D11): Murm `cargo test --workspace` 301 passed, 0 failed, 12 ignored, 0 new
  rules, 0 wide sockets (47 before b614121); `cargo test --all-features -p mere-resident` from a fresh resolve of
  mains, 427 passed, 0 failed, 25 ignored, 936 rules before and after, 0 wide sockets in 6,619 samples (40 before
  distillery's change), controls 936 to 938. The wildcard default is pinned
  (`a_real_run_binds_the_wildcard_by_default`); tests that keep a wide bind or mDNS are ignored on Windows by name with
  their home (Murm: `a_default_bind_listens_on_every_interface`, the two mDNS binds, seed_residue's three mDNS shapes,
  webrtc-carrier's two wildcard tests; Graphshell: the two two-instance mDNS tests). Every fix was broken and
  restored. Notes for owners (D5 (11)), unedited: Knot `examples/k2_peer.rs:171`, `:258`,
  `examples/knot_publish_peer.rs:107`, `:220`, `src/publish_host/tests/connections.rs:78`, `:83`,
  `src/resident/operations.rs:171`, `tests/knot_residue.rs:260`, knot-sync `src/knot/sync.rs:4182`, `:4187`;
  Turnstone `ports/graphshell/src/bin/g5_peer/connect.rs:51`, `serve.rs:43`, `h6_transfer_peer/destination.rs:83`,
  `source.rs:165`, `h7_sync_peer.rs:108`, `src/place/lanes/join_live.rs:50`, its three lane tests (`:166`; `:54`,
  `:275`; `:39`), `src/publish_service.rs:238`, `src/share_reader_service.rs:154`. Murm's clone has no hooks
  installed (`prek install` once). C: fell to 386 GB free during the lane; D19 pruned 691 old git checkouts, and it
  ended at 834.
- 2026-11-30: L3 landed. Eidetic 67044ec (Luggage drops `dirs`, D26) and 71e019c (`house` 0.0.11: `house watch`
  with kill-on-close on Windows, `house checkouts prune`, the daily prune in `house resolved record`; D19, D22, D23,
  D25), the installed `house` rebuilt from main; Graphshell 72d942aa (dirs-sys from the `mark-ik/dirs-sys-rs` fork
  with windows-sys below 0.62, cubecl-core and cubecl-ir held to pre.2, 5de10a4e's two stopgap skips dropped; D26,
  D27), 46b235db (`test = false` on 15 bins, D5 (6)), 9f0d1f37 (32 integration files in one harness, D28). Every
  commit's hooks ran under `house watch` and left no second build directory. Controls: a stand-in `cargo.exe` outside
  the watch survived a triggered stop while the watched tree and its grandchild ended; killing `house watch` alone
  ended its tree (D25); the prune took exactly the expected copies in a fake cargo home and a deleted checkout came
  back on the next build; six break-and-restore pairs. No baseline runs (D5 (5)). Measurements in Findings. Left: the
  next lane's summary shows the saving in its own seconds and GB; Graphshell main is red on a fresh resolve until the
  Burn pre.3 move (D29), which is next; Mere, Knot and other repositories reaching dirs-sys need the same patch row
  when their bans hook meets windows-sys 0.101; host's cubek-matmul 0.3.1 patch row is unused (the graph has 0.4.0-pre.2).
- 2026-11-30: the Burn pre.3 move (D29) landed. seiche 552ee68 (conatus, numen and seiche on Burn 0.23.0-pre.3 and
  CubeCL 0.12.0-pre.3; conatus reads CubeCL's renamed `in_use_bytes`), distillery 6a77e3a (every pre.2 row to pre.3;
  burn-remote's patch rebased three-way onto pre.3, its whole delta kept; the cubecl-macros tag rows and the
  mark-ik/cubecl fork rows gone, since crates.io CubeCL pre.3 compiles the probe for wasm32, a compile only; the
  remote fixture reads the renamed memory fields), Graphshell b0c9f6ed (D27's cubecl-core and cubecl-ir patches and
  the unused cubek-matmul 0.3.1 patch removed; no source change). Each was red from a fresh resolve before and green
  after: distillery `cargo test --workspace --all-features` 627 passed, 0 failed, 34 ignored, burn-remote's own suite
  187, 0, 5 (its websocket tests run for the first time); seiche 474, 0, 18; `cargo test --all-features -p
  mere-resident` 427, 0, 25. `cargo tree -d` shows no Burn, CubeCL or cubek duplicate in any of the three; the
  parking_lot pair is on the watch lists (D30); isometer-lens's Burn 0.22.1 is not in Graphshell's graph. The lane's
  spend, the first after L3: distillery about 2,249 s and 18 GB, seiche 756 s and 6.0 GB, Graphshell 2,204 s and 16
  GB (a check, then a 1,002 s compile and about 228 s of tests, in L3's 203 to 251 s), with no baseline runs; not a
  controlled comparison, since other sessions built on the machine meanwhile. Mere's upstream ledger item 15 (the
  CubeCL wasm bug the fork carried) is fixed upstream.
- 2026-12-01: L4 landed. Eidetic 93e0a90, 9646ee2 and 4d24a32 (`house` 0.0.12: `house remote`, a git bundle of a
  clean branch, full on first contact and incremental after, into a standing clone at `~/lanes/<repo>` with its build
  directory at `~/lanes/build/<repo>`, run under the host's `house watch`, a `house-remote-v1` JSON record with every
  test by name; the host run detaches into its own session holding the run lock, and `house remote fetch` collects a
  record after a drop; D31, D33), installed on O-PC and T-PC; T-PC's standing trees set up (D24). Controls: a dirty,
  unknown or detached branch refused before anything is sent, a held run lock and a short bundle refused, the host's
  `git clean` and each refusal broken and restored; a client killed 12 s into a 60 s run, the host run finishing, a
  second run refused meanwhile, `fetch --wait` returning the full record; the detach broken, the run dying with the
  connection. Murm from an unpushed branch (02f0a8c, never pushed) on T-PC: 304 passed, 0 failed, 9 ignored, cold and
  warm identical test for test; against O-PC's 301, 0, 12, 310 of 313 tests agree, the three that differ being the
  `cfg(windows)`-ignored `a_default_bind_listens_on_every_interface` and the two mDNS binds, all `ok` on T-PC;
  seed_residue's three mDNS shapes ran there; murm-webrtc with `native` 68 passed on T-PC, 66 identical to O-PC, the
  two wildcard tests `ok`. `djinn.service` kept MainPID 9402 and its start time throughout. T-PC 350 GB free, `~/lanes`
  3.0 GB. For Murm's owner: `native_loopback::a_sustained_transfer_crosses_the_water_marks_on_a_dedicated_thread`
  failed once in seven runs on a busy O-PC ("the low-water mark never released the sender", `:334`), passing 5 of 5
  alone and on T-PC.
- 2026-12-02: L5's Linux leg landed. Eidetic 3c38baf (Luggage's receiver serves allowlisted products from a policy
  directory, the product named in `SSH_ORIGINAL_COMMAND`, a request naming none going to the default; D38); Dramatis
  ab27368 (fleet enrollment forces the dispatcher, and `redirect-fleet-updater.sh` moves an enrolled host, restoring
  the old command on any failure); Graphshell b724afa2 to 5c5f755f (the resident reports version, commit and
  dirtiness, D41; the `djinn-resident-upgrade` adapter, Linux arm, D40; dev release scripts, D36, D39; stripped dev
  builds, D45; owner commands spawned without a `pre_exec` setgroups, Findings). Mark made the development key
  (36A891D498978EE9) and ran two sudo steps on T-PC: the receiver swap, redirect and first enrollment, whose last step
  failed on the setgroups EPERM and undid itself but for the adapter's lock; then the clean-up and re-enrollment with
  the fixed adapter. Through Luggage on T-PC, Mark's pushes took the installed resident from 0.0.2 (c5387a88) to
  0.0.3-dev.20261201094908 (b41979d2, reporting its version and commit over `--resident-status`), and a deliberately
  broken 0.0.3-dev.20261202050229, which exits after `started`, was refused with "the previous resident was
  restored", the resident back at N+1. The custodian (MainPID 2541), the agent and the vault files kept their
  fingerprints at every step; the agent holds no identities, so its check shows only that it answers. The dispatcher
  checks with the fleet operator key: the custodian's current release refused as not newer before and after the
  redirect; an unlisted product refused by the allowlist after it; the broken-allowlist control in Luggage's tests.
  T-PC's protected feed now holds the broken release as published, so later pushes must be newer. Left: Y-PC and
  S-PC (D43, D46), then Windows (D34) and macOS (D37).
- 2026-12-02: Y-PC and S-PC moved to the dispatcher and took the resident's development product (D43, D46).
  Graphshell c9de4586 first repaired main, which a fresh resolve had broken: netrender fe9f85905 added
  `SceneOp::BoxShadow` and `cambium-embed`'s exhaustive match stopped compiling (D20; whether BoxShadow's blur values
  need device scaling is left to netrender's owner in the commit message); a9350b22 made the adapter count any agent
  reply as answering and refuse to install while the resident is locked (D48; a control swapped a locked fake
  resident with the refusal off). Mark made S-PC's resident folder 755 (D47) and ran one sudo step on each host: the
  receiver swap to 3d9a9397, the redirect, and enrollment with the D48 adapter (69ea743c), each reading its resident as
  0.0.2; a third replaced T-PC's adapter with the same build, keeping the old one. No resident restarted; custodians,
  agents and vault state kept their fingerprints (S-PC's agent certificate was re-issued meanwhile, its key the same).
  The dispatcher checks on both hosts: the custodian's current release refused as not newer, an unlisted product
  refused by the allowlist, the resident's product answering. Left: no release has gone to Y-PC's or S-PC's residents
  (each needs its own dev build); T-PC's feed still holds the broken N+2 as published; the Macs keep the one-policy
  command until the macOS leg; then Windows (D34) and macOS (D37).
- 2026-12-02: L5's Windows leg landed in code, with its LAN condition unmet and two residents short of services.
  Eidetic f8e48aa and 4601ed5 (Luggage's receiver on Windows); Graphshell bf8f2227 to 0ea0ef3e (the adapter's Windows
  arm, the Windows dev release scripts, and the tests D57's controls asked for). O-PC went from e8609ccb to
  0.0.3-dev.20261202122021 (8ce8544a), a broken 0.0.3-dev.20261202133252 was rolled back, and both O-PC and T-PC then
  took 0.0.3-dev.20261202163303 (0ea0ef3e) through their own routes. O-PC's firewall: one rule names `djinn.exe` (Mark's,
  D5 (10)); filter counts 976 and later 988 unchanged across each update, and none drawn by `djinn.exe`. Custodians, vault
  files and agent keys unchanged. The LAN run failed (D60) and its settings were restored byte for byte. Corrects the
  entries above: T-PC's N+1 and O-PC's were reported good on version, readiness and files alone, and both had lost
  services (Findings, D58, D59). Next: the repairs, then the LAN probe, then macOS (D37). Nothing goes to Y-PC or S-PC
  until the repairs land.
- 2026-12-02: the repairs' step A landed as Graphshell 446aa9c8 (D62): Djinn's confirmations show what they ask, or are
  refused. Seven controls went red on the final code. Hooks passed on the commit before its rebase; the 8 unit and 5 box
  tests passed after it. On T-PC 373 passed and `personal_facts` failed. Not installed anywhere, and not run on a Mac.
  Next: the path (D68) and `personal_facts`, then step B (D65).
- 2026-12-03: the rest of the prompt's fix landed (D68), Graphshell 2c8aa6d9, and the `personal_facts` fix, e74331e1.
  The prompt names each platform's pin, and a pin for another platform no longer reads as one. Six controls went red and
  the restored runs passed. Hooks passed before the rebase onto 18db3974; after it 14 unit tests, 5 box tests and
  `personal_facts` passed on O-PC. On 5a3a451b, before the rebase, T-PC passed 377 and O-PC's mere-resident default suite
  passed, the known `cambium-dialog` doctest failing. Not installed anywhere, and not run on a Mac. Next: step B (D65).
- 2026-12-03: step B stopped before any code: the lane found the converter breaks the convergence set, and Mark dropped it
  (D70). No real store was touched. Next: the list of old stores and old-state code to let go, then steps C to E as that
  leaves them.
- 2026-12-03: the old stores that could go without a restart are deleted (D71), step C is dropped (D72), step D is cut to
  D59's core (D73), and L6 is added (D74). Next: step D, then E, then L6, the LAN probe and the macOS leg.
- 2026-12-03: step D landed as Graphshell 39022065 (D59, D73): `--resident-status` reports services, the adapter rolls
  back a build that lost one when both report, and a failed install leaves the kept binary alone. All twelve controls
  went red on each of O-PC and T-PC, and the restored runs passed; the hooks passed. At that commit: adapter 25 on O-PC and
  24 on T-PC, mere-resident's unit tests 350 and `resident_status` 8 on both, `--test all` 69 on O-PC. O-PC's controls ran
  before the branch moved onto e5924822. Not run: macOS, a systemd install as root on Linux, the real `djinn` with an open
  reservoir. Both hosts' releases are built and signed at 0.0.3-dev.20261203065235, neither installed. Next: step E, with
  Mark at each host's unlock prompt.
- 2026-12-03: step E is done, but for Mark's answers at the prompt. T-PC and O-PC run 0.0.3-dev.20261203065235 (39022065),
  each with the new adapter (T-PC's put in by Mark's sudo step). Services were not compared on T-PC, as the old resident
  had no report; O-PC's message was not captured. T-PC: reservoir open on a fresh store, eight routes open, `turnstone`
  and `personae-vault` granted, Knot's record and retries gone. O-PC: reservoir off by its settings, seven routes open, no
  application granted. The settings were saved as `default.json.before-step-e` and the files D61, D71 and D75 name are
  gone. Both list the agent keys they did before; T-PC's lists none. O-PC's firewall has 1,008 application filters, one
  naming `djinn.exe`; 988 at the last recorded reading, with the newest rule change in the log on 2026-12-02 at 23:16,
  before this step. Y-PC and S-PC untouched. Next: Mark's answers for Turnstone, Cleromancy and isocosm, then L6.
- 2026-12-03: L6's list is in, and Mark ruled D77 to D79; the custody readers are open. Deleted after matching file
  counts: 4,579 files in `Roaming/mere/sessions` (mostly old embedded-browser profiles), 7 in `Local/mere`, 22 in
  `Roaming/graphshell/graphs`, and T-PC's `graph.json`. The three seeds in `Roaming/graphshell/identity` hash the same
  after; the other seeds and the wallet are still there. Step E's remaining answers: `isocosm` was granted at 07:53 and
  `cleromancy` at 08:07, per the resident's log; Turnstone has not asked. Cleromancy is refused the reservoir route, as
  O-PC's reservoir is off by owner setting. Next: the L6 removals, Turnstone first.
- 2026-12-03: the Turnstone removal landed as Turnstone 74908bce, 16 commits (A-T1 to A-T12, B-T1, and three old readers
  not on the list: `ScopeBookmark`'s bare anchor, the `Steward` pane tag and two retired pane kinds, under D70 and D74). Its
  suite exits 0: 1,613 library tests and six in `mcp_over_resident`, of which two had been failing on main since
  Graphshell 122aa889 sealed the stored changes; they now open them with the fixture's keys. Built on Windows only, default
  features; no headed run. `peers` and `peer-tests` were not compiled. Next: Knot.
- 2026-12-03: the Knot removal landed as Knot a47cb42 (A-K1 under D80, A-K2 under D81, recorded in Knot's retention plan
  as its D5). `knot-desktop`'s suite exits 0: 377 library tests, 9 in the binary, 70 integration. On the base it had
  exited 101 on `continuous_edits_flush_before_typing_stops`, a timing test that failed in two of five runs and was not
  touched. Not run: Knot itself, `knot-editor`'s own tests, other platforms. Knot still reads the `wide` appearance key
  that `measure` replaced on 2026-09-29; it was not on the list. Next: Graphshell.
- 2026-12-03: the Graphshell removal landed as Graphshell 5639704d, seven commits under D77: A-G2, A-G6 and C-G1 go;
  A-G1, A-G3, A-G4 and A-G5 refuse the old form by name and leave the file. `LEGACY_CONTENT_ORIGINS` and
  `LegacyContentOrigin` moved to `graph/resource_content.rs`. Five suites (mere-resident, incipit-session, incipit-graph,
  cambium, tabard): 1,703 passed, 0 failed, 26 ignored (base 1,735; 39 tests removed, 7 added); each refusal, switched
  off, failed its own test alone. Turnstone and Knot were not compiled against it (Findings); no other main names
  anything it removed. A-G1's refusal guards `load_settings`, which nothing in the five repositories calls; A-G3's old
  form ended before Knot first saved history, so Knot holds none. Not run: any Graphshell binary, other crates' suites,
  other platforms. The suite's `embedded_reservoir_validation` drew two more inbound rules on O-PC at 16:46. Next: Mere
  C-M2 and C-M3, then Dramatis C-D1 and C-D2.
- 2026-12-03: the old-session and pre-L7 removals landed (D78, D82 to D87): Graphshell 3bb52198 and cefabf62, then
  Turnstone 0b75a956, Mere 1543ed4b8 to 1a6c44004 (its engine-split D252, D260, D269 and D273 carry the override), and
  Graphshell 05d5e95e. Old translated sessions, pre-L7 stores, journals, codicils and signed events, and assertions with
  no asserter are refused by name; each refusal was switched off and failed its own test. Turnstone root lib 1,613 and
  port lib 282 passed (its `codicil_grouping` receipt regenerated); Graphshell incipit-session, incipit-graph and
  mere-cartography 720 passed against Mere main; Mere 272 passed. D88's standing answer covers the rest of L6, D89's
  deletions are done, and Y-PC and S-PC wait on Mark's adapter step. Next: the remaining L6 pieces under D88.
- 2026-12-04: the Turnstone, Knot and Dramatis pieces landed under D88: Dramatis d8c8938 (C-D1, C-D2; rebased over
  custody D10, 571 passed across sporran, castellan and djinn-custodian), Turnstone 9890e522 (its call to Mere's
  `adopt_legacy_identity` becomes a refusal; C-T1; root lib 1,608 passed, the one failure passing alone), Knot f8ee00e
  (B-K1, B-K2, the `wide` key, C-K1 to C-K5; knot-editor and knot-sync 208 passed, 3 failing on main as before;
  knot-desktop 458 passed). Each refusal was switched off and failed its own test. Graphshell's `--evidence-root`
  pass-through is now refused at run time. Next: the Graphshell and Mere pieces, B-G5 and C-M1 included.
- 2026-12-04: L5's update route withdrawn (D90). Graphshell df4c9427 deletes `host/ports/resident-upgrade`,
  `host/ports/mere-resident/release/` and the Luggage dependency; nothing was compiled for it beyond the commit
  hooks. The tag `save-2026-12-04` (ef0e387a) holds the tree before.
- 2026-12-27: Graphshell's remaining L6 pieces merged from `long-runs/l6d` under D88 (B-G1 to B-G5, C-G3, C-G4, C-G5
  as reshaped): each old form is refused by name and left as it is. The version 1 fold record is not among them: fold
  records moved to Scenograph's `mere-curation` on 2026-12-21, which still migrates them. Read before the merge, by file
  name and header: T-PC's personal-sync blob store of August has no migration marker, so that lane is refused there; no
  other host showed a live store in an old form, though Q-PC's sync events were not read.
- 2026-12-28: The version 1 fold record is refused by name in Scenograph's `mere-curation` too, which finishes B-G3.
  Asked whether to refuse it or keep converting it, given that any old fold records would stop loading, Mark answered
  "Refuse them" (applies D88). A text search of the saved application data on O-PC, T-PC, Y-PC, Q-PC, X-PC and the M4
  found no fold records; compressed or encrypted stores would not show in it.
