//! A joint review stays private to one Incipit ticket. Hest gets the
//! opaque invocation and terminal status, never the selected material.
use super::{Completion, EffectClass, End, Pending, Refusal};
use crate::{
    Budget, Host, Outcome,
    joint::{Owners, Report, Review, Tool},
};

impl Pending {
    /// Prepare a joint guest bound to the activated command. The caller
    /// supplies the exact provider it resolved at this generation.
    ///
    /// # Errors
    /// Refuse a replaced provider, different command, or effect mismatch.
    pub fn review_joint<P>(
        &self,
        host: &Host,
        bytes: &[u8],
        budget: Budget,
        generation: u64,
        propose: impl FnOnce(&Tool<'_>) -> Result<Review<P>, String>,
    ) -> Result<Review<P>, String> {
        if generation != self.ticket.generation || self.operation.effect != EffectClass::DomainTruth
        {
            return Err("joint command changed or lacks the domain effect".into());
        }
        let request_id = self.request_id();
        let tool = Tool {
            host,
            bytes,
            budget,
            request_id: &request_id,
            command: self.operation.id,
            generation,
        };
        let review = propose(&tool)?;
        if review.call() != &tool.call()? {
            return Err("proposal belongs to another command or provider".into());
        }
        Ok(review)
    }

    /// Finish once. Re-resolve the current provider immediately before this
    /// call. The caller can inspect every receipt even on a partial write.
    ///
    /// # Errors
    /// Reject mismatched tickets, replacements or invalid selections before
    /// submission. Owners still recheck their authority and revision at use.
    pub fn apply_joint<O: Owners>(
        mut self,
        current_bytes: &[u8],
        generation: u64,
        review: Review<O::Proposal>,
        selected: &[u32],
        owners: &mut O,
    ) -> Result<Completion<Vec<Report<O::Receipt>>>, Refusal> {
        let call = review.call();
        if generation != self.ticket.generation
            || call.generation != generation
            || call.digest != proofs::Hash::sha256(current_bytes).to_oci()
        {
            return Err(Refusal::Replaced(self.operation.id.into()));
        }
        if call.request_id != self.request_id()
            || call.command != self.operation.id
            || self.operation.effect != EffectClass::DomainTruth
        {
            return Err(Refusal::Incompatible(self.operation.id.into()));
        }
        let reports = review.run(selected, owners).map_err(Refusal::Invalid)?;
        let end = conclusion(&reports);
        self.finish(self.ticket.clone(), generation, end, reports)
    }
}

fn conclusion<R>(reports: &[Report<R>]) -> End {
    let mut done = false;
    let mut refusal = None;
    for report in reports.iter().filter(|r| r.selected) {
        if let Some(reason) = &report.issue {
            return End::Incomplete(reason.clone());
        }
        match &report.outcome {
            Outcome::Applied(_) | Outcome::Durable(_) => done = true,
            Outcome::Submitted | Outcome::Accepted => {
                return End::Incomplete("owner confirmation pending".into());
            },
            Outcome::Refused(reason) => refusal = Some(End::Refused(reason.clone())),
            Outcome::Stale => refusal = Some(End::Stale),
            Outcome::Unattempted => {},
        }
    }
    match (done, refusal) {
        (true, Some(_)) => End::Incomplete("some owners already applied changes".into()),
        (false, Some(stop)) => stop,
        (true, None) => End::Done,
        (false, None) => End::Cancelled,
    }
}

#[test]
fn never_complete_a_partial_or_uncertain_command() {
    let row = |slot, outcome| Report {
        slot,
        selected: true,
        issue: None,
        outcome,
    };
    assert!(matches!(
        conclusion(&[row(0, Outcome::Applied(())), row(1, Outcome::Stale)]),
        End::Incomplete(_)
    ));
    assert!(matches!(
        conclusion(&[row(0, Outcome::Accepted)]),
        End::Incomplete(_)
    ));
    assert!(matches!(
        conclusion(&[row(0, Outcome::Unattempted), row(1, Outcome::Stale)]),
        End::Stale
    ));
    let mut r = row(0, Outcome::Durable(()));
    r.issue = Some("missing result".into());
    assert!(matches!(conclusion(&[r]), End::Incomplete(_)));
}
