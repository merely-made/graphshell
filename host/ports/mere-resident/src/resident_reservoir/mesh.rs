//! Sealed personal replication carries the home catalog and the source
//! ledger. Records, validators and histories stay on their own routes.
use super::*;
use crate::sync::{
    personal_sync_host::PersonalSyncHost,
    private_lane::{PrivateLane, Purpose},
};
use catchment::{Home, HomeId, Replication};
use pandect::common_graph::Ledger;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tokio::sync::{Mutex, Notify};

const LANE: Purpose = Purpose {
    context: "mere/private-homes/v1",
    directory: "personal-homes",
    name: "personal homes",
    limit: 8 * 1024 * 1024,
};
const SCHEMA: &str = "mere.reservoir.personal-home/v1";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    schema: String,
    persona: PersonaId,
    home: Home,
    records: Vec<MereRecord>,
    links: Ledger,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Frame {
    async fn capture(store: &homes::Store, home: Home) -> Result<Self, String> {
        if home.replication != Replication::Personal {
            return Err("local home".into());
        }
        let rows = store.records_in(home.id).ok_or("unknown Mere")?;
        Ok(Self {
            schema: SCHEMA.into(),
            persona: store.persona(),
            links: common::ledger(store, home.id).await?,
            records: rows.values().cloned().collect(),
            home,
        })
    }

    fn validate(&self, persona: PersonaId) -> Result<(), String> {
        if self.schema != SCHEMA
            || self.home.replication != Replication::Personal
            || self.persona != persona
        {
            return Err("wrong personal home envelope".into());
        }
        let mut keys = BTreeSet::new();
        for record in &self.records {
            if record.persona != persona
                || record.schema != catchment::MERE_RECORD_SCHEMA
                || self.home.id.partition(persona, &record.domain) != record.id
                || !keys.insert(record.id)
            {
                return Err("wrong home partition".into());
            }
        }
        Ledger::empty(self.home.id).merge(&self.links, |id| keys.contains(&id))?;
        Ok(())
    }

    async fn merge(&self, store: &mut homes::Store) -> Result<bool, String> {
        self.validate(store.persona())?;
        let id = self.home.id;
        let mut changed = store
            .merge_replica(self.persona, self.home.clone())
            .await
            .map_err(err)?;
        for row in &self.records {
            if let Some(old) = store.records_in(id).and_then(|rows| rows.get(&row.domain))
                && old.vault != row.vault
            {
                return Err("conflicting vault bindings".into());
            }
            let (_, added) = store
                .ensure_in(id, row.domain.clone(), row.created_at_ms, row.vault)
                .await
                .map_err(err)?;
            changed |= added;
        }
        let mut ledger = common::ledger(store, id).await?;
        if ledger.merge(&self.links, |key| store.home_of(key) == Some(id))? {
            store.save_links(id, &ledger).await.map_err(err)?;
            changed = true;
        }
        Ok(changed)
    }
}

pub(crate) struct Mesh {
    lane: Arc<PrivateLane>,
    stop: Arc<Notify>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Mesh {
    pub(crate) async fn open(
        root: &Path,
        host: &Arc<PersonalSyncHost>,
        reservoir: &ResidentReservoir,
        activation: Option<crate::resident_mere::coverage::Activation>,
    ) -> Result<Self, String> {
        let lane = PrivateLane::open(LANE, root, host, reservoir.custody()).await?;
        let stop = Arc::new(Notify::new());
        let activity = reservoir.shared.changed.clone();
        lane.on_change(activity.clone());
        let shared = Arc::downgrade(&reservoir.shared);
        let task = tokio::spawn({
            let lane = lane.clone();
            let stop = stop.clone();
            async move {
                loop {
                    tokio::select! {
                        _=stop.notified()=>break,
                        _=activity.notified()=>{}
                    }
                    let Some(owner) = shared.upgrade() else { break };
                    match reconcile(&lane, &owner).await {
                        Ok(records) => {
                            if let Some(active) = &activation {
                                active.serve(records).await;
                            }
                        },
                        Err(reason) => tracing::warn!(%reason,"personal home sync incomplete"),
                    }
                }
            }
        });
        if let Err(reason) = reconcile(&lane, &reservoir.shared).await {
            tracing::warn!(%reason,"personal homes waiting for sync");
        }
        Ok(Self {
            lane,
            stop,
            task: Mutex::new(Some(task)),
        })
    }

    pub(crate) async fn close(&self) -> Result<(), String> {
        self.stop.notify_one();
        if let Some(task) = self.task.lock().await.take() {
            task.await.map_err(err)?
        }
        self.lane.close().await
    }
}
impl Drop for Mesh {
    fn drop(&mut self) {
        self.stop.notify_one()
    }
}

async fn reconcile(lane: &PrivateLane, shared: &Shared) -> Result<Vec<MereRecord>, String> {
    let _serial = lane.serial.lock().await;
    let host = lane.current()?;
    let mut operations = lane.log.operations().await?;
    let mut seen = BTreeMap::<HomeId, Vec<Frame>>::new();
    let mut store = shared.store().await?;
    let before: BTreeSet<_> = store.all_records().map(|r| r.id).collect();
    for op in &operations {
        let frame: Frame = match lane
            .unseal(&host, op)
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(err))
        {
            Ok(record) => record,
            Err(reason) => {
                tracing::warn!(%reason, "unavailable home record");
                continue;
            },
        };
        let id = frame.home.id;
        match frame.merge(&mut store).await {
            Ok(true) => shared.publish(&store),
            Ok(false) => {},
            Err(reason) => {
                // A narrower policy may already be durable even if a
                // downstream partition could not be opened.
                shared.catalog.refresh(&store);
                tracing::warn!(%reason, "personal home record not applied");
            },
        }
        seen.entry(id).or_default().push(frame);
    }
    let enrolled: Vec<_> = store
        .homes()
        .filter(|h| h.replication == Replication::Personal)
        .collect();
    for home in enrolled {
        let current = Frame::capture(&store, home).await?;
        if seen
            .get(&current.home.id)
            .is_some_and(|v| v.contains(&current))
        {
            continue;
        }
        let bytes = serde_json::to_vec(&current).map_err(err)?;
        if bytes.len() > LANE.limit {
            return Err("personal home exceeds the record limit".into());
        }
        operations.push(lane.append(&host, &operations, &bytes).await?);
    }
    Ok(store
        .all_records()
        .filter(|r| !before.contains(&r.id))
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::paired_devices::{pair, wait};
    use catchment::{HomeAccess, SessionId};
    use pandect::common_graph::{Assertion, Reference};
    use uuid::Uuid;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn paired_homes_exchange_links_and_withdrawals_but_not_the_local_target() {
        let tmp = tempfile::tempdir().unwrap();
        let identity = personae::InMemoryProvider::from_seed([0x73; 32]);
        let (left, right) = pair(&identity, tmp.path()).await;
        let ar = tmp.path().join("homes-a");
        let br = tmp.path().join("homes-b");
        let a = ResidentReservoir::open(&ar, left.keys.clone())
            .await
            .unwrap();
        let b = ResidentReservoir::open(&br, right.keys.clone())
            .await
            .unwrap();
        let private = a
            .create_home("This device".into(), HomeAccess::default())
            .await
            .unwrap();
        let other = a
            .create_home("Study".into(), HomeAccess::default())
            .await
            .unwrap();
        let pick = |home| {
            a.shared
                .enroll(None, None, home, DomainId::new("notes").unwrap())
        };
        let ra = pick(other.id).await.unwrap();
        let rb = pick(private.id).await.unwrap();
        let reference = |r: MereRecord| Reference {
            kind: pandect::common_graph::Kind::Resource,
            store: r.id,
            session: SessionId(Uuid::new_v4()),
            node: Uuid::new_v4(),
        };
        let assertion = Assertion {
            id: Uuid::new_v4(),
            source: reference(ra),
            target: reference(rb),
            predicate: Uuid::new_v4(),
            via: "knot-editor".into(),
            created_at_ms: 1,
        };
        let mut ledger = Ledger::empty(other.id);
        ledger.assert(assertion.clone()).unwrap();
        a.shared
            .store()
            .await
            .unwrap()
            .save_links(other.id, &ledger)
            .await
            .unwrap();
        let ma = Mesh::open(&ar, &left.host, &a, None).await.unwrap();
        let mb = Mesh::open(&br, &right.host, &b, None).await.unwrap();
        assert!(ma.lane.log.operations().await.unwrap().len() <= 2);
        assert!(b.meres().await.unwrap().is_empty());
        a.configure_home(&other, other.access.clone(), Replication::Personal)
            .await
            .unwrap();
        wait("opted-in source and link", async || {
            let store = b.shared.store().await.unwrap();
            common::ledger(&store, other.id)
                .await
                .is_ok_and(|l| l == ledger)
        })
        .await;
        assert!(b.homes().await.unwrap().iter().all(|h| h.id != private.id));
        let material = b.meres().await.unwrap();
        assert_eq!(material.len(), 1);
        assert_eq!(material[0].id, assertion.source.store);
        for op in ma.lane.log.operations().await.unwrap() {
            let bytes = ma.lane.unseal(&left.host, &op).unwrap();
            let frame: Frame = serde_json::from_slice(&bytes).unwrap();
            assert_ne!(frame.home.id, private.id);
            assert!(frame.records.iter().all(|r| r.id != assertion.target.store));
            assert!(!String::from_utf8(bytes).unwrap().contains("This device"));
        }
        assert!(ledger.withdraw(assertion.id));
        b.shared
            .store()
            .await
            .unwrap()
            .save_links(other.id, &ledger)
            .await
            .unwrap();
        b.shared.changed.notify_one();
        wait("withdrawal on the source device", async || {
            let store = a.shared.store().await.unwrap();
            common::ledger(&store, other.id)
                .await
                .is_ok_and(|l| l == ledger)
        })
        .await;
        // Disconnect updates from each other, then reconcile. Hold
        // both lane locks to ensure the owner choices are concurrent.
        let ag = ma.lane.serial.lock().await;
        let bg = mb.lane.serial.lock().await;
        let restricted = |extra: &str| HomeAccess {
            named: Some(["both".to_owned(), extra.to_owned()].into()),
            ..Default::default()
        };
        for (reservoir, name) in [(&a, "left"), (&b, "right")] {
            let current = reservoir
                .shared
                .store()
                .await
                .unwrap()
                .home(other.id)
                .unwrap();
            reservoir
                .configure_home(&current, restricted(name), Replication::Personal)
                .await
                .unwrap();
        }
        drop((ag, bg));
        wait("concurrent grants narrow at both devices", async || {
            let first = a.shared.store().await.unwrap().home(other.id).unwrap();
            let second = b.shared.store().await.unwrap().home(other.id).unwrap();
            first.conflicted()
                && first == second
                && first.access.allows("both")
                && !first.access.allows("left")
                && !first.access.allows("right")
        })
        .await;
        let preview = a.shared.store().await.unwrap().home(other.id).unwrap();
        a.configure_home(&preview, HomeAccess::default(), Replication::Personal)
            .await
            .unwrap();
        wait("owner reconciliation", async || {
            let current = b.shared.store().await.unwrap().home(other.id).unwrap();
            !current.conflicted() && current.access.allows("right")
        })
        .await;
        ma.close().await.unwrap();
        mb.close().await.unwrap();
        drop((ma, mb, a, b));
        left.stop().await;
        right.stop().await;
    }
}
