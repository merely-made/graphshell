use std::sync::Mutex;

use crate::ux_observability::{SurfaceId, UxEvent};

use super::{ProbeFailure, UxProbe};

fn is_modal_like(surface: SurfaceId) -> bool {
    matches!(
        surface,
        SurfaceId::CommandPalette
            | SurfaceId::NodeFinder
            | SurfaceId::ContextMenu
            | SurfaceId::ConfirmDialog
            | SurfaceId::NodeCreate
            | SurfaceId::FrameRename
    )
}

pub struct MutualExclusionProbe {
    open_modals: Mutex<Vec<SurfaceId>>,
    failures: Mutex<Vec<ProbeFailure>>,
}

impl MutualExclusionProbe {
    pub fn new() -> Self {
        Self {
            open_modals: Mutex::new(Vec::new()),
            failures: Mutex::new(Vec::new()),
        }
    }
}

impl Default for MutualExclusionProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl UxProbe for MutualExclusionProbe {
    fn name(&self) -> &'static str {
        "mutual_exclusion"
    }

    fn observe(&self, event: &UxEvent) {
        match event {
            UxEvent::SurfaceOpened { surface, .. } if is_modal_like(*surface) => {
                let mut open = self.open_modals.lock().unwrap();
                if !open.is_empty() {
                    self.failures.lock().unwrap().push(ProbeFailure {
                        probe_name: self.name(),
                        description: format!("opened {:?} while {:?} still open", surface, open),
                        triggering_event: event.clone(),
                    });
                }
                open.push(*surface);
            },
            UxEvent::SurfaceDismissed { surface, .. } if is_modal_like(*surface) => {
                let mut open = self.open_modals.lock().unwrap();
                if let Some(pos) = open.iter().position(|s| s == surface) {
                    open.swap_remove(pos);
                }
            },
            _ => {},
        }
    }

    fn drain_failures(&self) -> Vec<ProbeFailure> {
        std::mem::take(&mut *self.failures.lock().unwrap())
    }
}
