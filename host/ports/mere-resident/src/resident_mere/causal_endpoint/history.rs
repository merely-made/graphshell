use super::*;

pub(in crate::resident_mere) fn lines(view: &DomainView) -> BTreeMap<SessionId, (SessionId, RevisionId)> {
    let mut lines = BTreeMap::new();
    for (line, heads) in &view.heads {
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
    view.revisions
        .values()
        .filter(|revision| {
            let mut bases = revision.bases.iter();
            bases.any(|base| view.revisions[base].line != revision.line)
        })
        .map(|revision| revision.line)
        .collect()
}
