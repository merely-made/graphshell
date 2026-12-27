use uuid::Uuid;

use super::Graph;

pub const DEFAULT_BROWSING_IDLE_GAP_MS: u64 = 30 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BrowsingSessionClock {
    open: Option<(Uuid, u64)>,
    idle_gap_ms: u64,
}

impl Default for BrowsingSessionClock {
    fn default() -> Self {
        Self {
            open: None,
            idle_gap_ms: DEFAULT_BROWSING_IDLE_GAP_MS,
        }
    }
}

impl BrowsingSessionClock {
    pub(crate) fn session_for(&mut self, at_ms: u64) -> Uuid {
        match self.open {
            Some((session, last)) if at_ms.abs_diff(last) < self.idle_gap_ms => {
                self.open = Some((session, last.max(at_ms)));
                session
            },
            _ => {
                let session = Uuid::new_v4();
                self.open = Some((session, at_ms));
                session
            },
        }
    }

    pub(crate) fn observe(&mut self, session: Uuid, at_ms: u64) {
        if !matches!(self.open, Some((_, last)) if last > at_ms) {
            self.open = Some((session, at_ms));
        }
    }
}

impl Graph {
    pub fn set_browsing_idle_gap_ms(&mut self, idle_gap_ms: u64) {
        self.browsing_session.idle_gap_ms = idle_gap_ms;
    }

    pub fn browsing_idle_gap_ms(&self) -> u64 {
        self.browsing_session.idle_gap_ms
    }

    pub fn open_browsing_session(&self) -> Option<Uuid> {
        self.browsing_session.open.map(|(session, _)| session)
    }

    pub fn split_browsing_session(&mut self) {
        self.browsing_session.open = None;
    }

    pub(crate) fn seed_browsing_session(&mut self) {
        let latest = self
            .surface_relation_buckets()
            .filter_map(|(_, _, _, payload)| payload.traversal_data())
            .flat_map(|data| data.traversals.iter())
            .max_by_key(|event| event.timestamp_ms)
            .map(|event| (event.browsing_session, event.timestamp_ms));
        if let Some((session, at_ms)) = latest {
            self.browsing_session.observe(session, at_ms);
        }
    }
}
