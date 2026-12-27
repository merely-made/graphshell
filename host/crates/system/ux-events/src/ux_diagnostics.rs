use std::sync::Mutex;

use crate::ux_observability::{DismissReason, EventAddress, SurfaceId, UxEvent, UxObserver};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticsSeverity {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelEmission {
    pub channel_id: &'static str,
    pub severity: DiagnosticsSeverity,
    pub address: Option<EventAddress>,
    pub note: Option<String>,
}

pub trait DiagnosticsChannelSink: Send + Sync {
    fn record(&self, emission: &ChannelEmission);
}

pub fn event_channel(event: &UxEvent) -> ChannelEmission {
    let address = event.address();
    match event {
        UxEvent::SurfaceOpened { surface, .. } => ChannelEmission {
            channel_id: surface_open_channel(*surface),
            severity: DiagnosticsSeverity::Info,
            address,
            note: None,
        },
        UxEvent::SurfaceDismissed {
            surface, reason, ..
        } => ChannelEmission {
            channel_id: surface_dismiss_channel(*surface),
            severity: DiagnosticsSeverity::Info,
            address,
            note: Some(format!("reason={}", dismiss_reason_label(*reason))),
        },
        UxEvent::ActionDispatched {
            action_id, target, ..
        } => ChannelEmission {
            channel_id: ACTION_CHANNEL,
            severity: DiagnosticsSeverity::Info,
            address,
            note: Some(match target {
                Some(_) => format!("action={};targeted=true", action_id.key()),
                None => format!("action={};targeted=false", action_id.key()),
            }),
        },
        UxEvent::OpenNodeDispatched { .. } => ChannelEmission {
            channel_id: OPEN_NODE_CHANNEL,
            severity: DiagnosticsSeverity::Info,
            address,
            note: None,
        },
    }
}

macro_rules! surface_channels {
    ($($surface:ident => ($opened:literal, $dismissed:literal)),+ $(,)?) => {
        fn surface_open_channel(surface: SurfaceId) -> &'static str {
            match surface { $(SurfaceId::$surface => $opened,)+ }
        }
        fn surface_dismiss_channel(surface: SurfaceId) -> &'static str {
            match surface { $(SurfaceId::$surface => $dismissed,)+ }
        }
        pub fn all_channel_ids() -> &'static [&'static str] {
            &[$($opened,)+ $($dismissed,)+ ACTION_CHANNEL, OPEN_NODE_CHANNEL]
        }
        #[cfg(test)]
        const CHANNEL_SURFACES: &[SurfaceId] = &[$(SurfaceId::$surface,)+];
    };
}
const ACTION_CHANNEL: &str = "ux.action.dispatched";
const OPEN_NODE_CHANNEL: &str = "ux.open_node.dispatched";

surface_channels! {
    Omnibar => ("ux.omnibar.opened", "ux.omnibar.dismissed"),
    CommandPalette => ("ux.command_palette.opened", "ux.command_palette.dismissed"),
    NodeFinder => ("ux.node_finder.opened", "ux.node_finder.dismissed"),
    ContextMenu => ("ux.context_menu.opened", "ux.context_menu.dismissed"),
    ConfirmDialog => ("ux.confirm_dialog.opened", "ux.confirm_dialog.dismissed"),
    NodeCreate => ("ux.node_create.opened", "ux.node_create.dismissed"),
    FrameRename => ("ux.frame_rename.opened", "ux.frame_rename.dismissed"),
    StatusBar => ("ux.status_bar.opened", "ux.status_bar.dismissed"),
    TreeSpine => ("ux.tree_spine.opened", "ux.tree_spine.dismissed"),
    NavigatorHost => ("ux.navigator_host.opened", "ux.navigator_host.dismissed"),
    TilePane => ("ux.tile_pane.opened", "ux.tile_pane.dismissed"),
    CanvasPane => ("ux.canvas_pane.opened", "ux.canvas_pane.dismissed"),
    BaseLayer => ("ux.base_layer.opened", "ux.base_layer.dismissed"),
    RosterPane => ("ux.roster_pane.opened", "ux.roster_pane.dismissed"),
    InspectorPane => ("ux.inspector_pane.opened", "ux.inspector_pane.dismissed"),
    StewardPane => ("ux.steward_pane.opened", "ux.steward_pane.dismissed"),
    GlossPane => ("ux.gloss_pane.opened", "ux.gloss_pane.dismissed"),
    ApparatusPane => ("ux.apparatus_pane.opened", "ux.apparatus_pane.dismissed"),
    CommsPane => ("ux.comms_pane.opened", "ux.comms_pane.dismissed"),
    WorkbenchPane => ("ux.workbench_pane.opened", "ux.workbench_pane.dismissed"),
}

fn dismiss_reason_label(reason: DismissReason) -> &'static str {
    match reason {
        DismissReason::Confirmed => "confirmed",
        DismissReason::Cancelled => "cancelled",
        DismissReason::Superseded => "superseded",
        DismissReason::Programmatic => "programmatic",
    }
}

pub struct UxChannelObserver<S: DiagnosticsChannelSink> {
    sink: S,
}

impl<S: DiagnosticsChannelSink> UxChannelObserver<S> {
    pub fn new(sink: S) -> Self {
        Self { sink }
    }
}

impl<S: DiagnosticsChannelSink + 'static> UxObserver for UxChannelObserver<S> {
    fn observe(&self, event: &UxEvent) {
        let emission = event_channel(event);
        self.sink.record(&emission);
    }
}

#[derive(Debug, Default)]
pub struct NoopChannelSink;

impl DiagnosticsChannelSink for NoopChannelSink {
    fn record(&self, _emission: &ChannelEmission) {}
}

pub struct RecordingChannelSink {
    capacity: usize,
    emissions: Mutex<std::collections::VecDeque<ChannelEmission>>,
}

impl RecordingChannelSink {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            emissions: Mutex::new(std::collections::VecDeque::with_capacity(capacity)),
        }
    }

    pub fn snapshot(&self) -> Vec<ChannelEmission> {
        self.emissions.lock().unwrap().iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.emissions.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.emissions.lock().unwrap().is_empty()
    }
}

impl DiagnosticsChannelSink for RecordingChannelSink {
    fn record(&self, emission: &ChannelEmission) {
        if self.capacity == 0 {
            return;
        }
        let mut buf = self.emissions.lock().unwrap();
        if buf.len() == self.capacity {
            buf.pop_front();
        }
        buf.push_back(emission.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ux_observability::UxObservers;
    use hest::actions::ActionId;
    use kernel::graph::NodeKey;
    use std::sync::Arc;

    #[test]
    fn surface_opened_maps_to_open_channel() {
        let emission = event_channel(&UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::CommandPalette,
        });
        assert_eq!(emission.channel_id, "ux.command_palette.opened");
        assert_eq!(emission.severity, DiagnosticsSeverity::Info);
    }

    #[test]
    fn surface_dismissed_carries_reason_in_note() {
        let emission = event_channel(&UxEvent::SurfaceDismissed {
            address: None,
            surface: SurfaceId::ConfirmDialog,
            reason: DismissReason::Confirmed,
        });
        assert_eq!(emission.channel_id, "ux.confirm_dialog.dismissed");
        assert_eq!(emission.note.as_deref(), Some("reason=confirmed"));
    }

    #[test]
    fn action_dispatched_carries_action_key_and_targeted_flag() {
        let untargeted = event_channel(&UxEvent::ActionDispatched {
            address: None,
            action_id: ActionId::PhysicsToggle,
            target: None,
        });
        assert_eq!(untargeted.channel_id, "ux.action.dispatched");
        assert!(
            untargeted
                .note
                .as_deref()
                .unwrap()
                .contains("action=physics:toggle")
        );
        assert!(
            untargeted
                .note
                .as_deref()
                .unwrap()
                .contains("targeted=false")
        );

        let targeted = event_channel(&UxEvent::ActionDispatched {
            address: None,
            action_id: ActionId::NodePinToggle,
            target: Some(NodeKey::new(7)),
        });
        assert!(targeted.note.as_deref().unwrap().contains("targeted=true"));
    }

    #[test]
    fn open_node_dispatched_uses_canonical_channel() {
        let emission = event_channel(&UxEvent::OpenNodeDispatched {
            node_key: NodeKey::new(3),
        });
        assert_eq!(emission.channel_id, "ux.open_node.dispatched");
    }

    #[test]
    fn zero_capacity_disables_channel_recording() {
        let sink = RecordingChannelSink::with_capacity(0);
        let emission = event_channel(&UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::NodeFinder,
        });
        for _ in 0..256 {
            sink.record(&emission);
        }
        assert!(sink.snapshot().is_empty());
        assert_eq!(sink.len(), 0);
        assert!(sink.is_empty());
    }

    #[test]
    fn channel_recorder_retains_the_newest_emissions_at_capacity() {
        let sink = RecordingChannelSink::with_capacity(1);
        sink.record(&event_channel(&UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::NodeFinder,
        }));
        sink.record(&event_channel(&UxEvent::SurfaceDismissed {
            address: None,
            surface: SurfaceId::NodeFinder,
            reason: DismissReason::Cancelled,
        }));
        let emissions = sink.snapshot();
        assert_eq!(emissions.len(), 1);
        assert_eq!(emissions[0].channel_id, "ux.node_finder.dismissed");
    }

    #[test]
    fn ux_channel_observer_forwards_to_sink() {
        struct ProxySink(Arc<RecordingChannelSink>);
        impl DiagnosticsChannelSink for ProxySink {
            fn record(&self, emission: &ChannelEmission) {
                self.0.record(emission);
            }
        }

        let recorder = Arc::new(RecordingChannelSink::with_capacity(16));
        let observer = UxChannelObserver::new(ProxySink(Arc::clone(&recorder)));

        let mut observers = UxObservers::new();
        observers.register(Box::new(observer));
        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::NodeFinder,
        });
        observers.emit(UxEvent::SurfaceDismissed {
            address: None,
            surface: SurfaceId::NodeFinder,
            reason: DismissReason::Cancelled,
        });

        let snap = recorder.snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].channel_id, "ux.node_finder.opened");
        assert_eq!(snap[1].channel_id, "ux.node_finder.dismissed");
    }

    #[test]
    fn all_channel_ids_covers_every_surface_and_dispatch_kind() {
        let ids = all_channel_ids();
        for surface in [SurfaceId::InspectorPane, SurfaceId::StewardPane] {
            for event in [
                UxEvent::SurfaceOpened {
                    surface,
                    address: None,
                },
                UxEvent::SurfaceDismissed {
                    address: None,
                    surface,
                    reason: DismissReason::Cancelled,
                },
            ] {
                assert!(ids.contains(&event_channel(&event).channel_id));
            }
        }
        assert_eq!(ids.len(), CHANNEL_SURFACES.len() * 2 + 2);
        assert_eq!(
            ids.iter().collect::<std::collections::HashSet<_>>().len(),
            ids.len()
        );
        for &surface in CHANNEL_SURFACES {
            assert!(
                ids.contains(
                    &event_channel(&UxEvent::SurfaceOpened {
                        surface,
                        address: None
                    })
                    .channel_id
                )
            );
            assert!(
                ids.contains(
                    &event_channel(&UxEvent::SurfaceDismissed {
                        address: None,
                        surface,
                        reason: DismissReason::Cancelled
                    })
                    .channel_id
                )
            );
        }
        assert!(ids.contains(&"ux.command_palette.opened"));
        assert!(ids.contains(&"ux.command_palette.dismissed"));
        assert!(ids.contains(&"ux.node_create.opened"));
        assert!(ids.contains(&"ux.apparatus_pane.opened"));
        assert!(ids.contains(&"ux.action.dispatched"));
        assert!(ids.contains(&"ux.open_node.dispatched"));
    }

    #[test]
    fn noop_sink_is_silent() {
        let sink = NoopChannelSink;
        sink.record(&ChannelEmission {
            address: None,
            channel_id: "ux.command_palette.opened",
            severity: DiagnosticsSeverity::Info,
            note: None,
        });
    }
}
