use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

/// When a holder may be tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Now,
    At(Instant),
    /// Needs an I2P client session newer than this one. Sessions count from 1.
    Session {
        newer_than: u64,
    },
}

struct Wait {
    until: Instant,
    next: Duration,
    /// The session whose lookup of this holder failed, and may keep failing.
    stale: Option<u64>,
}

/// Each holder's own growing wait, so one that is away never holds up another.
pub(crate) struct HolderWaits {
    first: Duration,
    last: Duration,
    holders: HashMap<[u8; 32], Wait>,
}

impl HolderWaits {
    pub fn new(first: Duration, last: Duration) -> Self {
        Self {
            first: first.min(last),
            last,
            holders: HashMap::new(),
        }
    }

    pub fn turn(&self, holder: &[u8; 32]) -> Turn {
        match self.holders.get(holder) {
            Some(wait) if wait.until > Instant::now() => Turn::At(wait.until),
            _ => Turn::Now,
        }
    }

    pub fn turn_over_i2p(&self, holder: &[u8; 32], session: Option<u64>) -> Turn {
        let turn = self.turn(holder);
        if turn != Turn::Now {
            return turn;
        }
        let stale = self.holders.get(holder).and_then(|wait| wait.stale);
        let newer_than = stale.unwrap_or(0);
        match session {
            Some(session) if session > newer_than => Turn::Now,
            _ => Turn::Session { newer_than },
        }
    }

    pub fn failed(&mut self, holder: [u8; 32], stale: Option<u64>) {
        let first = self.first;
        let wait = self.holders.entry(holder).or_insert(Wait {
            until: Instant::now(),
            next: first,
            stale: None,
        });
        wait.until = Instant::now() + wait.next;
        wait.next = (wait.next * 2).min(self.last);
        wait.stale = stale;
    }

    pub fn answered(&mut self, holder: &[u8; 32]) {
        self.holders.remove(holder);
    }

    pub fn is_waiting(&self, holder: &[u8; 32]) -> bool {
        self.holders.contains_key(holder)
    }

    /// New work: everyone is due at once. A stale session stays stale.
    pub fn all_due(&mut self) {
        let now = Instant::now();
        for wait in self.holders.values_mut() {
            wait.until = now;
            wait.next = self.first;
        }
    }
}

/// Returns once some turn has come. `sessions` tells of new I2P sessions, and `renew` asks
/// for one newer than the given one. A closed `sessions` means none will ever come.
pub(crate) async fn until_a_turn(
    turns: impl Fn() -> Vec<Turn>,
    mut sessions: Option<watch::Receiver<u64>>,
    renew: impl Fn(u64),
) {
    loop {
        if let Some(sessions) = &mut sessions {
            sessions.borrow_and_update();
        }
        let mut at: Option<Instant> = None;
        let mut wants_session = false;
        for turn in turns() {
            match turn {
                Turn::Now => return,
                Turn::At(until) => at = Some(at.map_or(until, |at| at.min(until))),
                Turn::Session { newer_than } => {
                    wants_session = true;
                    renew(newer_than);
                },
            }
        }
        let due = async {
            match at {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        let session = async {
            match &mut sessions {
                Some(sessions) if wants_session => next_session(sessions).await,
                _ => std::future::pending().await,
            }
        };
        tokio::select! {
            () = due => {},
            () = session => {},
        }
    }
}

pub(crate) async fn next_session(sessions: &mut watch::Receiver<u64>) {
    if sessions.changed().await.is_err() {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const HOLDER: [u8; 32] = [1; 32];

    async fn comes(turns: impl Fn() -> Vec<Turn>, sessions: Option<watch::Receiver<u64>>) -> bool {
        let waited = until_a_turn(turns, sessions, |_| {});
        tokio::time::timeout(Duration::from_secs(3600), waited)
            .await
            .is_ok()
    }

    #[tokio::test(start_paused = true)]
    async fn waits_grow_to_the_limit_and_start_again_after_an_answer() {
        let secs = Duration::from_secs;
        let mut waits = HolderWaits::new(secs(15), secs(60));
        for expected in [15, 30, 60, 60] {
            waits.failed(HOLDER, None);
            assert_eq!(
                waits.turn(&HOLDER),
                Turn::At(Instant::now() + secs(expected))
            );
            assert_eq!(waits.turn(&[2; 32]), Turn::Now);
            tokio::time::advance(secs(expected)).await;
            assert_eq!(waits.turn(&HOLDER), Turn::Now);
        }
        waits.answered(&HOLDER);
        waits.failed(HOLDER, None);
        assert_eq!(waits.turn(&HOLDER), Turn::At(Instant::now() + secs(15)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_lookup_needs_a_newer_session_and_nobody_else_does() {
        let mut waits = HolderWaits::new(Duration::from_secs(15), Duration::from_secs(60));
        waits.failed(HOLDER, Some(4));
        waits.all_due();
        let newer_than = 4;
        assert_eq!(
            waits.turn_over_i2p(&HOLDER, Some(4)),
            Turn::Session { newer_than }
        );
        assert_eq!(waits.turn_over_i2p(&HOLDER, Some(5)), Turn::Now);
        assert_eq!(waits.turn_over_i2p(&[2; 32], Some(4)), Turn::Now);
        let none = Turn::Session { newer_than: 0 };
        assert_eq!(waits.turn_over_i2p(&[2; 32], None), none);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_session_wakes_only_who_waits_for_one() {
        let (ready, sessions) = watch::channel(0u64);
        let until = Instant::now() + Duration::from_secs(7200);
        let asked = Cell::new(0);
        let resting = until_a_turn(
            || {
                asked.set(asked.get() + 1);
                vec![Turn::At(until)]
            },
            Some(sessions.clone()),
            |_| {},
        );
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            tokio::join!(resting, async { ready.send_replace(1) })
        })
        .await;
        assert_eq!(asked.get(), 1, "a holder that rests was woken by a session");

        let epoch = sessions.clone();
        let turns = move || match *epoch.borrow() {
            2 => vec![Turn::Now],
            _ => vec![Turn::Session { newer_than: 1 }],
        };
        let (came, _) = tokio::join!(comes(turns, Some(sessions)), async {
            tokio::task::yield_now().await;
            ready.send_replace(2)
        });
        assert!(came);
    }

    #[tokio::test(start_paused = true)]
    async fn a_lost_router_leaves_the_ordinary_waits() {
        let (ready, sessions) = watch::channel(0u64);
        drop(ready);
        let looked = Cell::new(0);
        let until = Instant::now() + Duration::from_secs(30);
        let waited = comes(
            || {
                looked.set(looked.get() + 1);
                match Instant::now() >= until {
                    true => vec![Turn::Now],
                    false => vec![Turn::Session { newer_than: 0 }, Turn::At(until)],
                }
            },
            Some(sessions.clone()),
        );
        assert!(waited.await);
        assert_eq!(looked.get(), 2, "a closed channel made the wait spin");
        assert!(!comes(|| vec![Turn::Session { newer_than: 0 }], Some(sessions)).await);
    }
}
