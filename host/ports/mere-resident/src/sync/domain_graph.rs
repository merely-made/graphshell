// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Per-mere reconciliation over the resident's paired transport.

use super::personal_sync_host::{PersonalSyncHost, domain_media::DomainProtection};
use castellan_client::custody::KeySource;
use catchment::SessionId;
use catchment::replica::{DomainHeader, DomainLog, DomainOperation, DomainSigner, entry, envelope};
use dramatis_resident::custody_host::ResidentCustody;
use kernel::graph::{CapturedDelta, Graph};
use muniment::Backend;
use murm_sync::{JoinedSpace, SyncHooksList};
use p2panda_core::cbor::{decode_cbor_strict, encode_cbor};
use pandect::domain_graph::{GraphGrammar, GraphLine, GraphLineEvent, GraphLineRecord};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use stickleback::domain::{DomainGrammar, DomainProjection, LineEdit, RevisionId, fold_domain};
use tokio::sync::Mutex;

pub type GraphRecord = GraphLineRecord<CapturedDelta>;
pub type DomainView = DomainProjection<SessionId, GraphLine<Graph>>;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TimedRecord {
    at_ms: u64,
    record: GraphRecord,
}

struct TimedGrammar(GraphGrammar<Graph>);

impl DomainGrammar for TimedGrammar {
    type Line = SessionId;
    type State = GraphLine<Graph>;
    type Event = (u64, GraphLineEvent<CapturedDelta>);
    fn apply(
        &self,
        line: &SessionId,
        bases: &[&stickleback::domain::Revision<SessionId, Self::State>],
        event: &Self::Event,
    ) -> Result<Self::State, String> {
        kernel::time::with_replay_time(event.0, || self.0.apply(line, bases, &event.1))
    }
}

pub(crate) struct CustodyWriter(pub Arc<dyn ResidentCustody>);

impl DomainSigner for CustodyWriter {
    fn attest(&self, salt: &[u8]) -> Result<insigne::DerivedKeyAttestation, String> {
        self.0
            .attest(KeySource::Persona, None, salt)
            .map_err(|e| format!("domain writer attestation: {e:?}"))
    }
    fn sign_message(&self, salt: &[u8], message: &[u8]) -> Result<[u8; 64], String> {
        self.0
            .sign(KeySource::Persona, None, salt, message)
            .map_err(|e| format!("domain signature: {e:?}"))?
            .1
            .try_into()
            .map_err(|_| "custodian returned an invalid signature length".into())
    }
}

pub struct GraphReplica<B: Backend> {
    log: DomainLog<B>,
    transport: Arc<PersonalSyncHost>,
    protection: DomainProtection,
    writer: Arc<dyn DomainSigner + Send + Sync>,
    grammar: TimedGrammar,
    author_admission: Option<crate::GraphAdmissionValidator>,
    authoring: Arc<Mutex<()>>,
    generation: Arc<AtomicU64>,
    joined: Arc<std::sync::Mutex<Option<JoinedSpace<DomainHeader>>>>,
}

impl<B: Backend + Clone + Send + Sync + 'static> GraphReplica<B> {
    pub(crate) async fn attach(
        backend: B,
        transport: Arc<PersonalSyncHost>,
        writer: Arc<dyn DomainSigner + Send + Sync>,
        protection: DomainProtection,
        validate: crate::GraphValidator,
        author_admission: Option<crate::GraphAdmissionValidator>,
    ) -> Result<Self, String> {
        let log = DomainLog::new(protection.record.id, backend);
        let authoring = Arc::new(Mutex::new(()));
        let incoming = authoring.clone();
        let receiver = log.clone();
        let generation = Arc::new(AtomicU64::new(1));
        let received = generation.clone();
        let (endpoint, gossip) = transport
            .space_parts()
            .ok_or("domain sync requires gossip")?;
        let overlay = murm_sync::sync_overlay_topic(log.topic);
        let receiver_host = Arc::downgrade(&transport);
        let seals = transport.seals();
        let roster = transport.roster().await;
        log.recover(|root, sealed| {
            if roster.admits(&root) && seals.admits(&root, sealed) {
                Ok(())
            } else {
                Err("domain writer is outside the paired group".into())
            }
        })
        .await?;
        // Domain operations have their own writer checks. The peer asking
        // for the log must also pass the personal graph's door (D57, D64).
        let joined = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &gossip,
            stickleback::lane_id("mere/domain-log/v1", log.topic),
            log.store.clone(),
            log.topic,
            move |op| {
                let received = received.clone();
                let host = receiver_host.clone();
                let log = receiver.clone();
                let queue = incoming.clone();
                async move {
                    let Some(host) = host.upgrade() else {
                        return false;
                    };
                    let _guard = queue.lock().await;
                    match accept(&host, &log, &op).await {
                        Ok(inserted) => {
                            received.fetch_add(1, Ordering::SeqCst);
                            inserted
                        },
                        Err(reason) => {
                            tracing::warn!(%reason, "domain operation refused");
                            false
                        },
                    }
                }
            },
            SyncHooksList::<p2panda_core::Topic>::new(),
            transport.gate(),
        )
        .await
        .map_err(|e| e.to_string())?;
        let joined = Arc::new(std::sync::Mutex::new(Some(joined)));
        // A roster change must also close existing sessions. Never keep
        // the domain store alive through the longer-lived graph host.
        let weak = Arc::downgrade(&joined);
        let rejudge = move || {
            let Some(lane) = weak.upgrade() else { return false };
            let guard = lane.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(space) = guard.as_ref() else { return false };
            space.rejudge();
            true
        };
        transport.follow(rejudge.clone());
        // A peer can dial between joining and registering the follower.
        rejudge();
        transport
            .register_sibling_topic(overlay)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            log,
            transport,
            protection,
            writer,
            grammar: TimedGrammar(GraphGrammar::new(validate)),
            author_admission,
            authoring,
            joined,
            generation,
        })
    }

    pub async fn media<'a>(
        &'a self,
        owner: &'a crate::resident_blobs::ResidentBlobCustody,
    ) -> Result<super::personal_sync_host::domain_media::DomainMedia<'a>, String> {
        if !std::ptr::eq(self.transport.blobs(), owner.blobs().as_ref()) {
            return Err("domain media belongs to another device store".into());
        }
        Ok(self.media_from_cache(owner.domain_media_cache().await?))
    }

    /// Media access uses this same registered mere and the live custody gates.
    pub(crate) fn media_from_cache<'a>(
        &'a self,
        cache: &'a super::personal_sync_host::domain_media::DomainMediaCache,
    ) -> super::personal_sync_host::domain_media::DomainMedia<'a> {
        super::personal_sync_host::domain_media::DomainMedia {
            sync: &self.transport,
            cache,
            protection: &self.protection,
        }
    }

    pub(crate) fn generation(&self) -> (u64, u64) {
        (
            self.generation.load(Ordering::SeqCst),
            self.transport.seals().revision(),
        )
    }

    pub(crate) fn check_access(&self) -> Result<(), String> {
        if self
            .joined
            .lock()
            .map_err(|_| "domain sync unavailable")?
            .is_none()
        {
            return Err("this domain owner has closed".into());
        }
        self.protection.writable()
    }

    pub(crate) async fn shutdown(&self) -> Result<(), String> {
        let joined = {
            let _guard = self.authoring.lock().await;
            self.joined
                .lock()
                .map_err(|_| "domain sync unavailable")?
                .take()
        };
        if let Some(joined) = joined {
            joined.leave_and_wait().await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) async fn close(self) -> Result<(), String> {
        self.shutdown().await
    }

    fn project(&self, ops: &[DomainOperation]) -> Result<DomainView, String> {
        self.check_access()?;
        if !self.transport.seals().can_write() {
            return Err("the domain is waiting for its device group key".into());
        }
        let history = ops.iter().map(entry).collect::<Vec<_>>();
        fold_domain(&self.grammar, &history, |i| {
            let group = envelope(&ops[i])?;
            let opaque = self.transport.seals().open(&group)?;
            let clear = self.protection.apply("operation", &opaque, false)?;
            let timed = decode_cbor_strict::<TimedRecord, _>(clear.as_slice())
                .or_else(|_| {
                    decode_cbor_strict::<GraphRecord, _>(clear.as_slice())
                        .map(|record| TimedRecord { at_ms: 0, record })
                })
                .map_err(|e| e.to_string())?;
            Ok(LineEdit {
                line: timed.record.line,
                bases: timed.record.bases,
                event: (timed.at_ms, timed.record.event),
            })
        })
        .map_err(|e| e.to_string())
    }

    pub async fn view(&self) -> Result<DomainView, String> {
        let _guard = self.authoring.lock().await;
        self.view_of(&self.log).await
    }

    async fn view_of<S: Backend + Clone + Send + Sync + 'static>(
        &self,
        log: &DomainLog<S>,
    ) -> Result<DomainView, String> {
        let ops = log.operations().await?;
        let mut view = self.project(&ops)?;
        let parked = log.pending_operations().await?;
        view.pending
            .extend(parked_dependencies(&ops, &parked, &view.pending));
        view.pending.sort_by_key(|item| item.operation);
        view.rejected.extend(log.refused_operations().await?);
        Ok(view)
    }

    pub async fn author(&self, record: GraphRecord) -> Result<RevisionId, String> {
        let _guard = self.authoring.lock().await;
        self.check_access()?;
        let device = self.transport.node_id();
        if self
            .log
            .pending_operations()
            .await?
            .iter()
            .any(|op| op.header.extensions.device == device)
        {
            return Err("this writer is waiting for its predecessor".into());
        }
        let ops = self.log.operations().await?;
        let view = self.project(&ops)?;
        let pending = view
            .pending
            .iter()
            .map(|op| op.operation)
            .collect::<std::collections::BTreeSet<_>>();
        if ops
            .iter()
            .any(|op| op.header.extensions.device == device && pending.contains(op.hash.as_bytes()))
        {
            return Err("this writer is waiting for causal parents".into());
        }
        let bases = record
            .bases
            .iter()
            .map(|id| view.revisions.get(id).ok_or("domain revision unavailable"))
            .collect::<Result<Vec<_>, _>>()?;
        if record
            .bases
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != bases.len()
        {
            return Err("domain edit repeats a revision".into());
        }
        let mint = matches!(record.event, GraphLineEvent::Mint | GraphLineEvent::Fork);
        if mint && view.heads.contains_key(&record.line) {
            return Err("domain line already exists".into());
        }
        if !matches!(record.event, GraphLineEvent::Fork)
            && bases.iter().any(|base| {
                !view
                    .heads
                    .get(&base.line)
                    .is_some_and(|heads| heads.contains(&base.id))
            })
        {
            return Err("domain edit names a stale local revision".into());
        }
        let at_ms = u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_millis(),
        )
        .map_err(|e| e.to_string())?;
        let state = kernel::time::with_replay_time(at_ms, || {
            self.grammar.0.apply(&record.line, &bases, &record.event)
        })?;
        if let Some(check) = &self.author_admission {
            let empty = Graph::default();
            check(
                bases.first().map(|b| &b.state.graph).unwrap_or(&empty),
                &state.graph,
            )?;
        }
        let clear = encode_cbor(&TimedRecord { at_ms, record }).map_err(|e| e.to_string())?;
        let sealed =
            self.transport
                .seals()
                .seal(&self.protection.apply("operation", &clear, true)?)?;
        let history = ops
            .iter()
            .filter(|op| !pending.contains(op.hash.as_bytes()))
            .map(entry)
            .collect::<Vec<_>>();
        let op = self.log.sign(
            self.writer.as_ref(),
            self.transport.node_id(),
            &history,
            &sealed,
        )?;
        let id = *op.hash.as_bytes();
        accept(&self.transport, &self.log, &op).await?;
        self.generation.fetch_add(1, Ordering::SeqCst);
        // The durable log is authoritative. A subscriber that missed this live
        // publication can still pull it through the next reconciliation round.
        let joined = self.joined.lock().map_err(|_| "domain sync unavailable")?;
        if let Err(error) = joined.as_ref().ok_or("domain sync closed")?.publish(op) {
            tracing::warn!(%error, "domain revision queued for reconciliation")
        }
        Ok(id)
    }
}

// Only admitted operations have unique writer positions. Walk parked dependencies
// by signed hash so competing claims remain visible until the log decides their slot.
fn parked_dependencies(
    committed: &[DomainOperation],
    parked: &[DomainOperation],
    blocked: &[stickleback::PendingCausalOperation],
) -> Vec<stickleback::PendingCausalOperation> {
    use std::collections::{BTreeMap, BTreeSet};
    let known: BTreeSet<_> = committed.iter().map(|op| *op.hash.as_bytes()).collect();
    let mut depends = BTreeMap::new();
    for item in blocked {
        depends.insert(item.operation, item.missing.clone());
    }
    for op in parked {
        let item = entry(op);
        depends.insert(
            item.operation,
            item.backlink.into_iter().chain(item.parents).collect(),
        );
    }
    parked
        .iter()
        .map(|op| {
            let operation = *op.hash.as_bytes();
            let mut todo = depends[&operation].clone();
            let mut visited = BTreeSet::new();
            let mut missing = BTreeSet::new();
            while let Some(id) = todo.pop() {
                if visited.insert(id) {
                    if let Some(next) = depends.get(&id) {
                        todo.extend(next);
                    } else if !known.contains(&id) {
                        missing.insert(id);
                    }
                }
            }
            stickleback::PendingCausalOperation {
                operation,
                missing: missing.into_iter().collect(),
            }
        })
        .collect()
}

async fn accept<B: Backend + Clone + Send + Sync + 'static>(
    host: &PersonalSyncHost,
    log: &DomainLog<B>,
    op: &DomainOperation,
) -> Result<bool, String> {
    let roster = host.roster().await;
    let seals = host.seals();
    log.accept(op, |root, sealed| {
        if roster.admits(&root) && seals.admits(&root, sealed) {
            Ok(())
        } else {
            Err("domain writer is outside the paired group".into())
        }
    })
    .await
}

#[cfg(test)]
#[path = "domain_graph_tests.rs"]
pub(crate) mod tests;
