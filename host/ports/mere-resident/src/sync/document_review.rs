// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Private review records over the existing personal sync carrier. The
//! ordinary graph grammar and all group lanes remain unchanged.
use super::domain_graph::CustodyWriter;
use super::personal_sync_host::PersonalSyncHost;
use crate::{
    reservoir_custody::{Protected, ReservoirCustody},
    retained_custody::RetainedSealing,
};
use catchment::{
    MereId,
    replica::{DomainHeader, DomainLog, DomainOperation, entry, envelope},
};
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::personal_graph_device_label;
use muniment::{Backend, RedbBackend};
use murm_sync::{JoinedSpace, SyncHooksList};
use pandect::document::review::{
    Outcome,
    paired::{self, Command, Fold, Ledger, Listing, Record},
    signed::{Actor, Audience, SignedApplication, SignedDecision},
};
use std::{
    path::Path,
    sync::{Arc, Weak},
};
use tokio::sync::Mutex;

mod endpoint;
#[cfg(test)]
mod tests;

const SEAL_CONTEXT: &str = "mere/private-review/v1";
type Log = DomainLog<Protected<RedbBackend>>;

pub(crate) struct PrivateReview {
    host: Weak<PersonalSyncHost>,
    log: Log,
    custody: RetainedSealing,
    writer: CustodyWriter,
    audience: Audience,
    local: Actor,
    serial: Mutex<()>,
    space: std::sync::Mutex<Option<JoinedSpace<DomainHeader>>>,
}

impl PrivateReview {
    pub(crate) async fn open(
        root: &Path,
        host: &Arc<PersonalSyncHost>,
        wallet: Arc<dyn ResidentCustody>,
        keys: &ReservoirCustody,
    ) -> Result<Arc<Self>, String> {
        let author = host
            .listed_writer()
            .ok_or("document review requires a listed device")?;
        let local = Actor {
            principal: author.persona().ok_or("listed device has no persona")?,
            device: host.node_id(),
            signing_key: author.public_key(),
        };
        let mut namespace = Vec::from(host.graph());
        namespace.extend_from_slice(&local.principal);
        let id = uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_OID,
            &[SEAL_CONTEXT.as_bytes(), &namespace].concat(),
        );
        let custody = (keys.for_lane)(format!("{SEAL_CONTEXT}/{id}"));
        custody.gate.writable()?;
        let path = root.join("document-review");
        std::fs::create_dir_all(&path).map_err(err)?;
        let backend = RedbBackend::open(path.join(format!("{id}.redb"))).map_err(err)?;
        let service = Arc::new(Self {
            host: Arc::downgrade(host),
            log: DomainLog::new(MereId(id), custody.protect(backend)),
            custody,
            writer: CustodyWriter(wallet),
            audience: Audience(host.graph()),
            local,
            serial: Mutex::new(()),
            space: std::sync::Mutex::new(None),
        });
        let principal = local.principal;
        service
            .log
            .recover(move |root, sealed| admits_review(principal, root, sealed))
            .await?;
        let (endpoint, peers) = host
            .space_parts()
            .ok_or("document review needs paired sync")?;
        let incoming = Arc::downgrade(&service);
        let space = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &peers,
            stickleback::lane_id(SEAL_CONTEXT, service.log.topic),
            service.log.store.clone(),
            service.log.topic,
            move |op| {
                let incoming = incoming.clone();
                async move {
                    let Some(service) = incoming.upgrade() else {
                        return false;
                    };
                    let _guard = service.serial.lock().await;
                    match service.accept(&op).await {
                        Ok(value) => value,
                        Err(error) => {
                            tracing::warn!(%error, "document review operation refused");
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
        *service.space.lock().map_err(err)? = Some(space);
        let lane = Arc::downgrade(&service);
        let rejudge = move || {
            let Some(service) = lane.upgrade() else {
                return false;
            };
            let Ok(space) = service.space.lock() else {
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
        host.register_sibling_topic(murm_sync::sync_overlay_topic(service.log.topic))
            .await
            .map_err(err)?;
        Ok(service)
    }

    pub(crate) async fn close(&self) -> Result<(), String> {
        let space = self.space.lock().map_err(err)?.take();
        if let Some(space) = space {
            space.leave_and_wait().await.map_err(err)?;
        }
        Ok(())
    }

    fn current(&self) -> Result<Arc<PersonalSyncHost>, String> {
        self.custody.gate.writable()?;
        if self.space.lock().map_err(err)?.is_none() {
            return Err("the personal review lane has closed".into());
        }
        let host = self
            .host
            .upgrade()
            .ok_or("the personal sync owner has closed")?;
        if !host.seals().current_reader(&self.local.principal) {
            return Err("the personal review lane is locked or unpaired".into());
        }
        Ok(host)
    }

    fn actor(&self, host: &PersonalSyncHost, device: [u8; 32]) -> Option<Actor> {
        if device == self.local.device {
            return Some(self.local);
        }
        let keys = host
            .seals()
            .listed_keys(&device, &personal_graph_device_label(host.graph()))?;
        (keys.master == self.local.principal && keys.carrier == device).then_some(Actor {
            principal: keys.master,
            device,
            signing_key: keys.author,
        })
    }

    async fn accept(&self, op: &DomainOperation) -> Result<bool, String> {
        // The dedicated device-document gate has already admitted this
        // connection. Retain signed ciphertext even if the paired device
        // has not yet installed the epoch for the body. Apply the listed
        // author checks when projecting the typed records.
        let principal = self.local.principal;
        self.log
            .accept(op, move |root, sealed| {
                admits_review(principal, root, sealed)
            })
            .await
    }

    fn decode(
        &self,
        host: &PersonalSyncHost,
        sealed: &stickleback::GroupCiphertext,
    ) -> Result<Record, String> {
        paired::unpack(&host.seals().open(sealed)?)
    }

    async fn project(
        &self,
        host: &PersonalSyncHost,
    ) -> Result<(Ledger, Vec<DomainOperation>), String> {
        let ops = self.log.operations().await?;
        let backend = self.log.store.backend();
        let mut ready = Vec::new();
        for op in &ops {
            let record = self.decode(host, &envelope(op)?)?;
            let device = op.header.extensions.device;
            let witness = format!("review-author/v1/{}", op.hash);
            let recorded = backend.get(&witness).await.map_err(err)?;
            let listed = match &recorded {
                Some(bytes) => {
                    let actor: Actor = paired::unpack(bytes)?;
                    if actor.device != device || actor.principal != self.local.principal {
                        return Err("invalid retained review signer witness".into());
                    }
                    Some(actor)
                },
                None => self.actor(host, device),
            };
            if let Some(actor) = listed {
                ready.push((actor, witness, recorded.is_none(), record));
            }
        }
        let mut ledger = Ledger::default();
        while !ready.is_empty() {
            let count = ready.len();
            let mut waiting = Vec::new();
            for (actor, witness, needs_witness, record) in ready {
                match ledger.record(self.audience, self.local.principal, &record, |signed| {
                    signed == actor
                }) {
                    Ok(Fold::Applied) => {
                        if needs_witness {
                            backend
                                .put(&witness, &paired::pack(&actor)?)
                                .await
                                .map_err(err)?;
                        }
                    },
                    Ok(Fold::MissingParent) => {
                        waiting.push((actor, witness, needs_witness, record))
                    },
                    Err(reason) => tracing::warn!(%reason, "invalid signed document review record"),
                }
            }
            if waiting.len() == count {
                break;
            }
            ready = waiting;
        }
        Ok((ledger, ops))
    }

    async fn read(&self) -> Result<Listing, String> {
        let _guard = self.serial.lock().await;
        let host = self.current()?;
        let (ledger, _) = self.project(&host).await?;
        Ok(ledger.listing(self.audience, self.local))
    }

    async fn command(&self, command: Command) -> Result<(), String> {
        let _guard = self.serial.lock().await;
        let host = self.current()?;
        let writer = host
            .listed_writer()
            .ok_or("document review requires a listed device")?;
        let (mut ledger, ops) = self.project(&host).await?;
        let record = match command {
            Command::Hold(proposal) => {
                if ledger.get(proposal.digest()?).is_some() {
                    return Ok(());
                }
                let owner = proposal.draft_edit()?.owner;
                if self.actor(&host, owner.device) != Some(owner) {
                    return Err("the named document owner is not a listed paired device".into());
                }
                Record::Hold(proposal)
            },
            Command::Decide {
                proposal,
                heads,
                accept,
            } => {
                let review = ledger.get(proposal).ok_or("proposal is unavailable")?;
                if review.heads() != heads {
                    return Err("review changed; reopen it".into());
                }
                let vote = review.plan_decision(accept)?;
                Record::Decide(SignedDecision::sign(
                    vote,
                    self.local,
                    self.audience,
                    writer.signer(),
                )?)
            },
            Command::Acknowledge(receipt) => {
                let review = ledger
                    .get(receipt.proposal)
                    .ok_or("proposal is unavailable")?;
                if review.proposal().draft_edit()?.owner != self.local {
                    return Err("not the owning device".into());
                }
                if review.receipts().any(|old| old == &receipt) {
                    return Ok(());
                }
                if review.outcome() == Outcome::Pending {
                    return Err("the proposal has no decision".into());
                }
                Record::Applied(SignedApplication::sign(
                    receipt,
                    self.local,
                    self.audience,
                    writer.signer(),
                )?)
            },
        };
        if ledger.record(self.audience, self.local.principal, &record, |actor| {
            actor == self.local
        })? != Fold::Applied
        {
            return Err("required proposal evidence is not available".into());
        }
        let bytes = paired::pack(&record)?;
        // The private carrier is scoped to this persona. Its negotiated
        // data epoch crosses devices; each backend is additionally sealed
        // with that device's wallet and never transfers those wallet keys.
        let sealed = host.seals().seal(&bytes)?;
        let history: Vec<_> = ops.iter().map(entry).collect();
        let op = self
            .log
            .sign(&self.writer, self.local.device, &history, &sealed)?;
        if !self.accept(&op).await? {
            return Err("review is waiting for causal records".into());
        }
        let space = self.space.lock().map_err(err)?;
        if let Some(space) = space.as_ref()
            && let Err(error) = space.publish(op)
        {
            tracing::warn!(%error, "document review queued for reconciliation");
        }
        Ok(())
    }
}

fn admits_review(
    principal: [u8; 32],
    root: [u8; 32],
    sealed: &stickleback::GroupCiphertext,
) -> Result<(), String> {
    if root != principal {
        return Err("review writer is outside the personal lane".into());
    }
    if sealed.ciphertext.len() > paired::WIRE_LIMIT + 4096 {
        return Err("sealed review exceeds its wire budget".into());
    }
    Ok(())
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
