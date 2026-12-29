//! Carries the keys a persona's machines share between this machine's custody and the
//! personal graph, as the copies custody sealed (machine joining D21 and D25). Custody
//! alone opens a copy; this only moves them.
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use dramatis_resident::custody_host::SharedKeyOutcome;
use incipit_session::personal_sync::PersonalGraphEvent;

use super::personal_sync_host::PersonalSyncHost;

const CARRY_EVERY: Duration = Duration::from_secs(5);
/// Leave room under the 1 MiB body ceiling even for 64 KiB copies encoded as byte arrays.
const COPIES_PER_OPERATION: usize = 3;
/// How many copies custody is offered in one pass.
const TAKES_PER_PASS: usize = 64;

/// What custody here has answered for, so that no copy is offered to it twice.
#[derive(Default)]
pub struct Carried {
    answered: BTreeSet<[u8; 32]>,
    listed: bool,
    cursor: usize,
}

impl Carried {
    /// Custody may hold a key the graph lacks: list its keys on the next pass.
    pub fn list_again(&mut self) {
        self.listed = false;
    }
}

/// One pass: copies published from here, and what custody made of the others'.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub published: usize,
    pub used: usize,
    /// Made apart from the key in use here, and waiting for a person to pick.
    pub rivals: usize,
    /// Custody could not take these yet: locked, or without the epoch they are sealed under.
    pub waiting: usize,
}

impl Carry {
    fn moved(&self) -> bool {
        self.published + self.used + self.rivals > 0
    }
}

fn name(copy: &[u8]) -> [u8; 32] {
    *blake3::hash(copy).as_bytes()
}

impl PersonalSyncHost {
    /// Gives custody each copy in the graph it has not answered for, then publishes the
    /// copies custody holds that the graph lacks. In that order, so a key another machine
    /// replaced is not published again from here.
    pub async fn carry_shared_keys(&self, carried: &mut Carried) -> Result<Carry, String> {
        let Some(device) = self.listed() else {
            return Ok(Carry::default());
        };
        let in_graph = self
            .shared_key_copies()
            .await
            .map_err(|error| error.to_string())?;
        let mut carry = Carry::default();
        // Do not let a batch from a missing epoch starve all later copies.
        let count = in_graph.len();
        let mut attempts = 0;
        for _ in 0..count {
            let index = carried.cursor % count;
            carried.cursor = index + 1;
            let copy = &in_graph[index];
            if carried.answered.contains(&name(copy)) {
                continue;
            }
            attempts += 1;
            match device.take_shared_key(copy) {
                Ok(outcome) => {
                    carried.answered.insert(name(copy));
                    match outcome {
                        SharedKeyOutcome::Used => carry.used += 1,
                        SharedKeyOutcome::Rival => carry.rivals += 1,
                        SharedKeyOutcome::Nothing => {},
                    }
                },
                Err(refusal) => {
                    carry.waiting += 1;
                    tracing::debug!(%refusal, "custody did not take a shared key's copy yet");
                },
            }
            if attempts == TAKES_PER_PASS {
                break;
            }
        }
        if !carried.listed {
            let held = device
                .shared_keys()
                .map_err(|refusal| refusal.to_string())?;
            let held = held.into_iter().map(|key| key.copy.0);
            let fresh: Vec<Vec<u8>> = held.filter(|copy| !in_graph.contains(copy)).collect();
            for copies in fresh.chunks(COPIES_PER_OPERATION) {
                let pass =
                    |copy: &Vec<u8>| PersonalGraphEvent::PassSharedKey { copy: copy.clone() };
                let events = copies.iter().map(pass).collect();
                self.author(events)
                    .await
                    .map_err(|error| error.to_string())?;
                carried
                    .answered
                    .extend(copies.iter().map(|copy| name(copy)));
                carry.published += copies.len();
            }
            carried.listed = true;
        }
        Ok(carry)
    }
}

/// Carries shared keys for as long as the host runs. `moved` tells when custody may hold
/// a new key; without it custody is asked on every pass.
pub fn spawn_carry(
    host: Arc<PersonalSyncHost>,
    mut moved: Option<tokio::sync::watch::Receiver<u64>>,
) {
    let host = Arc::downgrade(&host);
    armillary::tasks::spawn_tracked(async move {
        let mut carried = Carried::default();
        loop {
            let Some(live) = host.upgrade() else { break };
            let result = live.carry_shared_keys(&mut carried).await;
            drop(live);
            match result {
                Ok(carry) if carry.moved() => tracing::info!(?carry, "carried shared keys"),
                Ok(_) => {},
                Err(reason) => tracing::debug!(%reason, "no shared keys carried this pass"),
            }
            let told = async {
                match moved.as_mut() {
                    Some(moved) => moved.changed().await.is_ok(),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = tokio::time::sleep(CARRY_EVERY) => {
                    if moved.is_none() {
                        carried.list_again();
                    }
                },
                heard = told => {
                    carried.list_again();
                    if !heard {
                        moved = None;
                    }
                },
            }
        }
    });
}

#[cfg(test)]
#[path = "shared_keys_tests.rs"]
mod tests;
