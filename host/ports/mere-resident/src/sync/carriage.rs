use std::collections::HashMap;

use p2panda_core::prune::PruneFlag;
use p2panda_core::{Hash, Operation, Topic};
use sporran::BlindedSlotId;
use personae::{Ed25519Keypair, Ed25519PublicKey, Ed25519Signature};
use serde::{Deserialize, Serialize};
use stickleback::{Admission, OperationPolicy, Reject, StoreTarget};

const CARRIAGE_TOPIC_CONTEXT: &str = "mere.graphshell.carriage.topic.v1";

const LEASE_SIGNING_CONTEXT: &[u8] = b"mere.graphshell.carriage.lease.v1";

pub fn carriage_log(slot: BlindedSlotId) -> [u8; 32] {
    slot.0
}

pub const CARRIAGE_ABSOLUTE_CEILING_MS: u64 = 30 * 24 * 60 * 60 * 1000;

pub fn carriage_topic(graph: [u8; 32]) -> [u8; 32] {
    blake3::derive_key(CARRIAGE_TOPIC_CONTEXT, &graph)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriageExt {
    pub graph: [u8; 32],
    pub slot: BlindedSlotId,
    pub issue: u64,
    pub expires_at_ms: u64,
    pub prune_flag: PruneFlag,
    pub issuer_signature: Vec<u8>,
}

fn lease_message(
    graph: [u8; 32],
    slot: BlindedSlotId,
    issue: u64,
    expires_at_ms: u64,
    payload: Hash,
) -> Vec<u8> {
    let mut message = Vec::with_capacity(LEASE_SIGNING_CONTEXT.len() + 32 + 32 + 8 + 8 + 32);
    message.extend_from_slice(LEASE_SIGNING_CONTEXT);
    message.extend_from_slice(&graph);
    message.extend_from_slice(&slot.0);
    message.extend_from_slice(&issue.to_le_bytes());
    message.extend_from_slice(&expires_at_ms.to_le_bytes());
    message.extend_from_slice(payload.as_bytes());
    message
}

pub const LEASE_KEY_SALT: &[u8] = b"mere.graphshell/carriage-lease-key/v1";

pub trait LeaseKey: Send + Sync {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String>;
}

impl LeaseKey for Ed25519Keypair {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        Ok(Ed25519Keypair::sign(self, message).to_bytes().to_vec())
    }
}

pub fn sign_lease(
    issuer: &(impl LeaseKey + ?Sized),
    graph: [u8; 32],
    slot: BlindedSlotId,
    issue: u64,
    expires_at_ms: u64,
    payload: Hash,
) -> Result<Vec<u8>, String> {
    issuer.sign(&lease_message(graph, slot, issue, expires_at_ms, payload))
}

pub fn verify_lease(ext: &CarriageExt, payload: Hash, trusted_roots: &[[u8; 32]]) -> bool {
    let Ok(signature_bytes) = <[u8; 64]>::try_from(ext.issuer_signature.as_slice()) else {
        return false;
    };
    let message = lease_message(ext.graph, ext.slot, ext.issue, ext.expires_at_ms, payload);
    let signature = Ed25519Signature::from_bytes(&signature_bytes);
    trusted_roots.iter().any(|root| {
        Ed25519PublicKey::from_bytes(root)
            .map(|key| key.verify(&message, &signature))
            .unwrap_or(false)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldLease {
    pub issue: u64,
    pub payload: Hash,
    pub expires_at_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarriageCeilings {
    pub device_max_ttl_ms: Option<u64>,
    pub grant_expires_at_ms: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct CarriageAdmissionPolicy {
    graph: [u8; 32],
    now_ms: u64,
    trusted_roots: Vec<[u8; 32]>,
    ceilings: CarriageCeilings,
    held: Option<HashMap<BlindedSlotId, HeldLease>>,
}

impl CarriageAdmissionPolicy {
    pub fn new(
        graph: [u8; 32],
        now_ms: u64,
        trusted_roots: Vec<[u8; 32]>,
        ceilings: CarriageCeilings,
        held: Option<HashMap<BlindedSlotId, HeldLease>>,
    ) -> Self {
        Self {
            graph,
            now_ms,
            trusted_roots,
            ceilings,
            held,
        }
    }
}

impl OperationPolicy<CarriageExt> for CarriageAdmissionPolicy {
    type LogId = [u8; 32];

    fn admit(&self, operation: &Operation<CarriageExt>) -> Result<Admission<[u8; 32]>, Reject> {
        let ext = &operation.header.extensions;

        if ext.graph != self.graph {
            return Err(Reject::new(
                "carriage-wrong-graph",
                "operation addresses another graph's carriage topic",
            ));
        }

        if !ext.prune_flag.is_set() {
            return Err(Reject::new(
                "carriage-history-not-pruned",
                "carriage is a slot, never history; the prune flag is mandatory",
            ));
        }
        let Some(payload) = operation.header.payload_hash else {
            return Err(Reject::new(
                "carriage-missing-payload",
                "a carriage slot carries its record; a bodiless operation has nothing to lease",
            ));
        };
        if ext.expires_at_ms <= self.now_ms {
            return Err(Reject::new(
                "carriage-lease-expired",
                "an expired lease is refused at intake, not stored and purged later",
            ));
        }

        if ext.expires_at_ms > self.now_ms.saturating_add(CARRIAGE_ABSOLUTE_CEILING_MS) {
            return Err(Reject::new(
                "carriage-exceeds-absolute-ceiling",
                "lease outlives the stack-wide backstop",
            ));
        }
        if let Some(ttl) = self.ceilings.device_max_ttl_ms {
            if ext.expires_at_ms > self.now_ms.saturating_add(ttl) {
                return Err(Reject::new(
                    "carriage-exceeds-device-ttl",
                    "lease outlives the device's carriage TTL",
                ));
            }
        }
        if let Some(grant_expiry) = self.ceilings.grant_expires_at_ms {
            if ext.expires_at_ms > grant_expiry {
                return Err(Reject::new(
                    "carriage-outlives-grant",
                    "lease outlives the authority it serves",
                ));
            }
        }

        if !verify_lease(ext, payload, &self.trusted_roots) {
            return Err(Reject::new(
                "carriage-untrusted-issuer",
                "lease signature verifies against no trusted persona root",
            ));
        }

        let Some(held) = &self.held else {
            return Err(Reject::new(
                "carriage-order-unknown",
                "held-slot view unavailable; refusing rather than pruning on partial information",
            ));
        };
        let previous = held.get(&ext.slot);
        if let Some(previous) = previous {
            if ext.issue <= previous.issue {
                return Err(Reject::new(
                    "carriage-stale-issue",
                    "a late replacement cannot resurrect a superseded slot",
                ));
            }
        }

        let target = StoreTarget::new(
            Topic::from(carriage_topic(self.graph)),
            carriage_log(ext.slot),
        );
        let admission = Admission::prune_before_current(target);
        Ok(match previous {
            Some(previous) => admission.erasing_payloads([previous.payload]),
            None => admission,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarriageRetentionReason {
    Live,
    ProposalBlocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetainedLease {
    pub slot: BlindedSlotId,
    pub expires_at_ms: u64,
    pub reason: CarriageRetentionReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarriagePurgeBlocker {
    HeldViewUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarriagePurgeProposal {
    pub retain: Vec<RetainedLease>,
    pub expired: Vec<BlindedSlotId>,
    pub blockers: Vec<CarriagePurgeBlocker>,
}

impl CarriagePurgeProposal {
    pub fn is_executable(&self) -> bool {
        self.blockers.is_empty()
    }
}

pub fn propose_carriage_purge(
    now_ms: u64,
    held: Option<&HashMap<BlindedSlotId, HeldLease>>,
) -> CarriagePurgeProposal {
    let Some(held) = held else {
        return CarriagePurgeProposal {
            retain: Vec::new(),
            expired: Vec::new(),
            blockers: vec![CarriagePurgeBlocker::HeldViewUnavailable],
        };
    };
    let mut retain = Vec::new();
    let mut expired = Vec::new();
    let mut slots: Vec<_> = held.iter().collect();
    slots.sort_by_key(|(slot, _)| **slot);
    for (slot, lease) in slots {
        if lease.expires_at_ms <= now_ms {
            expired.push(*slot);
        } else {
            retain.push(RetainedLease {
                slot: *slot,
                expires_at_ms: lease.expires_at_ms,
                reason: CarriageRetentionReason::Live,
            });
        }
    }
    CarriagePurgeProposal {
        retain,
        expired,
        blockers: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
