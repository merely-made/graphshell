use super::personal_sync_host::PersonalSyncHost;
use super::private_lane::{PrivateLane, Purpose};
use crate::reservoir_custody::ReservoirCustody;
use catchment::replica::DomainOperation;
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::personal_graph_device_label;
use muniment::Backend;
use pandect::document::review::{
    Outcome,
    paired::{self, Command, Fold, Ledger, Listing, Record},
    signed::{Actor, Audience, SignedApplication, SignedDecision},
};
use std::{path::Path, sync::Arc};

mod endpoint;
#[cfg(test)]
mod tests;

const LANE: Purpose = Purpose {
    context: "mere/private-review/v1",
    directory: "document-review",
    name: "document review",
    limit: paired::WIRE_LIMIT,
};

pub(crate) struct PrivateReview {
    lane: Arc<PrivateLane>,
    audience: Audience,
}

impl std::ops::Deref for PrivateReview {
    type Target = PrivateLane;
    fn deref(&self) -> &PrivateLane {
        &self.lane
    }
}

impl PrivateReview {
    pub(crate) async fn open(
        root: &Path,
        host: &Arc<PersonalSyncHost>,
        wallet: Arc<dyn ResidentCustody>,
        keys: &ReservoirCustody,
    ) -> Result<Arc<Self>, String> {
        Ok(Arc::new(Self {
            lane: PrivateLane::open(LANE, root, host, wallet, keys).await?,
            audience: Audience(host.graph()),
        }))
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

    async fn project(
        &self,
        host: &PersonalSyncHost,
    ) -> Result<(Ledger, Vec<DomainOperation>), String> {
        let ops = self.log.operations().await?;
        let backend = self.log.store.backend();
        let mut ready = Vec::new();
        for op in &ops {
            let record: Record = paired::unpack(&self.unseal(host, op)?)?;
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
        self.append(&host, &ops, &paired::pack(&record)?).await?;
        Ok(())
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
