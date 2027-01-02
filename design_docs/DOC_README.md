# Graphshell design docs: index

This is the canonical index of this repository's active design documents (`DOC_POLICY.md`, core section 6).

## Working principles

- Read this file first, then [`DOC_POLICY.md`](DOC_POLICY.md), before starting work (core section 10).
- The documents below moved here from Mere on 2026-11-11 as they were (engine split D107, D110, D111). The toolkit documentation moved to Cambium on 2026-12-14 and the Scenograph area to Scenograph on 2026-12-21. The Graphshell area is still unrevised; its relevance review is pending.
- On hosts, guests, endpoints, carriers and nesting, [the hosting contract](graphshell_docs/technical_architecture/2026-12-06_hosting_contract.md) governs; correct a document that disagrees with it rather than the contract.
- [The stack component plan](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md) applies the fourth architectural commitment in `mere/design_docs/doctrine.md`. Require WIT for independently replaceable services, including native ones. Prefer it for joint releases when a second assembly benefits at unchanged direct cost and semantics. Self-contained portable first-party features execute as `.wasm` / host-verified `.cwasm` components on minimal floor worlds across products, keeping native WIT providers beside in-process truth and as a JIT-less native build fallback ([portable application components](graphshell_docs/technical_architecture/2026-12-31_portable_application_components.md)). [Binding retirement](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#how-the-two-crates-were-retired) records the removal of `script-wire` and `script-witgen`. Use `wrpc` only for native qualification; ordinary providers and guests stay independent.
- For [native data bindings](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#native-data-bindings-d14-and-d15) choose `graphshell-endpoint/values` or plain `settings-wit`. Domain conversion, component crossings and native byte budgets are opt-ins. Keep WIT fields and cases in the owner's contract, not in a local emitter.
- [Large results](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p6-carry-large-sealed-results-safely) have separate budgets for delivery, private staging and opening the envelope. Check declared lengths before allocation. Keep a local check specific to its transfer shape; arbitrary value layouts belong to the upstream binding. For typed Chirograph reads, keep strict CBOR validation in the codec and distinguish invalid bytes from a valid item rejected by Serde.
- [Owners publish durable meaning](graphshell_docs/implementation_strategy/2026-12-14_command_surfaces_plan.md#c1b-publish-meaning-once). [Chirograph vocabulary](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p6a-self-contained-projection-vocabulary) belongs to a single keyframe or diff. Never save its numbers as command or target identities. Check the current offer, subject and authority at use.
- [Conformance](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#how-the-two-crates-were-retired) uses the same upstream data filter as the product. Keep independent codec comparisons and compile the coverage output. A matching encoding alone does not check delivery, cancellation or release.
- Documents cite Mere's documents by path, in the form `mere/design_docs/...` (core section 5). `PROJECT_DESCRIPTION.md` does not exist yet.
- Toolkit architecture, controls, tests and licensing: `cambium/design_docs/DOC_README.md` and `cambium/LICENSES.md`. The [completed repository split](archive_docs/2026-12-14/2026-12-13_cambium_split_plan.md) records the ownership boundary.
- **The application is an inspectable graph** ([pane-workspace D15](graphshell_docs/implementation_strategy/2026-12-19_pane_workspace_plan.md#w0a-the-application-is-an-inspectable-graph)). Let a person trace a published part to its definition, inputs, uses and available edits. Use the same definitions in the running interface, on the canvas and in the source editor. Keep execution, disclosure and writes with their owners. [User data can shape the application](graphshell_docs/implementation_strategy/2026-12-19_pane_workspace_plan.md#w4c-let-the-graph-shape-the-application) under reviewed rules (pane-workspace D16). Keep the resulting tools and connections distinct from the saved definition.
- Keep interface composition and binding rules in Graphshell. Cambium owns the shared controls and editors. A standalone app can use those controls with its own catalog and settings owner (command-surfaces D39).
- Scene contracts, layout and the shared view: `scenograph/design_docs/DOC_README.md`. The engine plan, the occurrence pins plan and the two scene contract notes live there; cite their decisions as `scenograph:<key>`.

## Index of active documents

### Design (`graphshell_docs/design/`)

- [gloss_navigator_design](graphshell_docs/design/2026-06-07_gloss_navigator_design.md): the Navigator: one summary surface across scope and form factor; the swatch as a portable primitive with a variant library.
- [graph_roster_and_frame_taxonomy](graphshell_docs/design/2026-06-07_graph_roster_and_frame_taxonomy.md): the graph roster and the surface and frame taxonomy. Section 2.1 describes named collections. Section 9 carries what the archived pane UX brief deferred.
- [subgraph_derivation_from_selection](graphshell_docs/design/2026-06-13_subgraph_derivation_from_selection.md): select, reveal latent edges, read the shape, crystallize. The shape classifier is unbuilt.
- [scope_model_reconciliation](graphshell_docs/design/2026-06-27_scope_model_reconciliation.md): decision record reconciling the scope and subgraph model: one Navigator, scoped.
- [swatch_primitive_design](graphshell_docs/design/2026-06-27_swatch_primitive_design.md): the swatch as the fourth graph primitive: shared truth against per-instance curation, cells as edges, templates.
- [node_card_summoning_design](graphshell_docs/design/2026-07-01_node_card_summoning_design.md): nodes against cards, and how cards are summoned. The gnode rename landed 2026-07-02.
- [one_state_n_windows_design](graphshell_docs/design/2026-07-05_one_state_n_windows_design.md): windows as projections of one state. Steps 1 and 2 landed; the forest DOM and portable tiles are open.
- [pool_design](graphshell_docs/design/2026-11-08_pool_design.md): **P1 to P6 ruled 2026-11-08**; a droppable Selection swatch used as a clipboard.

### Implementation strategy (`graphshell_docs/implementation_strategy/`)

- [I2P release receiving and web serving in Djinn](graphshell_docs/implementation_strategy/2026-12-30_i2p_release_holder_plan.md): **built on branch `i2p-in-djinn`, not merged, 2027-01-02**. Shared embedded or external SAMv3 I2P router with healthy backoff reset, unassociated holder and web destinations, address-hiding web rule, and `mi2p1.` publishing in `mere-resident` and `release-gateway`.
- [Personal Meres in applications](graphshell_docs/implementation_strategy/2027-01-01_personal_meres_plan.md): physical mesh verification, app selection, links and joint tools.
- [Common authoring components](graphshell_docs/implementation_strategy/2026-12-29_common_authoring_plan.md): typed authoring worlds, scoped proposals and owner outcomes.

- [Checking what a save changes](graphshell_docs/implementation_strategy/2026-12-25_domain_change_check_plan.md): **C1, C2 and C4 built, 2026-12-25**. An application's validator is given the records a save changes and those they name, instead of the whole domain, so a shared domain has no 16 MB limit.
- [Document parts in Map and Co-op](graphshell_docs/implementation_strategy/2026-12-24_document_parts_plan.md): **D1–D25 ruled, in progress, 2026-12-26**. Expand documents across formats, clip selections and contribute reviewed material to invited collections. [Implementation handoff](graphshell_docs/implementation_strategy/2026-12-24_document_parts_plan.md#implementation-handoff).
- [Graphshell applications and the pane workspace](graphshell_docs/implementation_strategy/2026-12-19_pane_workspace_plan.md): **in progress, 2026-12-31**. Modular workspace, source-based views, inspectable application graph, influence trails, tools derived from data and the [path from Turnstone customization to canvas authoring](graphshell_docs/implementation_strategy/2026-12-19_pane_workspace_plan.md#w8a-author-an-application-on-the-canvas). Incipit reads and preflights definitions and runs linear workflows. W7–W8 cover installation, authoring, sharing and recovery.

- [large_maps_plan](graphshell_docs/implementation_strategy/2026-12-23_large_maps_plan.md): **in progress, 2026-12-23**; maps of 10,000 to 100,000 pages: the graph names what changed, the canvas patches what it keeps, a resting map reads no positions, and `gpu-nodes` draws without GPU physics.
- [shared_mcp_server_plan](graphshell_docs/implementation_strategy/2026-12-23_shared_mcp_server_plan.md): **plan, 2026-12-23**; the MCP server moves here from Turnstone as one shared library, sends form-bearing actions through the form a route publishes, and keeps agents to the routes their owner allows.
- [virtualized_editor_plan](graphshell_docs/implementation_strategy/2026-07-09_virtualized_editor_plan.md): **partly built**; Knot's editor over Cambium's arrangement and Sprigging's `VirtualWindow`. Editable folds and live editing are open.
- [appearance_plan](graphshell_docs/implementation_strategy/2026-10-28_appearance_plan.md): **backlog cut 2026-10-28**; Tabard themes and typography.
- [device_pairing_plan](graphshell_docs/implementation_strategy/2026-10-28_device_pairing_plan.md): **backlog cut 2026-10-28**; pairing by key.
- [diagnostics_and_accessibility_plan](graphshell_docs/implementation_strategy/2026-10-28_diagnostics_and_accessibility_plan.md): **updated 2026-10-29**; diagnostics, observations, accessibility and causal references.
- [djinn_test_harness_plan](graphshell_docs/implementation_strategy/2026-10-28_djinn_test_harness_plan.md): **backlog cut 2026-10-28**; the harness's H4 remainder, H5 and H6.
- [dynamics_grammar_plan](graphshell_docs/implementation_strategy/2026-10-28_dynamics_grammar_plan.md): **backlog cut 2026-10-28**; dynamics binding, replay, the field runtime and field authoring.
- [family_update_resident_plan](graphshell_docs/implementation_strategy/2026-10-28_family_update_resident_plan.md): **backlog cut 2026-10-28; update phases withdrawn 2026-12-04 (long-runs D90)**; the resident's remaining acceptance receipts.
- [meaning_feature_plan](graphshell_docs/implementation_strategy/2026-12-07_meaning_feature_plan.md): **landed 2026-12-07**; the Meaning channel, canvas search and the similarity bridge behind a cartography `meaning` feature, so `canvas` no longer pulls in esp.
- [mod_projects_plan](graphshell_docs/implementation_strategy/2026-11-25_mod_projects_plan.md): **plan, 2026-11-25**; wasm mod projects: admission, install records, the build adapter, reload, authoring.
- [Wasm components and application platform tests](graphshell_docs/implementation_strategy/2026-12-17_wasm_components_plan.md): **W1 to W5 landed; W6 to W10 in progress, 2026-12-23**. [Run a WASI program or service](../host/crates/script/wasi-host/README.md), from the command line or in a native pane. [Run the official WebAssembly, component and WASI suites](../host/crates/script/wasm-tests/README.md) against our hosts. Turnstone registration, HTTP middleware and browser qualification remain open.
- [Component contracts across the stack](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md): **in progress, 2027-01-01**. Owner packages, direct native calls, first-party portable components, Armillary service bindings, the [projection 1.4 and host memory plan](graphshell_docs/implementation_strategy/2026-12-29_stack_components_plan.md#p6a-self-contained-projection-vocabulary), RPC, large results, host integration and retirements. [Admitted carriers and the large-graph comparison](../host/testing/service-carrier/README.md) are opt-in.
- [Script identity](graphshell_docs/implementation_strategy/2026-12-22_script_identity_plan.md): **landed, 2026-12-23**. Scripts, command packs and Wasm components are identified by checksum, SHA-256 by default, so a change can be traced to what made it; updates and managing what is installed.
- [Commands, readings and customizable surfaces](graphshell_docs/implementation_strategy/2026-12-14_command_surfaces_plan.md): [composable interfaces and Inspect → Customize](graphshell_docs/implementation_strategy/2026-12-14_command_surfaces_plan.md#c6e-composable-interfaces), shared operations and observations, context and input bindings, widgets, coordination, mod surfaces, [commands and workflows from History](graphshell_docs/implementation_strategy/2026-12-14_command_surfaces_plan.md#c8a-make-a-command-from-history), nested programs and the [Turnstone zoom dial acceptance test](graphshell_docs/implementation_strategy/2026-12-14_command_surfaces_plan.md#c6b-zoom-dial-acceptance).
- [scene_depth_plan](graphshell_docs/implementation_strategy/2026-12-16_scene_depth_plan.md): **plan, 2026-12-16**; flat scenes viewed at an angle with height from a chosen channel, and spatial scenes with real elevation, `.vox` ground tiles and isometer behind a renderer trait.
- [command_packs_plan](graphshell_docs/implementation_strategy/2026-11-24_command_packs_plan.md): **landed 2026-11-24**; Lua command packs in the host's mod registry.
- [graph_behaviors_plan](graphshell_docs/implementation_strategy/2026-10-28_graph_behaviors_plan.md): **backlog cut 2026-10-28**; Servitor behaviors and resident runs.
- [graph_view_curation_plan](graphshell_docs/implementation_strategy/2026-10-28_graph_view_curation_plan.md): **backlog cut 2026-10-28**; folds, relation cells, the time scrubber, share records, swatch visibility and templates.
- [illume_text_lexer_plan](graphshell_docs/implementation_strategy/2026-10-28_illume_text_lexer_plan.md): **backlog cut 2026-10-28**; a stable release and the omnibar grammar gaps.
- [physics_catalog_plan](graphshell_docs/implementation_strategy/2026-10-28_physics_catalog_plan.md): **backlog cut 2026-10-28**; physics layout laws and the seiche GPU tier.
- [platform_qualification_plan](graphshell_docs/implementation_strategy/2026-10-28_platform_qualification_plan.md): **backlog cut 2026-10-28**; every unmet platform and assistive-technology acceptance gate.
- [projection_grammar_plan](graphshell_docs/implementation_strategy/2026-10-28_projection_grammar_plan.md): **backlog cut 2026-10-28**; scene authoring adoption, the Distillery walk, engine composition acceptance.
- [resident_inference_plan](graphshell_docs/implementation_strategy/2026-10-28_resident_inference_plan.md): **backlog cut 2026-10-28**; the djinn inference lane, recall and search.
- [scenograph_editor_plan](graphshell_docs/implementation_strategy/2026-10-28_scenograph_editor_plan.md): **backlog cut 2026-10-28**; the editor's rule runner, linked swatches, backdrops and primitive writes.
- [Application projection offers](graphshell_docs/implementation_strategy/2026-10-30_app_projection_offers.md): note, 2026-10-30; how an application offers projections. Governed by the hosting contract.
- [cambium_publish_plan](graphshell_docs/implementation_strategy/2026-11-05_cambium_publish_plan.md): **P0 to P2 done 2026-11-21; 75 crates on crates.io**; open items under "Open after P2".
- [native_confirmation_plan](graphshell_docs/implementation_strategy/2026-11-05_native_confirmation_plan.md): Linux owner confirmations checked; negative defaults and literal prompts kept.
- [resident_split_plan](graphshell_docs/implementation_strategy/2026-11-05_resident_split_plan.md): **plan, 2026-11-05**; mere-resident split by owner. The sync and inference slices are open.
- [key_lane_plan](graphshell_docs/implementation_strategy/2026-11-06_key_lane_plan.md): **plan, 2026-11-06**; personal-graph key agreement onto Eidetic's GroupKeyLane and Murm's GroupKeySync.
- [primitive_representations_plan](graphshell_docs/implementation_strategy/2026-11-14_primitive_representations_plan.md): **M1 to M6, Z, N and X landed; B3, B4 and the Tails open**; representation slots on a scene recipe.
- [table_projection_plan](graphshell_docs/implementation_strategy/2026-11-14_table_projection_plan.md): **T1 to T3 done, T4 on main with its speed gate open, T5 to T8 not started**; a table as a scene recipe.
- [long_runs_plan](graphshell_docs/implementation_strategy/2026-11-28_long_runs_plan.md): **L1 to L4 landed, L5 withdrawn (D90), L6 next**; the engine-split lanes' long background work.
- [engine_binding_plan](graphshell_docs/implementation_strategy/2026-11-19_engine_binding_plan.md): **E1 to E4 and E5's finding panel built**; Graphshell's half of Mere's engine contract.
- [compositor_placement_plan](graphshell_docs/implementation_strategy/2026-11-20_compositor_placement_plan.md): **plan, 2026-11-20; nothing built**; a Windows experiment comparing texture composition with DirectComposition.
- [guest_runtime_plan](graphshell_docs/implementation_strategy/2026-11-21_guest_runtime_plan.md): **P7 restored for async guests in Chromium, 2026-12-29**. Browser engine primary, Wasmtime/Pulley comparison runnable. P4's native Wasmer run remains open.
- [mere_cli_plan](graphshell_docs/implementation_strategy/2026-11-21_mere_cli_plan.md): **Q1 to Q5, standards extensions and negotiated query continuations landed, 2026-12-30**; the `mere` query tool rebuilt on graphshell-host.
- [hosting_relay_plan](graphshell_docs/implementation_strategy/2026-12-06_hosting_relay_plan.md): **P1's relay built, P2 to P4 met; D1 ruled, D2 open**; the hosting contract's R1 to R7 in six phases.
- [uxtree_spine_plan](graphshell_docs/implementation_strategy/2026-12-06_uxtree_spine_plan.md): **U1 to U4 open**; the browser runtime gate and three unruled questions. Rulings D1 to D10 stay in the archived plan.
- [scenograph_lane_follow_ons](graphshell_docs/implementation_strategy/2026-12-06_scenograph_lane_follow_ons.md): **plan, 2026-12-06; not re-checked**; Woodshed Stage rendering, backdrops, the scene register, arrangement plumbing and the held lanes, cut from the archived lane dispatch.

### Research (`graphshell_docs/research/`)

- [cartography_layer_brief](graphshell_docs/research/2026-05-10_cartography_layer_brief.md): cartography as the non-destructive projection layer.
- [graph_projections_research](graphshell_docs/research/2026-06-22_graph_projections_research.md): probe; five whole-surface projections, among them Trail, Claim map and Provenance trail.
- [orrery_physics_environments_research](graphshell_docs/research/2026-06-22_orrery_physics_environments_research.md): probe; physical scenes as orrery backgrounds, a tangibility dial, living backdrops.
- [projection_engine_prior_art_brief](graphshell_docs/research/2026-07-21_projection_engine_prior_art_brief.md): brief with Mark; Mere's distinct subsystem as a projection compiler and runtime for interactive surfaces, against prior art.
- [scenograph_expansion_brief](graphshell_docs/research/2026-08-10_scenograph_expansion_brief.md): **reconciled 2026-08-20**; the Scenograph expansion map, L1 to L5.
- [projection_grammar_catalog](graphshell_docs/research/2026-08-15_projection_grammar_catalog.md): **governing catalog, reconciled 2026-08-29**; the projection stack and grammar used to build scenes.
- [scene_citation_index_brief](graphshell_docs/research/2026-08-16_scene_citation_index_brief.md): **ruled 2026-08-16**; the reasoning behind shelfmark.
- [scenograph_content_catalog](graphshell_docs/research/2026-08-18_scenograph_content_catalog.md): **reconciled 2026-08-19**; ten scene recipes and four lever decks.
- [port_gui_composition_and_comparable_stacks_brief](graphshell_docs/research/2026-09-02_port_gui_composition_and_comparable_stacks_brief.md): brief, 2026-09-02; the port GUI story against Cambium and scenes, and eight comparable stacks.
- [Dynamics grammar brief](graphshell_docs/research/2026-10-02_dynamics_grammar_brief.md): brief, 2026-10-02; the dynamics grammar.
- [arrangement_and_dynamics_brief](graphshell_docs/research/2026-10-03_arrangement_and_dynamics_brief.md): **forks A1 to A8 wait for Mark**; how arrangements and physics meet.
- [scene_composition_brief](graphshell_docs/research/2026-11-14_scene_composition_brief.md): **F1 to F12 answered**; the ten projections of linked data and a scene as slots.
- [Graphshell audited code: keepers and cruft](<Graphshell audited code keepers and cruft.md>): audit, 2026-12-20; which flagged code to wire up, keep, merge or delete. **Its calls wait for Mark.**

### Technical architecture (`graphshell_docs/technical_architecture/`)

- [hosting_contract](graphshell_docs/technical_architecture/2026-12-06_hosting_contract.md): **governing note, 2026-12-06**; endpoint, host, guest, carrier, session and mount, R1 to R7, and where the code stands on each. Documents on hosting defer to it.
- [portable_application_components](graphshell_docs/technical_architecture/2026-12-31_portable_application_components.md): **architectural note, 2026-12-31**; every app as a native host core plus a cross-mountable `.wasm` component suite, the physical capability boundary against native built-ins, default `.wasm`/`.cwasm` execution with beside-truth and JIT-less native exceptions (D28), minimal floor worlds across hosts (D29), and component runtimes (D30).
- [mere_composition_spine](graphshell_docs/technical_architecture/2026-05-21_mere_composition_spine.md): the spine: truth, arrangement, projection, surface, engine. Its host rows predate the flip.
- [cartography_aether_layout_seam](graphshell_docs/technical_architecture/2026-05-29_cartography_aether_layout_seam.md): how cartography's arrangements relate to gyre's physics.
- [field_system_extraction](graphshell_docs/technical_architecture/2026-05-30_field_system_extraction.md): fields as a kernel primitive; settled positions are projections, not data; physics proposes, the record disposes.
- [peripheral_panes_architecture](graphshell_docs/technical_architecture/2026-06-06_peripheral_panes_architecture.md): the peripheral-pane slot: gloss, apparatus, roster.
- [interaction_model_spine](graphshell_docs/technical_architecture/2026-06-18_interaction_model_spine.md): one fetch, render, represent, arrange, interact and semantic pipeline over the supported formats. Includes [Gemini Pelt fetch admission](graphshell_docs/technical_architecture/2026-06-18_interaction_model_spine.md#q6-gemini-pelt-fetch-admission).
- [one_node_facets_layer_map](graphshell_docs/technical_architecture/2026-07-18_one_node_facets_layer_map.md): **ruled and executed**; one neutral node with atomic facets.
- [shelfmark_format_note](graphshell_docs/technical_architecture/2026-08-16_shelfmark_format_note.md): **ruled 2026-08-16**; the scene citation format, housed in chirograph and re-exported by incipit.
- [resident_host_design](graphshell_docs/technical_architecture/2026-10-09_resident_host_design.md): **approved 2026-10-09**; the initial Graphshell and Djinn resident display.
- [remote_mere_route_admission](graphshell_docs/technical_architecture/2026-10-15_remote_mere_route_admission.md): **built in Mere 2026-10-15**; paths, grant shapes and the application claim for dialled peers.
- [remote_mere_route_spec](graphshell_docs/technical_architecture/2026-10-15_remote_mere_route_spec.md): spec for the Codex lanes, 2026-10-15; what remains of the remote mere route.
- [session_merge_in_note](graphshell_docs/technical_architecture/2026-10-15_session_merge_in_note.md): **M1 to M8 ruled and built 2026-10-15**; merging a branch or a picked-off part back as one three-way operation.
- [transport_agnosticism_note](graphshell_docs/technical_architecture/2026-10-15_transport_agnosticism_note.md): **T1 to T8 ruled (T2 superseded by D210)**; every carrier surveyed and how to compose them. Recommendation 6 is built as the hosting relay.
- [Resident delegation petition note](graphshell_docs/technical_architecture/2026-10-25_resident_delegation_petition_note.md): **P1 to P8 open, nothing built**; custody issuance for Turnstone's root certificates.
- [cut_over](graphshell_docs/technical_architecture/2026-11-06_cut_over.md): the record of the 2026-11-06 cut-over to the protocol layer.
- [Guest blocks](graphshell_docs/technical_architecture/2026-11-06_guest_blocks.md): **D13 and D16 ruled; built**; Woodshed's progression and notation as a signed wasm block guest of the block pane.

## Archived 2026-12-06

Moved to `archive_docs/2026-12-06/` after their open parts were cut into the follow-on docs above: the uxtree spine plan with its two briefs and evidence tables, the pane UX design pass brief, and three handoffs (Scenograph lanes, projection grammar, Scenograph to Codex). The two handoffs' open targets were already carried by the projection grammar and Scenograph editor plans.

## Archived documents

Archived whole on 2026-12-08; their open items are in the presentation plan.

- [cambium_composition_plan](archive_docs/2026-12-08/2026-10-29_cambium_composition_plan.md): P0 to P5 implemented, P6's machine-checkable part met.
- [qualified_raster_retention_plan](archive_docs/2026-12-08/2026-11-04_qualified_raster_retention_plan.md): R8 complete.

Receipts moved out of revised Cambium documents, in `archive_docs/receipts/`: `2026-09-03_cambium_architecture_receipts.md`, `genet-compatibility_receipts.md`, `local-genet-development_receipts.md`, `2026-10-17_incremental_relayout_adoption_plan_receipts.md`.
