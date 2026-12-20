#![cfg(not(target_arch = "wasm32"))]

use std::path::Path;

const PLAN: &str =
    "design_docs/graphshell_docs/implementation_strategy/2026-11-25_mod_projects_plan.md";

#[test]
fn the_plan_carries_the_table() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let Ok(plan) = std::fs::read_to_string(root.join(PLAN)) else {
        eprintln!("plan not found at {PLAN}; skipping");
        return;
    };
    let lines: Vec<&str> = plan.lines().map(str::trim).collect();
    for row in mod_targets::markdown().lines() {
        assert!(
            lines.contains(&row),
            "the plan's Findings 17 lacks this row:\n{row}"
        );
    }
}
