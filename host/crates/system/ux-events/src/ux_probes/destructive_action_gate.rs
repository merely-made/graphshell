use std::sync::Mutex;

use hest::menu::CommandSet;

use crate::ux_observability::{DismissReason, SurfaceId, UxEvent};

use super::{ProbeFailure, UxProbe};

pub struct DestructiveActionGateProbe {
    commands: CommandSet,
    confirm_grant: Mutex<bool>,
    failures: Mutex<Vec<ProbeFailure>>,
}

impl DestructiveActionGateProbe {
    pub fn new(commands: CommandSet) -> Self {
        Self {
            commands,
            confirm_grant: Mutex::new(false),
            failures: Mutex::new(Vec::new()),
        }
    }
}

impl UxProbe for DestructiveActionGateProbe {
    fn name(&self) -> &'static str {
        "destructive_action_gate"
    }

    fn observe(&self, event: &UxEvent) {
        match event {
            UxEvent::SurfaceDismissed {
                surface: SurfaceId::ConfirmDialog,
                reason,
                ..
            } => {
                let mut grant = self.confirm_grant.lock().unwrap();
                *grant = matches!(reason, DismissReason::Confirmed);
            },
            UxEvent::ActionDispatched { action_id, .. } => {
                let mut grant = self.confirm_grant.lock().unwrap();
                if self
                    .commands
                    .get(action_id.key())
                    .is_some_and(|command| command.destructive)
                    && !*grant
                {
                    self.failures.lock().unwrap().push(ProbeFailure {
                        probe_name: self.name(),
                        description: format!(
                            "destructive action {:?} dispatched without a \
                             preceding ConfirmDialog Confirmed dismissal",
                            action_id
                        ),
                        triggering_event: event.clone(),
                    });
                }
                *grant = false;
            },
            _ => {},
        }
    }

    fn drain_failures(&self) -> Vec<ProbeFailure> {
        std::mem::take(&mut *self.failures.lock().unwrap())
    }
}
