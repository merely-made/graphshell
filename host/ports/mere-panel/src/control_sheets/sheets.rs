pub const MERE_PANEL_PREFIX: &str = "--mere-panel-";

pub const LEGACY_PREFIXES: [&str; 0] = [];

pub const DRAWN_SELECTORS: [&str; 0] = [];

pub const MEASURED_SELECTORS: [&str; 0] = [];

include!("panel.rs");

pub const CONTROL_SHEETS: &[&ControlSheet] = &[&PANEL];
