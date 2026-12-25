pub const DRAMATIS_PANE: ControlSheet = ControlSheet {
    name: "dramatis-pane",
    label: "Dramatis pane",
    file: "dramatis_pane.css",
    prefix: DRAMATIS_PANE_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "root-padding" [] => "var(--tabard-space-6, 16px)";
        Length "heading-font-size" [] => "20px";
        Length "subheading-font-size" [] => "17px";
        Length "button-padding" [] => "10px var(--tabard-space-6, 16px)";
        Color "button-border" [] => "var(--tabard-color-border-strong, #76766b)";
        Length "button-radius" [] => "var(--tabard-radius-3, 6px)";
        Color "button-focus-outline" [] => "var(--tabard-color-focus, #315e75)";
        Color "button-pressed-border" [] => "var(--tabard-color-accent, #8cb4de)";
        Color "card-border" [] => "var(--tabard-color-border, #c6c6b6)";
        Length "card-radius" [] => "var(--tabard-radius-4, 8px)";
        Length "tier-card-padding" [] => "var(--tabard-space-6, 16px)";
        Color "refusal-text" [] => "var(--tabard-color-danger, #f0b35a)";
    ],
};
