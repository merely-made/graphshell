use std::collections::BTreeSet;

pub use chirograph::{AdvertisedAction, IntentEffect, IntentReference};
use kernel::graph::NodeKey;
use seiche::{Axes, Role};

use super::Canvas;

pub const DRAG_INTENT: &str = "mere.arrangement.drag";
pub const DRAG_SCHEMA: &str = "mere.arrangement.drag/v1";
pub const PIN_INTENT: &str = "mere.arrangement.pin";
pub const PIN_SCHEMA: &str = "mere.arrangement.pin/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArrangementAction {
    Drag,
    Pin,
}

impl ArrangementAction {
    pub const ALL: [Self; 2] = [Self::Drag, Self::Pin];

    pub fn intent(self) -> &'static str {
        match self {
            Self::Drag => DRAG_INTENT,
            Self::Pin => PIN_INTENT,
        }
    }

    pub fn payload_schema(self) -> &'static str {
        match self {
            Self::Drag => DRAG_SCHEMA,
            Self::Pin => PIN_SCHEMA,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Drag => "Drag",
            Self::Pin => "Pin",
        }
    }

    pub fn advertise(self, explanation: impl Into<String>) -> AdvertisedAction {
        AdvertisedAction {
            intent: IntentReference(self.intent().to_string()),
            label: self.label().to_string(),
            explanation: explanation.into(),
            payload_schema: self.payload_schema().to_string(),
            input_form: None,
            effect: IntentEffect::Curation,
            icon: None,
        }
    }

    pub fn advertised_in(self, actions: &[AdvertisedAction]) -> bool {
        actions
            .iter()
            .any(|action| action.intent.0 == self.intent())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermittedActions {
    withdrawn: BTreeSet<ArrangementAction>,
}

impl PermittedActions {
    pub fn all() -> Self {
        Self::default()
    }

    pub fn without(action: ArrangementAction) -> Self {
        let mut permitted = Self::default();
        permitted.withdraw(action);
        permitted
    }

    pub fn withdraw(&mut self, action: ArrangementAction) {
        self.withdrawn.insert(action);
    }

    pub fn restore(&mut self, action: ArrangementAction) {
        self.withdrawn.remove(&action);
    }

    pub fn allows(&self, action: ArrangementAction) -> bool {
        !self.withdrawn.contains(&action)
    }
}

const CANVAS_PIN: &str =
    "Pin this item; it stays held in place, and a drag moves where it is held.";

pub(crate) const BOARD_PIN: &str =
    "Pin this card at its arrangement position; a pinned card refuses a drag.";

fn canvas_drag(role: Role, returns_home: bool) -> &'static str {
    match role {
        Role::Pinned => "Drag this item's pin; it stays held where you drop it.",
        Role::Anchored if returns_home => {
            "Drag this item; it returns to its arrangement position when you let go."
        },
        _ => "Drag this item; nothing returns it.",
    }
}

pub(crate) fn board_drag(role: Role, encoded: Axes) -> String {
    let free = match role {
        Role::Anchored => "it returns to its arrangement position",
        _ => "nothing returns it",
    };
    let axis = match (encoded.x, encoded.y) {
        (true, true) => {
            return "Drag this card; when you let go, x and y return to their values.".into();
        },
        (true, false) => "x",
        (false, true) => "y",
        (false, false) => return format!("Drag this card; {free} when you let go."),
    };
    format!(
        "Drag this card; when you let go, {axis} returns to its value, and on the other axis {free}."
    )
}

impl Canvas {
    pub fn advertised_actions(&self, member: uuid::Uuid) -> Vec<AdvertisedAction> {
        self.graph
            .get_node_key_by_id(member)
            .map(|key| self.actions_of(key))
            .unwrap_or_default()
    }

    pub(crate) fn actions_of(&self, key: NodeKey) -> Vec<AdvertisedAction> {
        let permitted = &self.roles.actions;
        let mut actions = Vec::new();
        if permitted.allows(ArrangementAction::Drag)
            && (self.arrangement_role_of(key) == Role::Pinned
                || !self
                    .graph
                    .get_node(key)
                    .is_some_and(|n| self.forme_member(n.id)))
        {
            let returns_home = self.arrangement_slot(key).is_some();
            actions.push(
                ArrangementAction::Drag
                    .advertise(canvas_drag(self.arrangement_role_of(key), returns_home)),
            );
        }
        if permitted.allows(ArrangementAction::Pin) {
            actions.push(ArrangementAction::Pin.advertise(CANVAS_PIN));
        }
        actions
    }

    pub(crate) fn permits(&self, key: NodeKey, action: ArrangementAction) -> bool {
        action.advertised_in(&self.actions_of(key))
    }

    pub fn permitted_actions(&self) -> &PermittedActions {
        &self.roles.actions
    }

    pub fn set_permitted_actions(&mut self, permitted: PermittedActions) {
        self.roles.actions = permitted;
        self.end_withdrawn_key_move();
        if let Some(drag) = self.drag
            && drag.moved
            && !self.permits(drag.node, ArrangementAction::Drag)
        {
            self.drag = None;
            self.physics.set_dragging(false);
            self.release_dragged(drag.node);
        }
    }
}
