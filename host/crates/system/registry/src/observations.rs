use crate::diagnostics::{DiagnosticPacket, DiagnosticReceiver, IngressAccessError, IngressStats};
use apparatus_core::{
    Admission, Batch, Cursor, ObservationMetadata, ObservationStore, RetentionLimits, RunId,
    SourceBootId, SourceId, StoreError,
};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedDiagnostic<P> {
    pub ingress_boot: SourceBootId,
    pub ingress_sequence: u64,
    pub ingress_receipt_time: Duration,
    pub payload: P,
}

pub struct DiagnosticProjection<P> {
    pub payload: P,
    pub encoded_bytes: usize,
    pub metadata: ObservationMetadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectError {
    Ingress(IngressAccessError),
    Store(StoreError),
}

#[derive(Clone, Debug)]
pub struct CollectionReport {
    pub ingress: IngressStats,
    pub drained: usize,
    pub filtered: usize,
    pub retained: usize,
    pub rejected: usize,
}

#[derive(Clone, Debug)]
pub struct CollectedBatch<P> {
    pub observations: Batch<CollectedDiagnostic<P>>,
    pub ingress_boot: SourceBootId,
    pub ingress: Option<IngressStats>,
}

pub struct RegistryCollector<P> {
    receiver: DiagnosticReceiver,
    store: ObservationStore<CollectedDiagnostic<P>>,
    boot: SourceBootId,
    ingress: Option<IngressStats>,
}

impl<P> RegistryCollector<P> {
    pub fn new(
        receiver: DiagnosticReceiver,
        run: RunId,
        source: SourceId,
        boot: SourceBootId,
        limits: RetentionLimits,
    ) -> Self {
        Self {
            receiver,
            store: ObservationStore::new(run, source, limits),
            boot,
            ingress: None,
        }
    }

    pub fn cursor(&self) -> Cursor {
        self.store.cursor()
    }

    pub fn collect(
        &mut self,
        now: Duration,
        max_records: usize,
        mut project: impl FnMut(&DiagnosticPacket) -> Option<DiagnosticProjection<P>>,
    ) -> Result<CollectionReport, CollectError> {
        self.store.expire(now).map_err(CollectError::Store)?;
        let available = u64::MAX - self.store.stats().next_sequence;
        if max_records > 0 && available == 0 {
            return Err(CollectError::Store(StoreError::SequenceExhausted));
        }
        let max_records = max_records.min(usize::try_from(available).unwrap_or(usize::MAX));
        let batch = self
            .receiver
            .try_drain(max_records)
            .map_err(CollectError::Ingress)?;
        self.ingress = Some(batch.stats);
        let mut report = CollectionReport {
            ingress: batch.stats,
            drained: batch.packets.len(),
            filtered: 0,
            retained: 0,
            rejected: 0,
        };
        for packet in batch.packets {
            let Some(projected) = project(&packet) else {
                report.filtered += 1;
                continue;
            };
            let bytes = projected
                .encoded_bytes
                .checked_add(28)
                .and_then(|n| n.checked_add(self.boot.0.len()))
                .unwrap_or(usize::MAX);
            let payload = CollectedDiagnostic {
                ingress_boot: self.boot.clone(),
                ingress_sequence: packet.sequence,
                ingress_receipt_time: packet.receipt_time,
                payload: projected.payload,
            };
            match self
                .store
                .record(payload, bytes, projected.metadata, now)
                .map_err(CollectError::Store)?
            {
                Admission::Retained(_) => report.retained += 1,
                Admission::Rejected { .. } => report.rejected += 1,
            }
        }
        Ok(report)
    }

    pub fn set_retention_limits(
        &mut self,
        limits: RetentionLimits,
        now: Duration,
    ) -> Result<(), StoreError> {
        self.store.set_limits(limits, now)
    }
}

impl<P: Clone> RegistryCollector<P> {
    pub fn read(
        &mut self,
        cursor: &mut Cursor,
        max_records: usize,
        now: Duration,
    ) -> Result<CollectedBatch<P>, StoreError> {
        Ok(CollectedBatch {
            observations: self.store.read(cursor, now, max_records)?,
            ingress_boot: self.boot.clone(),
            ingress: self.ingress,
        })
    }
}

#[cfg(test)]
mod tests;
