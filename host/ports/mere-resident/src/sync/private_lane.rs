//! One person's sealed record log, shared only between their listed devices.
use super::held_edits::{HeldEdits, at_once};
use super::personal_sync_host::PersonalSyncHost;
use crate::{
    reservoir_custody::{Protected, ReservoirCustody},
    retained_custody::RetainedSealing,
};
use catchment::{
    MereId,
    replica::{DomainHeader, DomainLog, DomainOperation, Refusal, SignedBy, entry, envelope},
};
use muniment::RedbBackend;
use notochord::permits::Place;
use murm_sync::{JoinedSpace, SyncHooksList};
use pandect::document::review::signed::Actor;
use std::{
    path::Path,
    sync::{Arc, Weak},
};
use tokio::sync::Mutex;

pub(crate) struct Purpose {
    pub context: &'static str,
    pub directory: &'static str,
    pub name: &'static str,
    pub limit: usize,
}

pub(crate) struct PrivateLane {
    changed: std::sync::OnceLock<Arc<tokio::sync::Notify>>,
    pub id: MereId,
    purpose: Purpose,
    place: Place,
    host: Weak<PersonalSyncHost>,
    pub log: DomainLog<Protected<RedbBackend>>,
    pub custody: RetainedSealing,
    writer: stickleback::Writer,
    pub local: Actor,
    pub serial: Mutex<()>,
    pub space: std::sync::Mutex<Option<JoinedSpace<DomainHeader>>>,
    held: std::sync::Mutex<Option<HeldEdits>>,
}

impl PrivateLane {
    pub(crate) fn on_change(&self, signal: Arc<tokio::sync::Notify>) {
        self.changed.get_or_init(|| signal);
    }

    fn signal(&self) {
        if let Some(signal) = self.changed.get() {
            signal.notify_one();
        }
    }

    pub async fn open(
        purpose: Purpose,
        root: &Path,
        host: &Arc<PersonalSyncHost>,
        keys: &ReservoirCustody,
    ) -> Result<Arc<Self>, String> {
        let name = purpose.name;
        let context = purpose.context;
        let author = host
            .listed_writer()
            .ok_or_else(|| format!("{name} requires a listed device"))?;
        let local = Actor {
            principal: author.persona().ok_or("listed device has no persona")?,
            device: host.node_id(),
            signing_key: author.public_key(),
        };
        let mut namespace = Vec::from(host.graph());
        namespace.extend_from_slice(&local.principal);
        let id = uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_OID,
            &[context.as_bytes(), &namespace].concat(),
        );
        let custody = (keys.for_lane)(format!("{context}/{id}"));
        custody.gate.writable()?;
        let path = root.join(purpose.directory);
        std::fs::create_dir_all(&path).map_err(err)?;
        let backend = RedbBackend::open(path.join(format!("{id}.redb"))).map_err(err)?;
        let place = Place::new(&["mere", purpose.directory]).map_err(err)?;
        let lane = Arc::new(Self {
            changed: Default::default(),
            id: MereId(id),
            purpose,
            place,
            host: Arc::downgrade(host),
            log: DomainLog::new(MereId(id), custody.protect(backend)),
            custody,
            writer: author.clone(),
            local,
            serial: Mutex::new(()),
            space: std::sync::Mutex::new(None),
            held: std::sync::Mutex::new(None),
        });
        let lists = host.seals().lists();
        lane.log.recover(lane.admits(host)).await?;
        let (endpoint, peers) = host
            .space_parts()
            .ok_or_else(|| format!("{name} needs paired sync"))?;
        let incoming = Arc::downgrade(&lane);
        let space = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &peers,
            stickleback::lane_id(context, lane.log.topic),
            lane.log.store.clone(),
            lane.log.topic,
            move |op| {
                let incoming = incoming.clone();
                async move {
                    let Some(lane) = incoming.upgrade() else {
                        return false;
                    };
                    let _guard = lane.serial.lock().await;
                    match lane.accept(&op).await {
                        Ok(value) => value,
                        Err(error) => {
                            tracing::warn!(%error, "{name} operation refused");
                            false
                        },
                    }
                }
            },
            SyncHooksList::<p2panda_core::Topic>::new(),
            host.private_persona_gate(local.principal)?,
        )
        .await
        .map_err(err)?;
        *lane.space.lock().map_err(err)? = Some(space);
        let weak = Arc::downgrade(&lane);
        let held = HeldEdits::follow(lists, {
            let lane = weak.clone();
            move || Self::judge_held(lane.clone())
        });
        *lane.held.lock().map_err(err)? = Some(held);
        let rejudge = move || {
            let Some(lane) = weak.upgrade() else {
                return false;
            };
            let Ok(space) = lane.space.lock() else {
                return false;
            };
            let Some(space) = space.as_ref() else {
                return false;
            };
            space.rejudge();
            true
        };
        host.follow(rejudge.clone());
        rejudge();
        host.register_sibling_topic(murm_sync::sync_overlay_topic(lane.log.topic))
            .await
            .map_err(err)?;
        Ok(lane)
    }

    /// False once the lane or its host has gone.
    async fn judge_held(lane: Weak<Self>) -> bool {
        let Some(lane) = lane.upgrade() else {
            return false;
        };
        let Some(host) = lane.host.upgrade() else {
            return false;
        };
        let _guard = lane.serial.lock().await;
        if let Err(error) = lane.log.recover(lane.admits(&host)).await {
            tracing::warn!(%error, "held {} records not judged", lane.purpose.name);
        }
        lane.signal();
        true
    }

    pub async fn close(&self) -> Result<(), String> {
        let held = self.held.lock().map_err(err)?.take();
        if let Some(held) = held {
            held.stop().await;
        }
        let space = self.space.lock().map_err(err)?.take();
        if let Some(space) = space {
            space.leave_and_wait().await.map_err(err)?;
        }
        Ok(())
    }

    pub fn current(&self) -> Result<Arc<PersonalSyncHost>, String> {
        let name = self.purpose.name;
        self.custody.gate.writable()?;
        if self.space.lock().map_err(err)?.is_none() {
            return Err(format!("the {name} lane has closed"));
        }
        let host = self
            .host
            .upgrade()
            .ok_or("the personal sync owner has closed")?;
        if !host.seals().current_reader(&self.local.principal) {
            return Err(format!("the {name} lane is locked or unpaired"));
        }
        Ok(host)
    }

    fn admits(
        &self,
        host: &PersonalSyncHost,
    ) -> impl Fn(SignedBy, &stickleback::GroupCiphertext) -> Result<(), Refusal> + Send + Sync + 'static
    {
        let (principal, name, seals) = (self.local.principal, self.purpose.name, host.seals());
        let (limit, place) = (self.purpose.limit + 4096, self.place.clone());
        move |signed, sealed| {
            if sealed.ciphertext.len() > limit {
                let why = format!("sealed {name} record exceeds its wire budget");
                return Err(Refusal::Never(why));
            }
            if seals.root_of(signed, &place)? != principal {
                let why = format!("{name} writer is outside the personal lane");
                return Err(Refusal::Never(why));
            }
            Ok(())
        }
    }

    pub(super) async fn accept(&self, op: &DomainOperation) -> Result<bool, String> {
        let host = self
            .host
            .upgrade()
            .ok_or("the personal sync owner has closed")?;
        let accepted = self.log.accept(op, self.admits(&host)).await?;
        if accepted {
            self.signal();
        }
        Ok(accepted)
    }

    pub fn unseal(&self, host: &PersonalSyncHost, op: &DomainOperation) -> Result<Vec<u8>, String> {
        host.seals().open(&envelope(op)?)
    }

    /// Seals, signs and publishes one record. The caller holds `serial`.
    pub async fn append(
        &self,
        host: &PersonalSyncHost,
        ops: &[DomainOperation],
        record: &[u8],
    ) -> Result<DomainOperation, String> {
        let name = self.purpose.name;
        let sealed = host.seals().seal(record)?;
        let history: Vec<_> = ops.iter().map(entry).collect();
        let op = self
            .log
            .sign_as_machine(&self.writer, self.local.device, &history, &sealed)?;
        let admits = self.admits(host);
        let taken = self.log.accept(&op, |by, sealed| admits(by, sealed).map_err(at_once));
        if !taken.await? {
            return Err(format!("{name} is waiting for causal records"));
        }
        let space = self.space.lock().map_err(err)?;
        if let Some(space) = space.as_ref()
            && let Err(error) = space.publish(op.clone())
        {
            tracing::warn!(%error, "{name} queued for reconciliation");
        }
        Ok(op)
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
