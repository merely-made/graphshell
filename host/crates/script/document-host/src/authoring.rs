//! Map a granted DOM subtree to invocation-local slots. The owner keeps
//! raw node IDs, document instance and revision behind the WIT boundary.
use crate::mere::script::document::{
    AppendArgs, ApplyBatch, Block, DocumentView, InsertArgs, Mutation, SetTextArgs,
};
use crate::{DocumentScript, TurnOutcome, dom_view};
use authoring_host::tree::exports::mere::authoring::tree::{Change, Node, Operation};
use authoring_host::{Outcome, Owner, Rejection, Request};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "mere.authoring.tree/1";

pub struct TreeTarget {
    instance: u64,
    root: u64,
    table: Vec<(u64, Option<u64>, String, String)>,
}

pub type TreeProposal = Request<TreeTarget, u64, Vec<Operation>>;

/// The application supplies the current instance, and checks the grant at
/// disclosure, preflight and submission. Locking or revocation can intervene.
pub struct TreeOwner<'a> {
    pub document: &'a mut DocumentScript,
    pub instance: u64,
    pub admitted: &'a dyn Fn(&str, u64) -> bool,
}

impl TreeOwner<'_> {
    /// # Errors
    /// Refuse invalid identity, denied access or a missing subtree.
    pub fn offer(
        &self,
        id: String,
        author: String,
        root: u64,
    ) -> Result<Request<TreeTarget, u64, Vec<Node>>, String> {
        if id.is_empty() || author.is_empty() || !(self.admitted)(&author, root) {
            return Err("subtree not granted".into());
        }
        let view = dom_view::snapshot_subtree(self.document.dom(), self.document.revision(), root);
        let target = TreeTarget::capture(self.instance, root, &view)?;
        let slots: BTreeMap<_, _> = view
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, i as u32))
            .collect();
        let operations = view
            .nodes
            .iter()
            .map(|n| Node {
                parent: n.parent.and_then(|id| slots.get(&id).copied()),
                value: n.text.clone(),
            })
            .collect();
        Ok(Request {
            request_id: id,
            author,
            owner: "document".into(),
            target,
            expected: view.revision,
            schema: SCHEMA.into(),
            operations,
        })
    }

    fn batch(&self, r: &TreeProposal) -> Result<ApplyBatch, Rejection<String>> {
        if r.owner != "document"
            || r.schema != SCHEMA
            || r.request_id.is_empty()
            || r.author.is_empty()
            || !(self.admitted)(&r.author, r.target.root)
        {
            return Err(Rejection::Refused(
                "invalid request or grant revoked".into(),
            ));
        }
        if r.target.instance != self.instance || r.expected != self.document.revision() {
            return Err(Rejection::Stale);
        }
        let now = dom_view::snapshot_subtree(self.document.dom(), r.expected, r.target.root);
        let current = TreeTarget::capture(self.instance, r.target.root, &now)
            .map_err(|_| Rejection::Stale)?;
        if current.table != r.target.table {
            return Err(Rejection::Stale);
        }
        current
            .lower(r.expected, &r.operations)
            .map_err(Rejection::Refused)
    }
}

impl Owner<TreeProposal> for TreeOwner<'_> {
    type Receipt = u64;
    type Failure = String;
    fn check(&self, r: &TreeProposal) -> Result<(), Rejection<String>> {
        self.batch(r).map(|_| ())
    }
    fn submit(&mut self, r: &TreeProposal) -> Outcome<u64, String> {
        let batch = match self.batch(r) {
            Ok(batch) => batch,
            Err(reason) => return reason.into(),
        };
        match self.document.commit_batch(batch) {
            TurnOutcome::Applied(rev) => Outcome::Applied(rev),
            TurnOutcome::Refused(reason) => Outcome::Refused(reason),
            TurnOutcome::Conflict(_) | TurnOutcome::PageMoved | TurnOutcome::UnknownNode(_) => {
                Outcome::Stale
            },
        }
    }
}

impl TreeTarget {
    fn capture(instance: u64, root: u64, view: &DocumentView) -> Result<Self, String> {
        if view.nodes.first().map(|n| n.id) != Some(root)
            || u32::try_from(view.nodes.len()).is_err()
        {
            return Err("invalid subtree root or table size".into());
        }
        Ok(Self {
            instance,
            root,
            table: view
                .nodes
                .iter()
                .map(|n| (n.id, n.parent, n.kind.clone(), n.text.clone()))
                .collect(),
        })
    }

    fn lower(&self, revision: u64, ops: &[Operation]) -> Result<ApplyBatch, String> {
        if ops.is_empty() || revision == u64::MAX {
            return Err("empty batch or revision exhausted".into());
        }
        let mut touched = BTreeSet::new();
        let mut removals = BTreeSet::new();
        let mut changes = Vec::new();
        let text_block = |text: &String| Block {
            kind: "#text".into(),
            text: text.clone(),
        };
        for op in ops {
            let (node, _, kind, _) = self
                .table
                .get(op.target as usize)
                .ok_or("unknown subtree slot")?;
            let id = *node;
            if !touched.insert(id) {
                return Err("conflicting node edits".into());
            }
            changes.push(match &op.edit {
                Change::SetText(text) if kind == "#text" => Mutation::SetText(SetTextArgs {
                    node: id,
                    text: text.clone(),
                }),
                Change::AppendChild(text) if !kind.starts_with('#') => {
                    Mutation::AppendChild(AppendArgs {
                        parent: id,
                        new: text_block(text),
                    })
                },
                Change::InsertBefore(text) if id != self.root => {
                    Mutation::InsertBefore(InsertArgs {
                        reference: id,
                        new: text_block(text),
                    })
                },
                Change::Remove if id != self.root => {
                    removals.insert(id);
                    Mutation::Remove(id)
                },
                _ => return Err("edit would escape subtree or target the wrong kind".into()),
            });
        }
        // Snapshot order visits parents first. A batch cannot edit both
        // a removed ancestor and a descendant, in either operation order.
        for (id, parent, _, _) in &self.table {
            if parent.is_some_and(|p| removals.contains(&p)) {
                if touched.contains(id) {
                    return Err("edit inside a removed subtree".into());
                }
                removals.insert(*id);
            }
        }
        Ok(ApplyBatch {
            expected_revision: revision,
            changes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subtree_changes_stay_inside_the_grant_and_commit_via_the_dom_owner() {
        let mut dom = crate::seed_dom();
        let mut revision = 4;
        let root = dom_view::snapshot(&dom, revision).nodes[1].id;
        let view = dom_view::snapshot_subtree(&dom, revision, root);
        let target = TreeTarget::capture(7, root, &view).unwrap();
        let edit = || Operation {
            target: 2,
            edit: Change::SetText("new".into()),
        };
        for refused in [
            vec![Operation {
                target: 0,
                edit: Change::Remove,
            }],
            vec![Operation {
                target: 0,
                edit: Change::InsertBefore("outside".into()),
            }],
            vec![
                edit(),
                Operation {
                    target: 1,
                    edit: Change::Remove,
                },
            ],
        ] {
            assert!(target.lower(revision, &refused).is_err());
        }
        let batch = target.lower(revision, &[edit()]).unwrap();
        assert_eq!(dom_view::apply(&mut dom, &mut revision, batch).unwrap(), 5);
        assert_eq!(
            dom_view::snapshot_subtree(&dom, revision, root).nodes[2].text,
            "new"
        );
        assert!(
            dom_view::apply(&mut dom, &mut revision, target.lower(4, &[edit()]).unwrap()).is_err()
        );
    }
}
