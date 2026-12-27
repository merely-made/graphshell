use std::sync::Arc;

use crate::ux_observability::{UxEvent, UxObserver};

mod destructive_action_gate;
mod mutual_exclusion;
mod open_dismiss_balance;
mod productive_selection;

#[cfg(test)]
mod tests;

pub use destructive_action_gate::DestructiveActionGateProbe;
pub use mutual_exclusion::MutualExclusionProbe;
pub use open_dismiss_balance::OpenDismissBalanceProbe;
pub use productive_selection::{ProductiveOutcome, ProductiveRule, ProductiveSelectionProbe};

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeFailure {
    pub probe_name: &'static str,
    pub description: String,
    pub triggering_event: UxEvent,
}

pub trait UxProbe: Send + Sync {
    fn name(&self) -> &'static str;
    fn observe(&self, event: &UxEvent);
    fn drain_failures(&self) -> Vec<ProbeFailure>;
}

pub fn probe_as_observer(probe: Arc<dyn UxProbe>) -> Box<dyn UxObserver> {
    Box::new(ProbeAdapter(probe))
}

struct ProbeAdapter(Arc<dyn UxProbe>);

impl UxObserver for ProbeAdapter {
    fn observe(&self, event: &UxEvent) {
        self.0.observe(event);
    }
}
