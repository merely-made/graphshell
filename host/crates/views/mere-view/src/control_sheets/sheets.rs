pub const MERE_VIEW_PREFIX: &str = "--mere-view-";

pub const LEGACY_PREFIXES: [&str; 0] = [];

pub const DRAWN_SELECTORS: [&str; 0] = [];

pub const MEASURED_SELECTORS: [&str; 4] = [
    ".mere-view-overmap",
    ".mere-view-container",
    ".mere-view-card",
    ".mere-view-popover-layer",
];

include!("mere_view.rs");

pub const CONTROL_SHEETS: &[&ControlSheet] = &[&MERE_VIEW];
