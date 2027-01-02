use super::held_edits::{HeldEdits, at_once};
use super::personal_seals::PersonalGraphSeals;
use super::personal_sync_host::{PersonalSyncHost, domain_media::DomainProtection};
use castellan_client::custody::KeySource;
use catchment::SessionId;
use catchment::replica::{
    DomainHeader, DomainLog, DomainOperation, DomainSigner, Refusal, SignedBy, entry, envelope,
};
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::SyncRoster;
use kernel::graph::{CapturedDelta, Graph};
use notochord::permits::Place;
use muniment::Backend;
use murm_sync::{JoinedSpace, SyncHooksList};
use p2panda_core::cbor::{decode_cbor_strict, encode_cbor};
use pandect::domain_graph::{GraphGrammar, GraphLine, GraphLineEvent, GraphLineRecord};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use stickleback::GroupCiphertext;
use stickleback::domain::{DomainGrammar, DomainProjection, LineEdit, RevisionId};
use tokio::sync::Mutex;

mod edits;
mod history;
pub(crate) mod promotion;
pub(crate) mod references;
mod verdicts;
use history::History;
use verdicts::Verdicts;

pub type GraphRecord = GraphLineRecord<CapturedDelta>;
pub type DomainView = DomainProjection<SessionId, GraphLine<Graph>>;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TimedRecord {
    at_ms: u64,
    record: GraphRecord,
    // Some(empty) on the mint of a carried media line keeps pre-v1
    // readers from displaying an empty or partly transferred session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    media_v1: Option<Vec<promotion::Binding>>,
}

struct TimedGrammar {
    judging: GraphGrammar<Graph>,
    judged: GraphGrammar<Graph>,
}

struct TimedEvent {
    at_ms: u64,
    judged: bool,
    transfers: Option<promotion::Transfers>,
    event: GraphLineEvent<CapturedDelta>,
}

impl DomainGrammar for TimedGrammar {
    type Line = SessionId;
    type State = GraphLine<Graph>;
    type Event = TimedEvent;
    fn apply(
        &self,
        line: &SessionId,
        bases: &[&stickleback::domain::Revision<SessionId, Self::State>],
        event: &Self::Event,
    ) -> Result<Self::State, String> {
        let grammar = if event.judged {
            &self.judged
        } else {
            &self.judging
        };
        let state = kernel::time::with_replay_time(event.at_ms, || grammar.apply(line, bases, &event.event))?;
        if let Some(transfers) = &event.transfers {
            transfers.verify(&state.graph)?;
        }
        Ok(state)
    }
}

#[derive(Default)]
struct Folded {
    at: Option<(u64, u64)>,
    view: Arc<DomainView>,
    history: Arc<History>,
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
    place: Arc<Place>,
    writer: Arc<dyn DomainSigner + Send + Sync>,
    grammar: TimedGrammar,
    author_admission: Option<crate::GraphAdmissionValidator>,
    authoring: Arc<Mutex<()>>,
    folded: std::sync::Mutex<Folded>,
    verdicts: Verdicts<B>,
    generation: Arc<AtomicU64>,
    joined: Arc<std::sync::Mutex<Option<JoinedSpace<DomainHeader>>>>,
    held: Mutex<Option<HeldEdits>>,
}

impl<B: Backend + Clone + Send + Sync + 'static> GraphReplica<B> {
    pub(crate) async fn attach(
        backend: B,
        transport: Arc<PersonalSyncHost>,
        writer: Arc<dyn DomainSigner + Send + Sync>,
        protection: DomainProtection,
        place: Place,
        validate: crate::GraphValidator,
        author_admission: Option<crate::GraphAdmissionValidator>,
    ) -> Result<Self, String> {
        let place = Arc::new(place);
        let verdicts = Verdicts::new(backend.clone());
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
        let lists = transport.seals().lists();
        judge_held(&transport, &log, &place).await?;
        let held = HeldEdits::follow(lists, {
            let (host, log) = (receiver_host.clone(), log.clone());
            let (queue, received) = (authoring.clone(), generation.clone());
            let place = place.clone();
            move || {
                let (host, log) = (host.clone(), log.clone());
                let (queue, received) = (queue.clone(), received.clone());
                let place = place.clone();
                async move {
                    let Some(host) = host.upgrade() else {
                        return false;
                    };
                    let _guard = queue.lock().await;
                    match judge_held(&host, &log, &place).await {
                        Ok(0) => {},
                        Ok(_) => {
                            received.fetch_add(1, Ordering::SeqCst);
                        },
                        Err(reason) => tracing::warn!(%reason, "held domain edits not judged"),
                    }
                    true
                }
            }
        });
        let arrives_at = place.clone();
        let joined = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &gossip,
            stickleback::lane_id("mere/domain-log/v1", log.topic),
            log.store.clone(),
            log.topic,
            move |op| {
                let (received, place) = (received.clone(), arrives_at.clone());
                let host = receiver_host.clone();
                let log = receiver.clone();
                let queue = incoming.clone();
                async move {
                    let Some(host) = host.upgrade() else {
                        return false;
                    };
                    let _guard = queue.lock().await;
                    match accept(&host, &log, &place, &op).await {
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
        let weak = Arc::downgrade(&joined);
        let rejudge = move || {
            let Some(lane) = weak.upgrade() else { return false };
            let guard = lane.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(space) = guard.as_ref() else { return false };
            space.rejudge();
            true
        };
        transport.follow(rejudge.clone());
        rejudge();
        transport
            .register_sibling_topic(overlay)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            log,
            transport,
            protection,
            place,
            writer,
            grammar: TimedGrammar {
                judging: GraphGrammar::new(validate),
                judged: GraphGrammar::new(Arc::new(|_, _| Ok(()))),
            },
            author_admission,
            authoring,
            folded: Default::default(),
            verdicts,
            joined,
            held: Mutex::new(Some(held)),
            generation,
        })
    }

    pub(crate) async fn judged_by(mut self, judge: Option<[u8; 32]>) -> Result<Self, String> {
        self.verdicts.recall(judge).await?;
        Ok(self)
    }

    pub async fn media<'a>(
        &'a self,
        owner: &'a crate::resident_blobs::ResidentBlobCustody,
    ) -> Result<super::personal_sync_host::domain_media::DomainMedia<'a>, String> {
        if !std::ptr::eq(self.transport.blobs(), owner.blobs().as_ref()) {
            return Err("domain media belongs to another device store".into());
        }
        self.view().await?;
        Ok(self.media_from_cache(owner.domain_media_cache().await?))
    }

    pub(crate) fn media_from_cache<'a>(
        &'a self,
        cache: &'a super::personal_sync_host::domain_media::DomainMediaCache,
    ) -> super::personal_sync_host::domain_media::DomainMedia<'a> {
        super::personal_sync_host::domain_media::DomainMedia {
            sync: &self.transport,
            cache,
            protection: &self.protection,
            transferred: self.transferred(),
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
        if let Some(held) = self.held.lock().await.take() {
            held.stop().await;
        }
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
        self.verdicts.keep(1).await;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) async fn close(self) -> Result<(), String> {
        self.shutdown().await
    }

    fn check_readable(&self) -> Result<(), String> {
        self.check_access()?;
        if !self.transport.seals().can_write() {
            return Err("the domain is waiting for its device group key".into());
        }
        Ok(())
    }

    fn folded(&self) -> std::sync::MutexGuard<'_, Folded> {
        self.folded
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn opened(&self, op: &DomainOperation) -> Result<TimedRecord, String> {
        let opaque = self.transport.seals().open(&envelope(op)?)?;
        let clear = self.protection.apply("operation", &opaque, false)?;
        decode_cbor_strict::<TimedRecord, _>(clear.as_slice())
            .or_else(|_| {
                decode_cbor_strict::<GraphRecord, _>(clear.as_slice())
                    .map(|record| TimedRecord { at_ms: 0, record, media_v1: None })
            })
            .map_err(|e| e.to_string())
    }

    pub async fn view(&self) -> Result<Arc<DomainView>, String> {
        let _guard = self.authoring.lock().await;
        self.current().await
    }

    async fn current(&self) -> Result<Arc<DomainView>, String> {
        if let Err(reason) = self.check_readable() {
            *self.folded() = Folded::default();
            return Err(reason);
        }
        let at = self.generation();
        let held = {
            let mut folded = self.folded();
            if folded.at == Some(at) {
                return Ok(folded.view.clone());
            }
            std::mem::take(&mut *folded)
        };
        let same_keys = held.at.is_some_and(|(_, keys)| keys == at.1);
        let kept = same_keys.then_some((held.view, held.history));
        let continued = match kept {
            Some((view, history)) => {
                let kept = (Arc::unwrap_or_clone(view), Arc::unwrap_or_clone(history));
                self.fold(&self.log, kept).await.ok()
            },
            None => None,
        };
        let (view, history) = match continued {
            Some(folded) => folded,
            None => self.fold(&self.log, Default::default()).await?,
        };
        self.check_readable()?;
        let view = Arc::new(view);
        self.verdicts.add(view.accepted.keys());
        self.verdicts.keep(verdicts::BATCH).await;
        *self.folded() = Folded {
            at: Some(at),
            view: view.clone(),
            history: Arc::new(history),
        };
        Ok(view)
    }

    async fn fold<S: Backend + Clone + Send + Sync + 'static>(
        &self,
        log: &DomainLog<S>,
        (mut view, mut history): (DomainView, History),
    ) -> Result<(DomainView, History), String> {
        let read = history.read_on(log).await?;
        self.extend(&mut view, &mut history, &read)?;
        let parked = log.pending_operations().await?;
        view.pending
            .extend(parked_dependencies(history.entries(), &parked, &view.pending));
        view.pending.sort_by_key(|item| item.operation);
        view.rejected.extend(log.refused_operations().await?);
        Ok((view, history))
    }

    pub async fn author(&self, record: GraphRecord) -> Result<RevisionId, String> {
        self.author_carrying(record, None).await
    }

    pub(crate) async fn author_carrying(
        &self,
        record: GraphRecord,
        transferred: Option<&promotion::Bindings>,
    ) -> Result<RevisionId, String> {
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
        let view = self.current().await?;
        let known = self.folded().history.clone();
        let pending = view
            .pending
            .iter()
            .map(|op| op.operation)
            .collect::<BTreeSet<_>>();
        if pending.iter().any(|id| known.device(id) == Some(device)) {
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
            .collect::<BTreeSet<_>>()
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
            self.grammar.judging.apply(&record.line, &bases, &record.event)
        })?;
        if let Some(check) = &self.author_admission {
            let empty = Graph::default();
            check(
                bases.first().map(|b| &b.state.graph).unwrap_or(&empty),
                &state.graph,
            )?;
        }
        let media_v1 = transferred
            .map(|all| all.for_edit(&self.protection, &state.graph, &known.transferred))
            .transpose()?;
        let clear = encode_cbor(&TimedRecord { at_ms, record, media_v1 }).map_err(|e| e.to_string())?;
        let sealed =
            self.transport
                .seals()
                .seal(&self.protection.apply("operation", &clear, true)?)?;
        let history = known
            .entries()
            .iter()
            .filter(|entry| !pending.contains(&entry.operation))
            .cloned()
            .collect::<Vec<_>>();
        let op = self.sign(&self.log, &history, &sealed)?;
        let id = *op.hash.as_bytes();
        let (roster, seals) = (self.transport.roster().await, self.transport.seals());
        self.log
            .accept(&op, |by, sealed| {
                admit(&roster, &seals, &self.place, by, sealed).map_err(at_once)
            })
            .await?;
        self.verdicts.add([&id]);
        self.generation.fetch_add(1, Ordering::SeqCst);
        let joined = self.joined.lock().map_err(|_| "domain sync unavailable")?;
        if let Err(error) = joined.as_ref().ok_or("domain sync closed")?.publish(op) {
            tracing::warn!(%error, "domain revision queued for reconciliation")
        }
        Ok(id)
    }

    /// Signs with this machine's listed key. Only a test host lacks one.
    fn sign<L: Backend + Clone + Send + Sync + 'static>(
        &self,
        log: &DomainLog<L>,
        history: &[stickleback::CausalEntry<u64>],
        sealed: &GroupCiphertext,
    ) -> Result<DomainOperation, String> {
        let device = self.transport.node_id();
        match self.transport.listed_writer() {
            Some(machine) => log.sign_as_machine(machine, device, history, sealed),
            None => log.sign(self.writer.as_ref(), device, history, sealed),
        }
    }
}

fn parked_dependencies(
    committed: &[stickleback::CausalEntry<u64>],
    parked: &[DomainOperation],
    blocked: &[stickleback::PendingCausalOperation],
) -> Vec<stickleback::PendingCausalOperation> {
    let known: BTreeSet<_> = committed.iter().map(|entry| entry.operation).collect();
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
    place: &Place,
    op: &DomainOperation,
) -> Result<bool, String> {
    let roster = host.roster().await;
    let seals = host.seals();
    log.accept(op, |signed, sealed| admit(&roster, &seals, place, signed, sealed))
        .await
}

async fn judge_held<B: Backend + Clone + Send + Sync + 'static>(
    host: &PersonalSyncHost,
    log: &DomainLog<B>,
    place: &Place,
) -> Result<usize, String> {
    let (roster, seals) = (host.roster().await, host.seals());
    log.recover(|signed, sealed| admit(&roster, &seals, place, signed, sealed))
        .await
}

fn admit(
    roster: &SyncRoster,
    seals: &PersonalGraphSeals,
    place: &Place,
    signed: SignedBy,
    sealed: &GroupCiphertext,
) -> Result<(), Refusal> {
    let root = seals.root_of(signed, place)?;
    (roster.admits(&root) && seals.admits(&root, sealed))
        .then_some(())
        .ok_or_else(|| Refusal::Never("domain writer is outside the paired group".into()))
}

#[cfg(test)]
#[path = "domain_graph_tests.rs"]
pub(crate) mod tests;
