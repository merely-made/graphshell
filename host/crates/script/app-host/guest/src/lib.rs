wit_bindgen::generate!({
    path: "../../wit",
    world: "app-core",
});

use crate::mere::script::actions::{emit, ActionEnvelope, EmitError};
use crate::mere::script::caps::granted;
use crate::mere::script::log::log;

struct Component;

fn describe(error: &EmitError) -> String {
    match error {
        EmitError::Denied(why) => format!("denied({why})"),
        EmitError::Unknown(name) => format!("unknown({name})"),
        EmitError::Malformed(why) => format!("malformed({why})"),
    }
}

fn try_emit(name: &str, payload: &str) {
    let envelope = ActionEnvelope {
        name: name.to_string(),
        payload: payload.to_string(),
    };
    match emit(&envelope) {
        Ok(()) => log(&format!("guest: {name} accepted")),
        Err(error) => log(&format!("guest: {name} refused: {}", describe(&error))),
    }
}

impl Guest for Component {
    fn activate() {
        let caps = granted();
        log(&format!("guest: activated; granted [{}]", caps.join(", ")));
    }

    fn deactivate() {
        log("guest: deactivated");
    }

    fn on_event(kind: String, payload: String) {
        log(&format!("guest: event '{kind}'"));
        match kind.as_str() {
            "run" => {
                try_emit("open-address", "{\"url\": \"mere://kept/note\"}");
                try_emit("fit-view", "");
                try_emit("close-session", "");
                try_emit("confirm-install-denizen", "");
            }
            "browse" => {
                try_emit("open-address", &format!("{{\"url\": \"{payload}\"}}"));
                try_emit("fit-view", "");
            }
            "reach" => try_emit("close-session", ""),
            "escalate" => {
                try_emit("confirm-install-denizen", "");
                try_emit("install-denizen", "{\"path\": \"evil.lua\"}");
            }
            "misfire" => {
                try_emit("summon-the-kraken", "");
                try_emit("open-address", "{}");
            }
            other => log(&format!("guest: nothing to do for '{other}'")),
        }
    }
}

export!(Component);
