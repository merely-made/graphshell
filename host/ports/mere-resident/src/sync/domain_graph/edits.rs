use super::*;
use mere_overmap::wire::graph_change::EditsAt;
use p2panda_store::operations::OperationStore;

const STEPS: usize = 64;

impl<B: Backend + Clone + Send + Sync + 'static> GraphReplica<B> {
    /// A device restart can leave a prefix of a plain line on the mesh.
    /// Compare the accepted operations, not a newly replayed graph: replay
    /// stamps implicit visits with the operation's time. Never turn a peer's
    /// later changes into a diff back to our older snapshot.
    pub(crate) async fn carried_prefix(
        &self,
        view: &DomainView,
        mut at: RevisionId,
        parts: &[Vec<CapturedDelta>],
        trashed: bool,
    ) -> Result<usize, String> {
        let mut steps = Vec::new();
        loop {
            let revision = view.accepted.get(&at).ok_or(CHANGED)?;
            steps.push(at);
            match revision.bases.as_slice() {
                [] => break,
                [base] if steps.len() <= parts.len() + usize::from(trashed) => at = *base,
                _ => return Err(CHANGED.into()),
            }
        }
        let mut progress = 0;
        for (index, id) in steps.into_iter().rev().enumerate() {
            let key = p2panda_core::Hash::from_bytes(id);
            let op: Option<DomainOperation> = self
                .log
                .store
                .get_operation(&key)
                .await
                .map_err(|e| e.to_string())?;
            let event = self.opened(&op.ok_or(CHANGED)?)?.record.event;
            match event {
                GraphLineEvent::Mint if index == 0 => (),
                GraphLineEvent::Edit { entries } if index > 0 => {
                    check_part(
                        parts.get(progress),
                        entries.iter().map(|entry| &entry.delta),
                    )?;
                    progress += 1;
                },
                GraphLineEvent::Trash if trashed && progress == parts.len() => (),
                _ => return Err(CHANGED.into()),
            }
        }
        Ok(progress)
    }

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
            let op: Option<DomainOperation> = self
                .log
                .store
                .get_operation(&id)
                .await
                .map_err(|e| e.to_string())?;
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

const CHANGED: &str = "A carried session changed on the mesh. Resolve it before continuing.";

fn check_part<'a>(
    part: Option<&Vec<CapturedDelta>>,
    saved: impl Iterator<Item = &'a CapturedDelta>,
) -> Result<(), String> {
    if saved.eq(part.ok_or(CHANGED)?.iter()) {
        Ok(())
    } else {
        Err(CHANGED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_does_not_undo_a_peers_edit() {
        let node = |url: &str| CapturedDelta::ReplayAddNodeWithIdIfMissing {
            id: uuid::Uuid::new_v4().to_string(),
            url: url.into(),
            position: [0.0; 2],
        };
        let expected = vec![node("mere:a"), node("mere:b")];
        let mut arrived = expected.clone();
        check_part(Some(&expected), arrived.iter()).unwrap();
        arrived[1] = node("mere:peer");
        assert!(check_part(Some(&expected), arrived.iter()).is_err());
        assert!(check_part(None, arrived.iter()).is_err());
    }
}
