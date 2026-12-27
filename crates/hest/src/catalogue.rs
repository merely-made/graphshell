use crate::{EffectClass, menu::Command};

pub mod ids {
    pub const NODE_NEW: &str = "node:new";
    pub const NODE_DELETE: &str = "node:delete";
    pub const NODE_EDIT: &str = "node:edit";
    pub const NODE_PIN: &str = "node:pin";
    pub const NODE_UNPIN: &str = "node:unpin";
    pub const NODE_PIN_TOGGLE: &str = "node:pin_toggle";
    pub const NODE_VIEWER_AUTO: &str = "node:viewer_auto";
    pub const RELATION_ADD: &str = "relation:add";
    pub const RELATION_ADD_BOTH: &str = "relation:add_both";
    pub const RELATION_RETRACT: &str = "relation:retract";
    pub const IDENTITY_WEBFINGER: &str = "identity:webfinger";
    pub const IDENTITY_ACTIVITYPUB: &str = "identity:activitypub";
    pub const IDENTITY_NIP05: &str = "identity:nip05";
    pub const WORKBENCH_SPLIT_BESIDE: &str = "workbench:split_beside";
    pub const WORKBENCH_SPLIT_OUT: &str = "workbench:split_out";
    pub const WORKBENCH_STACK_ONTO: &str = "workbench:stack_onto";
    pub const VIEW_FIT: &str = "view:fit";
    pub const VIEW_ZOOM_IN: &str = "view:zoom_in";
    pub const VIEW_ZOOM_OUT: &str = "view:zoom_out";
    pub const PHYSICS_TOGGLE: &str = "physics:toggle";
    pub const PHYSICS_SETTINGS: &str = "physics:settings";
    pub const SESSION_UNDO: &str = "session:undo";
    pub const SESSION_REDO: &str = "session:redo";
    pub const SESSION_SAVE: &str = "session:save";
    pub const PANE_SETTINGS: &str = "pane:settings";
    pub const PANE_TRAIL: &str = "pane:trail";
    pub const PANE_WORKBENCH: &str = "pane:workbench";
    pub const PALETTE_OPEN: &str = "palette:open";
    pub const IMPORT_BOOKMARKS: &str = "import:bookmarks";
    pub const NAV_BACK: &str = "nav:back";
    pub const NAV_FORWARD: &str = "nav:forward";
    pub const NAV_RELOAD: &str = "nav:reload";
    pub const NAV_STOP: &str = "nav:stop";
    pub const FOLD_SELECTION: &str = "fold:selection";
    pub const FOLD_COLLAPSE_DESCENDANTS: &str = "fold:collapse_descendants";
    pub const FOLD_EXPAND: &str = "fold:expand";
    pub const ARRANGEMENT_RESET_TO_SEED: &str = "arrangement:reset_to_seed";
    pub const ARRANGEMENT_SET_SEED: &str = "arrangement:set_seed";
    pub const ARRANGEMENT_RESTORE_RECIPE_SEED: &str = "arrangement:restore_recipe_seed";
    pub const ARRANGEMENT_DISMISS_RETAINED: &str = "arrangement:dismiss_retained";
    pub const NODE_FOREGROUND_PIN: &str = "node:foreground_pin";
    pub const TILE_GROW: &str = "tile:grow";
    pub const TILE_SHRINK: &str = "tile:shrink";
    pub const VIEW_TERRITORY: &str = "view:territory";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub effect: EffectClass,
    pub destructive: bool,
}

const fn entry(
    id: &'static str,
    label: &'static str,
    effect: EffectClass,
    destructive: bool,
) -> Entry {
    Entry {
        id,
        label,
        effect,
        destructive,
    }
}

pub const CATALOGUE: &[Entry] = &[
    entry(ids::NODE_NEW, "New node", EffectClass::DomainTruth, false),
    entry(
        ids::NODE_DELETE,
        "Delete node",
        EffectClass::DomainTruth,
        true,
    ),
    entry(
        ids::NODE_EDIT,
        "Edit selected node",
        EffectClass::DomainTruth,
        false,
    ),
    entry(ids::NODE_PIN, "Pin", EffectClass::DomainTruth, false),
    entry(ids::NODE_UNPIN, "Unpin", EffectClass::DomainTruth, false),
    entry(
        ids::NODE_PIN_TOGGLE,
        "Pin or unpin",
        EffectClass::DomainTruth,
        false,
    ),
    entry(
        ids::NODE_VIEWER_AUTO,
        "Choose viewer automatically",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::RELATION_ADD,
        "Add relation",
        EffectClass::DomainTruth,
        false,
    ),
    entry(
        ids::RELATION_ADD_BOTH,
        "Add relation both ways",
        EffectClass::DomainTruth,
        false,
    ),
    entry(
        ids::RELATION_RETRACT,
        "Retract relation",
        EffectClass::DomainTruth,
        true,
    ),
    entry(
        ids::IDENTITY_WEBFINGER,
        "Import from WebFinger",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::IDENTITY_ACTIVITYPUB,
        "Import ActivityPub actor",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::IDENTITY_NIP05,
        "Resolve NIP-05",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::WORKBENCH_SPLIT_BESIDE,
        "Open beside",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::WORKBENCH_SPLIT_OUT,
        "Split out",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::WORKBENCH_STACK_ONTO,
        "Stack onto",
        EffectClass::Curation,
        false,
    ),
    entry(ids::VIEW_FIT, "Fit to view", EffectClass::Curation, false),
    entry(ids::VIEW_ZOOM_IN, "Zoom in", EffectClass::Curation, false),
    entry(ids::VIEW_ZOOM_OUT, "Zoom out", EffectClass::Curation, false),
    entry(
        ids::PHYSICS_TOGGLE,
        "Pause or resume physics",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::PHYSICS_SETTINGS,
        "Physics settings",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::SESSION_UNDO,
        "Undo change",
        EffectClass::DomainTruth,
        false,
    ),
    entry(
        ids::SESSION_REDO,
        "Redo change",
        EffectClass::DomainTruth,
        false,
    ),
    entry(
        ids::SESSION_SAVE,
        "Save session",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::PANE_SETTINGS,
        "Open Settings pane",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::PANE_TRAIL,
        "Open Trail pane",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::PANE_WORKBENCH,
        "Open Workbench pane",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::PALETTE_OPEN,
        "Open command palette",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::IMPORT_BOOKMARKS,
        "Import bookmarks",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(ids::NAV_BACK, "Back", EffectClass::ExternalEffect, false),
    entry(
        ids::NAV_FORWARD,
        "Forward",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::NAV_RELOAD,
        "Reload",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::NAV_STOP,
        "Stop loading",
        EffectClass::ExternalEffect,
        false,
    ),
    entry(
        ids::FOLD_SELECTION,
        "Fold selection",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::FOLD_COLLAPSE_DESCENDANTS,
        "Collapse descendants",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::FOLD_EXPAND,
        "Expand fold",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::ARRANGEMENT_RESET_TO_SEED,
        "Reset to seed",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::ARRANGEMENT_SET_SEED,
        "Set seed",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::ARRANGEMENT_RESTORE_RECIPE_SEED,
        "Restore recipe seed",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::ARRANGEMENT_DISMISS_RETAINED,
        "Dismiss retained",
        EffectClass::Curation,
        false,
    ),
    entry(
        ids::NODE_FOREGROUND_PIN,
        "Foreground pin",
        EffectClass::Curation,
        false,
    ),
    entry(ids::TILE_GROW, "Grow tiles", EffectClass::Curation, false),
    entry(ids::TILE_SHRINK, "Shrink tiles", EffectClass::Curation, false),
    entry(ids::VIEW_TERRITORY, "Territory", EffectClass::Curation, false),
];

pub fn label(id: &str) -> Option<&'static str> {
    CATALOGUE
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.label)
}

pub fn namespace(id: &str) -> &str {
    id.split_once(':').map_or(id, |(namespace, _)| namespace)
}

pub fn command(id: &str) -> Option<Command> {
    let entry = CATALOGUE.iter().find(|entry| entry.id == id)?;
    Some(
        Command::new(entry.id, entry.label, namespace(entry.id), entry.effect)
            .with_destructive(entry.destructive),
    )
}

pub fn is_well_formed(id: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    };
    match id.split_once(':') {
        Some((namespace, name)) => part(namespace) && part(name),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offered_shared_commands_preserve_the_catalogues_effect_and_destructive_facts() {
        for entry in CATALOGUE {
            let command = command(entry.id).unwrap();
            assert_eq!(command.effect, entry.effect, "{}", entry.id);
            assert_eq!(command.destructive, entry.destructive, "{}", entry.id);
        }
        let delete = command(ids::NODE_DELETE).unwrap();
        assert_eq!(delete.effect, EffectClass::DomainTruth);
        assert!(delete.destructive);
        let save = command(ids::SESSION_SAVE).unwrap();
        assert_eq!(save.effect, EffectClass::ExternalEffect);
        assert!(!save.destructive);
        assert_eq!(
            command(ids::VIEW_FIT).unwrap().effect,
            EffectClass::Curation
        );
    }

    #[test]
    fn every_id_is_well_formed_unique_and_labelled() {
        assert_eq!(
            CATALOGUE.len(),
            44,
            "F13's 33, Ruling 165's three and the eight canvas verbs both hosts offer"
        );
        for (index, entry) in CATALOGUE.iter().enumerate() {
            assert!(is_well_formed(entry.id), "{}", entry.id);
            assert!(!entry.label.is_empty(), "{}", entry.id);
            assert!(
                CATALOGUE[index + 1..]
                    .iter()
                    .all(|other| other.id != entry.id && other.label != entry.label),
                "{} is defined twice",
                entry.id
            );
        }
    }

    #[test]
    fn a_shared_id_registers_under_its_namespace() {
        let fit = command(ids::VIEW_FIT).expect("in the catalogue");
        assert_eq!(fit.label, "Fit to view");
        assert_eq!(fit.category, "view");
        assert!(command("host:own").is_none());
        assert_eq!(label(ids::NAV_STOP), Some("Stop loading"));
        let collapse = command(ids::FOLD_COLLAPSE_DESCENDANTS).expect("in the catalogue");
        assert_eq!(collapse.category, "fold");
    }

    #[test]
    fn malformed_ids_are_refused() {
        for bad in [
            "",
            "node",
            ":new",
            "node:",
            "Node:new",
            "node:new:x",
            "node new",
        ] {
            assert!(!is_well_formed(bad), "{bad:?}");
        }
        assert!(is_well_formed("identity:nip05"));
    }
}
