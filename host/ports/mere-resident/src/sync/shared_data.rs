//! What one persona's machines may do with the data they share: the main machine gives
//! each a permission and renews it, and an arriving edit needs one (machine joining D3,
//! D4 and D13).
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use catchment::replica::{Refusal, SignedBy};
use incipit_session::personal_sync::{GraphWriters, PersonalGraphEvent};
use notochord::permits::{
    Access, Edit, Key, ListedMachines, Machines, Permit, Place, Reach, Refused, Rules, admit_edit,
};

use super::listed_device::ListedDevice;
use super::personal_sync_host::PersonalSyncHost;

pub(crate) const DEFAULT_DAYS: u32 = 30;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| millis(since))
}

fn millis(span: Duration) -> u64 {
    u64::try_from(span.as_millis()).unwrap_or(u64::MAX)
}

fn machines_of<'a>(writers: &'a GraphWriters, persona: &Key) -> ListedMachines<'a> {
    ListedMachines::new(writers.documents(), insigne::persona_uuid(persona))
}

/// The persona an edit stands for, once its machine is listed and allowed to write at
/// `place`. A persona whose document lists no shared data has no permissions to ask for.
pub(crate) fn admit(
    writers: &GraphWriters,
    signed: SignedBy,
    place: &Place,
    now_ms: u64,
) -> Result<Key, Refusal> {
    let (writer, device, at_ms) = match signed {
        SignedBy::Master(root) if machines_of(writers, &root).space().is_none() => {
            return Ok(root);
        },
        SignedBy::Master(_) => {
            let why = "this persona's machines sign for themselves, and its main key did not";
            return Err(Refusal::Never(why.into()));
        },
        SignedBy::Machine { key, device, at_ms } => (key, device, at_ms),
    };
    let root = writers
        .master_of(&writer)
        .ok_or_else(|| Refusal::Unlisted("no device list here names this machine".into()))?;
    if writers.carrier_of(&writer) != Some(device) {
        return Err(Refusal::Never("this edit names another machine".into()));
    }
    let machines = machines_of(writers, &root);
    let Some(space) = machines.space() else {
        return Ok(root);
    };
    let at_ms = at_ms.ok_or_else(|| Refusal::Never("this edit carries no date".into()))?;
    let edit = Edit { writer, place, at_ms };
    let mut refused = None;
    for permit in current(writers, &writer, &space, Access::Write) {
        match admit_edit(&edit, permit, &machines, Rules::OWN_MACHINES, now_ms) {
            Ok(()) => return Ok(root),
            Err(why @ (Refused::NotBegun | Refused::Ended)) => refused = Some(why),
            Err(why) => refused = refused.or(Some(why)),
        }
    }
    Err(match refused {
        None => Refusal::Later("no permission for this machine has arrived".into()),
        Some(why @ (Refused::NotBegun | Refused::Ended)) => Refusal::Later(why.to_string()),
        Some(why) => Refusal::Never(why.to_string()),
    })
}

/// A recovery makes a new space key, and what was given under the old one lapses (D14).
fn current<'a>(
    writers: &'a GraphWriters,
    holder: &Key,
    space: &'a Key,
    access: Access,
) -> impl Iterator<Item = &'a Permit> {
    let held = writers.permits().held_by(holder).iter();
    held.filter(move |permit| permit.space() == *space && permit.access() == access)
}

/// What one machine is due: everything the first time, and the same reach again when
/// little is left of it. `met` is whether it is connected now.
fn due(held: impl Iterator<Item = Reach>, met: bool, now_ms: u64, lasts_ms: u64) -> Vec<Reach> {
    let until_ms = Some(now_ms.saturating_add(lasts_ms));
    let end = |reach: &Reach| reach.until_ms.unwrap_or(u64::MAX);
    let mut latest = Vec::<Reach>::new();
    for reach in held {
        match latest
            .iter_mut()
            .find(|kept| (&kept.place, kept.writer) == (&reach.place, reach.writer))
        {
            Some(kept) if end(kept) < end(&reach) => *kept = reach,
            Some(_) => {},
            None => latest.push(reach),
        }
    }
    if latest.is_empty() {
        // A day's grace, for a machine whose clock is behind this one's.
        let from_ms = now_ms.saturating_sub(millis(DAY));
        let (writer, place) = (None, Place::everything());
        return vec![Reach { writer, place, from_ms, until_ms }];
    }
    let enough = now_ms.saturating_add(lasts_ms / 3 * 2);
    latest.retain(|reach| met && end(reach) < enough);
    let renewed = latest.into_iter().map(|reach| Reach { until_ms, ..reach });
    renewed.collect()
}

fn give(giver: &ListedDevice, from: &Permit, reach: &Reach, to: Key) -> Result<Permit, String> {
    let unsigned = from.narrow(reach, to).map_err(|fault| fault.to_string())?;
    let signature = giver.author_sign(unsigned.message());
    let signature = signature.map_err(|error| error.to_string())?;
    unsigned.signed(signature).map_err(|fault| fault.to_string())
}

impl PersonalSyncHost {
    /// Asks custody for this machine's first permission. Only the main machine's custody
    /// can give one, since it alone holds the key that owns the shared data.
    pub(crate) async fn take_first_permit(&self) -> Result<usize, String> {
        let Some(device) = self.listed() else {
            return Ok(0);
        };
        let (me, writers) = (device.author().map_err(|e| e.to_string())?, self.writers());
        let Some(space) = machines_of(&writers, &device.master()).space() else {
            return Ok(0);
        };
        let mut first = Vec::new();
        for access in [Access::Write, Access::Read] {
            if current(&writers, &me, &space, access).next().is_none() {
                let permit = device.shared_data_permit(access);
                first.push(permit.map_err(|refusal| refusal.to_string())?);
            }
        }
        self.record(first).await
    }

    /// Gives every other listed machine its permission, and renews one that is running
    /// down when that machine is connected.
    pub async fn give_permits(&self, days: u32) -> Result<usize, String> {
        let given = self.give_permits_at(now_ms(), days).await?;
        self.give_reading_grants().await?;
        Ok(given)
    }

    pub(crate) async fn give_permits_at(&self, now_ms: u64, days: u32) -> Result<usize, String> {
        self.take_first_permit().await?;
        let Some(device) = self.listed() else {
            return Ok(0);
        };
        let (me, writers) = (device.author().map_err(|e| e.to_string())?, self.writers());
        let master = device.master();
        let Some(space) = machines_of(&writers, &master).space() else {
            return Ok(0);
        };
        let lasts_ms = millis(DAY.saturating_mul(days.max(1)));
        let peers = self.known_peers().await.map_err(|e| e.to_string())?;
        let met = |machine: &Key| {
            let carrier = writers.carrier_of(machine);
            let mut peers = peers.iter().filter(|peer| peer.connected);
            peers.any(|peer| Some(peer.peer.to_bytes()) == carrier)
        };
        let mut given = Vec::new();
        for access in [Access::Write, Access::Read] {
            let mine = current(&writers, &me, &space, access).find(|mine| mine.holders().len() == 1);
            let Some(mine) = mine else { continue };
            for machine in writers.authors_of(&master).filter(|machine| *machine != me) {
                let held = current(&writers, &machine, &space, access).map(Permit::reach);
                for reach in due(held, met(&machine), now_ms, lasts_ms) {
                    given.push(give(device, mine, &reach, machine)?);
                }
            }
        }
        self.record(given).await
    }

    /// Puts permissions in the personal graph, where every machine finds them.
    async fn record(&self, permits: Vec<Permit>) -> Result<usize, String> {
        if permits.is_empty() {
            return Ok(0);
        }
        let given = permits.len();
        let events = permits.iter().map(|permit| PersonalGraphEvent::GivePermit {
            permit: permit.to_bytes(),
        });
        let events = events.collect();
        self.author(events).await.map_err(|error| error.to_string())?;
        self.refresh_keyring().await.map_err(|error| error.to_string())?;
        tracing::info!(given, "recorded permissions over this persona's shared data");
        Ok(given)
    }

    pub(super) fn writers(&self) -> GraphWriters {
        self.seals().0.read().unwrap().writers.clone()
    }
}

#[cfg(test)]
#[path = "shared_data_tests.rs"]
mod tests;
