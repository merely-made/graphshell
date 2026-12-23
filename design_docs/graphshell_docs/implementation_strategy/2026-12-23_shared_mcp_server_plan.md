# Shared MCP server: one door for outside agents, for every application's route

**Status (2026-12-23):** plan. D1 ruled. No code has moved.

**For:** one MCP server that lets an outside agent (Claude Code, Codex) read
and act on any application route its owner allows. It lives in Graphshell's
host workspace, so Turnstone, Signalman, Knot and the others share it.

**Not here:** the test that an outside agent works the household station,
which stays in Distillery's
[station agent plan](https://github.com/merely-made/distillery/blob/main/design_docs/implementation_strategy/2026-11-29_station_agent_plan.md)
P4; Djinn's admission of applications (Armillary, `mere:capability-door`);
agents reaching out to other MCP servers
(`mere/design_docs/mere_docs/implementation_strategy/2026-06-26_mcp_native_graph_plan.md`).

## Decisions

- **D1. The shared server's plan and home are Graphshell (Mark,
  2026-12-23):** he asked whether the server, since it "would apply to other
  stack apps", should be "something like a mod or a graphshell-enabled
  component (what with the wasm)? or idk". Told that an agent harness starts
  the server as its own program, that a mod needs a host around it, and that
  a native library in Graphshell fits, with the wasm side being the
  applications and mods that publish actions; then asked whether to move the
  plan here, partly reversing `mere:engine-split D23`: "sure".

  Links: draws on mere:capability-door D27, distillery:station-agent D16 · amends mere:engine-split D23, mere:engine-split D82 · summary The MCP server is a shared native library in Graphshell's host workspace; Turnstone keeps the reference host and whatever launch policy is its own.

## Constraints

- The server holds no key and mints no grant. Djinn admits it by app id and
  route, and the route's owner judges each action.
- It links no Retinue crate. The 2026-10-24 ruling that an agent harness
  links no retinue or LXMF still holds; a station is reached only through
  its Graphshell route.
- Graphshell's contract root depends on nothing in Mere, so the server goes
  in `host/`, not `crates/`.

## Phases

### S1. The server moves
`graphshell-mcp` and its tests move from Turnstone to
`host/crates/graphshell/graphshell-mcp`.
- Done when: Turnstone's copy is gone; the moved tests pass, including the
  one over the resident (`turnstone/tests/mcp_over_resident.rs`), which can
  sit beside `mere-resident` again; `mere-mcp` builds from Graphshell with the
  same flags; and Turnstone's UI snapshot option has a stated home.

### S2. Published choices
An action that carries an input form is sent through that form
(`distillery:station-agent D16`).
- Done when: the server composes the payload with
  `ActionFormV1::compose_payload_json`; `mere_actions` gives the agent the
  form's `values_schema`; a value outside the offered choices is refused by
  name; and an action the server was never coded for is accepted by a fixture
  route through its form alone.

### S3. Mere's own actions leave the generic part
The typed table (`payloads.rs`) becomes something the program using the
library supplies.
- Done when: the library builds without `mere-overmap` or `eidetic`; the
  `mere-mcp` program supplies the table and every action it sends today still
  works; and an action with neither a form nor a table entry is refused, as
  `mere:engine-split D232` requires.

### S4. Agents are marked and kept to their routes
`mere:capability-door D27`, as amended by `distillery:station-agent D17`.
- Done when: the owner can mark an application as an agent when allowing it;
  the resident closes `retinue/` to agents in its running configuration, not
  only in tests; an agent is refused such a route with the typed reason; and
  the station's route opens to an agent only where the owner granted it.
- Owner: the resident here, over the check Armillary already has.

## Open forks

- **Free text.** Forms hold only exact choices, so notes and graph edits need
  S3's table. Whether forms grow a text field is a change to chirograph.
- **Telling two agents apart.** Claude Code and Codex would run the same
  program under different app ids (F3). Whether that matters, and what would
  separate them, is unanswered.

## Findings

- **F1 (2026-12-23).** The server is generic except for two parts:
  `payloads.rs`, which names 22 intents (most of them Mere's) and their types, and `uxtree_snapshot.rs`, which serves a Turnstone UI export. Its
  other dependencies are chirograph, sceno, scenotime, Ostiary and this
  repository's `graphshell-door`. Read at Turnstone `6abb43d`.
- **F2 (2026-12-23).** `mere_actions` already shows each action's
  `input_form`, but `mere_invoke` ignores it and refuses any intent absent
  from the table (`src/tools.rs`, `src/payloads.rs`).
- **F3 (2026-12-23).** Djinn can tie an app id to a program: a macOS
  signature, a Windows image or a Linux launch
  (`armillary/crates/djinn/src/door/app_admission/identity.rs`, Armillary
  `fcff9f9`). A grant with no such pin is development mode, where the declared
  id is trusted. The resident's consent prompt pins only a Windows image
  (`host/ports/mere-resident/src/applications.rs`, `pin`). A pin names the
  program, so it does not separate two harnesses running the same one.
- **F4 (2026-12-23).** The agent mark and the closed-route check exist in
  Armillary, but `close_to_agents` has no caller outside tests, and the
  resident's consent always writes `agent: false`. Read at Graphshell
  `669a663` and Armillary `fcff9f9`.

## Progress

- **2026-12-23:** plan written. No code changed.
