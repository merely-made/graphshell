use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

pub use kernel::accessibility::SurfaceId;

use hest::actions::ActionId;
use kernel::graph::NodeKey;

mod address;
pub use address::EventAddress;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DismissReason {
    Confirmed,
    Cancelled,
    Superseded,
    Programmatic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UxEvent {
    SurfaceOpened {
        surface: SurfaceId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<EventAddress>,
    },
    SurfaceDismissed {
        surface: SurfaceId,
        reason: DismissReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<EventAddress>,
    },
    ActionDispatched {
        action_id: ActionId,
        target: Option<NodeKey>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<EventAddress>,
    },
    OpenNodeDispatched { node_key: NodeKey },
}

impl UxEvent {
    pub fn address(&self) -> Option<EventAddress> {
        match self {
            Self::SurfaceOpened { address, .. }
            | Self::SurfaceDismissed { address, .. }
            | Self::ActionDispatched { address, .. } => *address,
            Self::OpenNodeDispatched { .. } => None,
        }
    }
}

pub trait UxObserver: Send + Sync {
    fn observe(&self, event: &UxEvent);
}

#[derive(Default)]
pub struct UxObservers {
    observers: Vec<Box<dyn UxObserver>>,
}

impl UxObservers {
    pub fn new() -> Self {
        Self {
            observers: Vec::new(),
        }
    }

    pub fn register(&mut self, observer: Box<dyn UxObserver>) {
        self.observers.push(observer);
    }

    pub fn emit(&self, event: UxEvent) {
        for observer in &self.observers {
            observer.observe(&event);
        }
    }

    pub fn observer_count(&self) -> usize {
        self.observers.len()
    }
}

impl std::fmt::Debug for UxObservers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UxObservers")
            .field("observer_count", &self.observers.len())
            .finish()
    }
}

#[derive(Debug, Default)]
pub struct CountingObserver {
    pub surfaces_opened: AtomicU64,
    pub surfaces_dismissed: AtomicU64,
    pub actions_dispatched: AtomicU64,
    pub open_nodes_dispatched: AtomicU64,
}

impl CountingObserver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn surfaces_opened(&self) -> u64 {
        self.surfaces_opened.load(Ordering::Relaxed)
    }

    pub fn surfaces_dismissed(&self) -> u64 {
        self.surfaces_dismissed.load(Ordering::Relaxed)
    }

    pub fn actions_dispatched(&self) -> u64 {
        self.actions_dispatched.load(Ordering::Relaxed)
    }

    pub fn open_nodes_dispatched(&self) -> u64 {
        self.open_nodes_dispatched.load(Ordering::Relaxed)
    }
}

impl UxObserver for CountingObserver {
    fn observe(&self, event: &UxEvent) {
        match event {
            UxEvent::SurfaceOpened { .. } => {
                self.surfaces_opened.fetch_add(1, Ordering::Relaxed);
            },
            UxEvent::SurfaceDismissed { .. } => {
                self.surfaces_dismissed.fetch_add(1, Ordering::Relaxed);
            },
            UxEvent::ActionDispatched { .. } => {
                self.actions_dispatched.fetch_add(1, Ordering::Relaxed);
            },
            UxEvent::OpenNodeDispatched { .. } => {
                self.open_nodes_dispatched.fetch_add(1, Ordering::Relaxed);
            },
        }
    }
}

pub struct RecordingObserver {
    capacity: usize,
    events: Mutex<std::collections::VecDeque<UxEvent>>,
}

impl RecordingObserver {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            events: Mutex::new(std::collections::VecDeque::with_capacity(capacity)),
        }
    }

    pub fn snapshot(&self) -> Vec<UxEvent> {
        self.events.lock().unwrap().iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.events.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.lock().unwrap().is_empty()
    }

    pub fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

impl UxObserver for RecordingObserver {
    fn observe(&self, event: &UxEvent) {
        if self.capacity == 0 {
            return;
        }
        let mut buf = self.events.lock().unwrap();
        if buf.len() == self.capacity {
            buf.pop_front();
        }
        buf.push_back(event.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn counting_observer_increments_per_event_kind() {
        let counts = Arc::new(CountingObserver::new());
        let mut observers = UxObservers::new();
        observers.register(Box::new(CountingObserverProxy(Arc::clone(&counts))));

        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::CommandPalette,
        });
        observers.emit(UxEvent::SurfaceDismissed {
            address: None,
            surface: SurfaceId::CommandPalette,
            reason: DismissReason::Cancelled,
        });
        observers.emit(UxEvent::ActionDispatched {
            address: None,
            action_id: ActionId::PhysicsToggle,
            target: None,
        });

        assert_eq!(counts.surfaces_opened(), 1);
        assert_eq!(counts.surfaces_dismissed(), 1);
        assert_eq!(counts.actions_dispatched(), 1);
        assert_eq!(counts.open_nodes_dispatched(), 0);
    }

    #[test]
    fn zero_capacity_disables_recording_without_disabling_other_observers() {
        let recorder = Arc::new(RecordingObserver::with_capacity(0));
        let counter = Arc::new(CountingObserver::new());
        let mut observers = UxObservers::new();
        observers.register(Box::new(RecordingObserverProxy(Arc::clone(&recorder))));
        observers.register(Box::new(CountingObserverProxy(Arc::clone(&counter))));

        for _ in 0..256 {
            observers.emit(UxEvent::SurfaceOpened {
                address: None,
                surface: SurfaceId::CommandPalette,
            });
        }

        assert!(recorder.snapshot().is_empty());
        assert_eq!(recorder.len(), 0);
        assert!(recorder.is_empty());
        assert_eq!(counter.surfaces_opened(), 256);
        recorder.clear();
        assert!(recorder.is_empty());
    }

    #[test]
    fn recording_observer_captures_in_order_with_bound() {
        let recorder = Arc::new(RecordingObserver::with_capacity(2));
        let mut observers = UxObservers::new();
        observers.register(Box::new(RecordingObserverProxy(Arc::clone(&recorder))));

        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::CommandPalette,
        });
        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::NodeFinder,
        });
        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::ContextMenu,
        });

        let snap = recorder.snapshot();
        assert_eq!(snap.len(), 2);
        assert!(matches!(
            snap[0],
            UxEvent::SurfaceOpened {
                address: None,
                surface: SurfaceId::NodeFinder
            }
        ));
        assert!(matches!(
            snap[1],
            UxEvent::SurfaceOpened {
                address: None,
                surface: SurfaceId::ContextMenu
            }
        ));
    }

    #[test]
    fn observers_emit_to_all_registered() {
        let a = Arc::new(CountingObserver::new());
        let b = Arc::new(CountingObserver::new());
        let mut observers = UxObservers::new();
        observers.register(Box::new(CountingObserverProxy(Arc::clone(&a))));
        observers.register(Box::new(CountingObserverProxy(Arc::clone(&b))));

        observers.emit(UxEvent::SurfaceOpened {
            address: None,
            surface: SurfaceId::CommandPalette,
        });

        assert_eq!(a.surfaces_opened(), 1);
        assert_eq!(b.surfaces_opened(), 1);
    }

    struct CountingObserverProxy(Arc<CountingObserver>);
    impl UxObserver for CountingObserverProxy {
        fn observe(&self, event: &UxEvent) {
            self.0.observe(event);
        }
    }

    struct RecordingObserverProxy(Arc<RecordingObserver>);
    impl UxObserver for RecordingObserverProxy {
        fn observe(&self, event: &UxEvent) {
            self.0.observe(event);
        }
    }
}
