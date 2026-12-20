use std::sync::Mutex;

use crate::ux_observability::{DismissReason, SurfaceId, UxEvent};

use super::{ProbeFailure, UxProbe};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProductiveOutcome {
    AnyAction,
    Open(SurfaceId),
    OpenNode,
}

#[derive(Debug, Clone)]
pub struct ProductiveRule {
    pub surface: SurfaceId,
    pub outcomes: Vec<ProductiveOutcome>,
}

impl ProductiveRule {
    pub fn new(surface: SurfaceId, outcomes: Vec<ProductiveOutcome>) -> Self {
        Self { surface, outcomes }
    }
}

pub struct ProductiveSelectionProbe {
    rules: Vec<ProductiveRule>,
    pending: Mutex<Option<Pending>>,
    failures: Mutex<Vec<ProbeFailure>>,
}

struct Pending {
    rule_idx: usize,
    triggering_event: UxEvent,
}

impl ProductiveSelectionProbe {
    pub fn new(rules: Vec<ProductiveRule>) -> Self {
        Self {
            rules,
            pending: Mutex::new(None),
            failures: Mutex::new(Vec::new()),
        }
    }

    pub fn iced_default() -> Self {
        Self::new(vec![
            ProductiveRule::new(
                SurfaceId::CommandPalette,
                vec![
                    ProductiveOutcome::AnyAction,
                    ProductiveOutcome::Open(SurfaceId::NodeCreate),
                    ProductiveOutcome::Open(SurfaceId::FrameRename),
                    ProductiveOutcome::Open(SurfaceId::CommandPalette),
                ],
            ),
            ProductiveRule::new(SurfaceId::NodeFinder, vec![ProductiveOutcome::OpenNode]),
            ProductiveRule::new(SurfaceId::ConfirmDialog, vec![ProductiveOutcome::AnyAction]),
            ProductiveRule::new(
                SurfaceId::ContextMenu,
                vec![
                    ProductiveOutcome::AnyAction,
                    ProductiveOutcome::Open(SurfaceId::ConfirmDialog),
                ],
            ),
        ])
    }

    fn outcome_matches(outcome: ProductiveOutcome, event: &UxEvent) -> bool {
        match (outcome, event) {
            (ProductiveOutcome::AnyAction, UxEvent::ActionDispatched { .. }) => true,
            (ProductiveOutcome::OpenNode, UxEvent::OpenNodeDispatched { .. }) => true,
            (ProductiveOutcome::Open(target), UxEvent::SurfaceOpened { surface, .. }) => {
                target == *surface
            },
            _ => false,
        }
    }
}

impl UxProbe for ProductiveSelectionProbe {
    fn name(&self) -> &'static str {
        "productive_selection"
    }

    fn observe(&self, event: &UxEvent) {
        let mut pending = self.pending.lock().unwrap();
        if let Some(p) = pending.as_ref() {
            let rule = &self.rules[p.rule_idx];
            let satisfied = rule
                .outcomes
                .iter()
                .any(|o| Self::outcome_matches(*o, event));
            if satisfied {
                *pending = None;
            } else {
                self.failures.lock().unwrap().push(ProbeFailure {
                    probe_name: self.name(),
                    description: format!(
                        "{:?} Confirmed dismissal not followed by a productive \
                         event (saw {:?} instead of {:?})",
                        rule.surface, event, rule.outcomes
                    ),
                    triggering_event: p.triggering_event.clone(),
                });
                *pending = None;
            }
        }

        if let UxEvent::SurfaceDismissed {
            surface,
            reason: DismissReason::Confirmed,
            ..
        } = event
        {
            if let Some(rule_idx) = self.rules.iter().position(|r| r.surface == *surface) {
                *pending = Some(Pending {
                    rule_idx,
                    triggering_event: event.clone(),
                });
            }
        }
    }

    fn drain_failures(&self) -> Vec<ProbeFailure> {
        std::mem::take(&mut *self.failures.lock().unwrap())
    }
}
