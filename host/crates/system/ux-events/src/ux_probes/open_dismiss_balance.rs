use std::collections::{HashMap, hash_map::Entry};
use std::sync::Mutex;

use crate::ux_observability::{EventAddress, SurfaceId, UxEvent};

use super::{ProbeFailure, UxProbe};

pub struct OpenDismissBalanceProbe {
    open_counts: Mutex<HashMap<(SurfaceId, Option<EventAddress>), u32>>,
    failures: Mutex<Vec<ProbeFailure>>,
}

impl OpenDismissBalanceProbe {
    pub fn new() -> Self {
        Self {
            open_counts: Mutex::new(HashMap::new()),
            failures: Mutex::new(Vec::new()),
        }
    }

    pub fn pending_opens(&self) -> HashMap<SurfaceId, u32> {
        let mut pending = HashMap::new();
        for (&(surface, _), &count) in self.open_counts.lock().unwrap().iter() {
            *pending.entry(surface).or_insert(0) += count;
        }
        pending
    }
}

impl Default for OpenDismissBalanceProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl UxProbe for OpenDismissBalanceProbe {
    fn name(&self) -> &'static str {
        "open_dismiss_balance"
    }

    fn observe(&self, event: &UxEvent) {
        match event {
            UxEvent::SurfaceOpened { surface, address } => {
                let mut counts = self.open_counts.lock().unwrap();
                let entry = counts.entry((*surface, *address)).or_insert(0);
                if *entry > 0 {
                    self.failures.lock().unwrap().push(ProbeFailure {
                        probe_name: self.name(),
                        description: format!(
                            "{:?} opened again while previous open is unmatched",
                            surface
                        ),
                        triggering_event: event.clone(),
                    });
                }
                *entry += 1;
            },
            UxEvent::SurfaceDismissed {
                surface, address, ..
            } => {
                let mut counts = self.open_counts.lock().unwrap();
                match counts.entry((*surface, *address)) {
                    Entry::Occupied(mut entry) if *entry.get() > 1 => *entry.get_mut() -= 1,
                    Entry::Occupied(entry) => {
                        entry.remove();
                    },
                    Entry::Vacant(_) => {
                        self.failures.lock().unwrap().push(ProbeFailure {
                            probe_name: self.name(),
                            description: format!("{:?} dismissed without a matching open", surface),
                            triggering_event: event.clone(),
                        });
                    },
                }
            },
            _ => {},
        }
    }

    fn drain_failures(&self) -> Vec<ProbeFailure> {
        std::mem::take(&mut *self.failures.lock().unwrap())
    }
}
