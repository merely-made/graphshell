use super::*;
use mere_overmap::wire::graph_change::EditsAt;
use p2panda_store::operations::OperationStore;

const STEPS: usize = 64;

impl<B: Backend + Clone + Send + Sync + 'static> GraphReplica<B> {
    /// The edits that lead from one head to another, or none where they are
    /// far apart or anything but plain edits lies between.
    pub(crate) async fn edits_between(
        &self,
        view: &DomainView,
        from: RevisionId,
        to: RevisionId,
    ) -> Result<Option<Vec<EditsAt>>, String> {
        let (mut at, mut steps) = (to, Vec::new());
        while at != from {
            let Some(revision) = view.accepted.get(&at) else {
                return Ok(None);
            };
            let [base] = revision.bases[..] else {
                return Ok(None);
            };
            if steps.len() == STEPS {
                return Ok(None);
            }
            steps.push(std::mem::replace(&mut at, base));
        }
        let mut edits = Vec::new();
        for id in steps.into_iter().rev() {
            let id = p2panda_core::Hash::from_bytes(id);
            let op: Option<DomainOperation> =
                self.log.store.get_operation(&id).await.map_err(|e| e.to_string())?;
            let timed = self.opened(&op.ok_or("an accepted edit is no longer in the log")?)?;
            let GraphLineEvent::Edit { entries } = timed.record.event else {
                return Ok(None);
            };
            let at_ms = timed.at_ms;
            edits.push(EditsAt { at_ms, entries });
        }
        Ok(Some(edits))
    }
}
