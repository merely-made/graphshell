pub const DRAMATIS_PANE_PREFIX: &str = "--dramatis-pane-";

pub const LEGACY_PREFIXES: [&str; 0] = [];

pub const DRAWN_SELECTORS: [&str; 0] = [];

pub const MEASURED_SELECTORS: [&str; 0] = [];

include!("dramatis_pane.rs");

pub const CONTROL_SHEETS: &[&ControlSheet] = &[&DRAMATIS_PANE];
