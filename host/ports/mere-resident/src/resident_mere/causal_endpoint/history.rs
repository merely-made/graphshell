use super::*;

// A device can open an additional Mere before its owner's history arrives.
// Its deterministic empty starter is not an independent journal. Presenting
// it alongside an authored line lets a single-document owner settle onto the
// starter by UUID order and retire the very identity we just carried over.
// Keep the log untouched, including the starter if it ever acquired edits.
fn unused_starter(mere: &MereRecord, view: &DomainView) -> Option<SessionId> {
    if view.heads.len() < 2 || mere.id == MereId::derive(mere.persona, &mere.domain) {
        return None;
    }
    let initial = initial_session(mere).line;
    let heads = view.heads.get(&initial)?;
    if heads.len() != 1 || heads.iter().any(|id| !view.accepted[id].bases.is_empty()) {
        return None;
    }
    view.heads
        .values()
        .flatten()
        .any(|id| !view.accepted[id].bases.is_empty() && !view.revisions[id].state.trashed)
        .then_some(initial)
}

pub(in crate::resident_mere) fn lines(
    mere: &MereRecord,
    view: &DomainView,
) -> BTreeMap<SessionId, (SessionId, RevisionId)> {
    let starter = unused_starter(mere, view);
    let mut lines = BTreeMap::new();
    for (line, heads) in &view.heads {
        if Some(*line) == starter {
            continue;
        }
        for (index, head) in heads.iter().enumerate() {
            let alias = if index == 0 {
                *line
            } else {
                SessionId(uuid::Uuid::new_v5(line.as_uuid(), head))
            };
            lines.insert(alias, (*line, *head));
        }
    }
    lines
}

pub(super) fn live(view: &DomainView, line: &SessionId) -> Vec<RevisionId> {
    view.heads[line]
        .iter()
        .filter(|id| !view.revisions[*id].state.trashed)
        .copied()
        .collect()
}

pub(super) fn shared(view: &DomainView, line: &SessionId) -> BTreeSet<RevisionId> {
    let heads = &view.heads[line];
    if heads.len() < 2 {
        return BTreeSet::new();
    }
    view.shared_bases(heads)
}

pub(super) fn forks(view: &DomainView) -> BTreeSet<SessionId> {
    view.accepted
        .values()
        .filter(|revision| {
            let mut bases = revision.bases.iter();
            bases.any(|base| view.accepted[base].line != revision.line)
        })
        .map(|revision| revision.line)
        .collect()
}

#[cfg(test)]
impl MereRoutes {
    // Model opening on the receiving device before the carried edits arrive.
    // In either delivery order the accepted set has the same independent mint.
    pub(crate) async fn seed_starter(&self, mere: &MereRecord) -> SessionId {
        let replica = self.inner.causal_served.lock().await[&mere.route_key()].clone();
        let mint = initial_session(mere);
        let line = mint.line;
        if !replica.view().await.unwrap().heads.contains_key(&line) {
            replica.author(mint).await.unwrap();
        }
        line
    }
}
