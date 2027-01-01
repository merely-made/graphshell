//! Co-op's invited view. These messages are never journal entries. The grant,
//! not the caller, chooses the largest set of visible nodes.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
pub const INTENT: &str = "graphshell.coop.shared-view/v1";
pub type Person = [u8; 32];
pub type Items = BTreeSet<Uuid>;
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// Item and relative position in ten-thousandths of its row.
    pub cursor: Option<(Uuid, u16, u16)>,
    pub selected: Option<Uuid>,
    /// The first visible item, sent only while sharing a viewport.
    pub top: Option<Uuid>,
}
impl Position {
    fn allowed(&self, contains: impl Fn(Uuid) -> bool) -> bool {
        self.cursor
            .is_none_or(|(n, x, y)| x <= 10000 && y <= 10000 && contains(n))
            && self.selected.is_none_or(&contains)
            && self.top.is_none_or(contains)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    pub request: Uuid,
    pub from: Person,
    pub item: Uuid,
    pub title: String,
    pub base: Revision,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub items_only: bool,
    pub people: Vec<(Person, Position)>,
    pub suggestions: Vec<Suggestion>,
}
impl View {
    pub fn empty(&self) -> bool {
        !self.items_only && self.people.is_empty() && self.suggestions.is_empty()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Change {
    Show(Option<Position>),
    Suggest { item: Uuid, title: String },
    Decide { request: Uuid, accept: bool },
}
#[derive(Default)]
pub(super) struct Room {
    positions: BTreeMap<Person, (ProjectionSession, u64, Position)>,
    suggestions: BTreeMap<Person, (ProjectionSession, Suggestion)>,
}
impl Room {
    pub(super) fn leave(&mut self, person: Person, session: Option<&ProjectionSession>) {
        self.positions
            .retain(|p, (s, _, _)| *p != person || session.is_some_and(|current| current != s));
        self.suggestions
            .retain(|p, (s, _)| *p != person || session.is_some_and(|current| current != s));
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Owner<B> {
    pub(super) fn visible_room(
        &self,
        member: Option<&access::Grant>,
        graph: &kernel::graph::Graph,
    ) -> View {
        let scope = member.and_then(|g| g.items.as_ref());
        let shown = |id| {
            scope.is_none_or(|items| items.contains(&id)) && graph.get_node_key_by_id(id).is_some()
        };
        let now = now_ms();
        let active = |p: &Person| {
            *p == self.saved.owner
                || self
                    .saved
                    .members
                    .iter()
                    .any(|g| g.invitation.guest.root() == *p && g.active(now))
        };
        let mut view = View {
            items_only: scope.is_some(),
            ..View::default()
        };
        let me = member.map_or(self.saved.owner, |g| g.invitation.guest.root());
        for (p, (_, until, pos)) in &self.room.positions {
            // Only owner and guest see each other on an item invitation.
            if *p == me || *until <= now || !active(p) || (!pos.allowed(shown)) {
                continue;
            }
            if member.is_some()
                && *p != self.saved.owner
                && (scope.is_some()
                    || self
                        .saved
                        .members
                        .iter()
                        .any(|g| g.invitation.guest.root() == *p && g.items.is_some()))
            {
                continue;
            }
            view.people.push((*p, pos.clone()));
        }
        for (person, (_, s)) in &self.room.suggestions {
            if active(person) && shown(s.item) && (member.is_none() || *person == me) {
                view.suggestions.push(s.clone());
            }
        }
        view
    }
    pub async fn owner_view_change(
        &mut self,
        session: ProjectionSession,
        observed: Revision,
        change: Change,
    ) -> Result<(), String> {
        self.view_change(None, session, observed, change).await
    }
    pub(super) async fn view_change(
        &mut self,
        peer: Option<Person>,
        session: ProjectionSession,
        observed: Revision,
        change: Change,
    ) -> Result<(), String> {
        let person = match peer {
            Some(peer) => self.guest(peer, false)?,
            None => self.saved.owner,
        };
        let items = peer
            .map(|p| self.member(p))
            .transpose()?
            .and_then(|g| g.items.as_ref());
        let reading = self.read_graph();
        let allowed = |id| {
            items.is_none_or(|items| items.contains(&id))
                && reading.graph.get_node_key_by_id(id).is_some()
        };
        match change {
            Change::Show(None) => {
                self.room.positions.remove(&person);
            },
            Change::Show(Some(position)) if position.allowed(allowed) => {
                self.room
                    .positions
                    .insert(person, (session, now_ms() + 30000, position));
            },
            Change::Suggest { item, title }
                if peer.is_some()
                    && allowed(item)
                    && observed == reading.revision
                    && !title.trim().is_empty()
                    && title.len() <= MAX_TEXT
                    && !title.chars().any(char::is_control) =>
            {
                let suggestion = Suggestion {
                    request: Uuid::new_v4(),
                    from: person,
                    item,
                    title,
                    base: observed,
                };
                self.room.suggestions.insert(person, (session, suggestion));
            },
            Change::Decide { request, accept } if peer.is_none() => {
                let s = self
                    .room
                    .suggestions
                    .values()
                    .find(|(_, s)| s.request == request)
                    .ok_or("The proposal was withdrawn.")?
                    .1
                    .clone();
                if accept {
                    let g = self
                        .saved
                        .members
                        .iter()
                        .find(|g| g.invitation.guest.root() == s.from && g.active(now_ms()))
                        .ok_or("Invitation ended.")?;
                    if s.base != reading.revision
                        || s.base != observed
                        || g.items.as_ref().is_some_and(|i| !i.contains(&s.item))
                    {
                        return Err("The proposal is stale.".into());
                    }
                    self.edit_owner(Edit {
                        graph: self.graph_id(),
                        epoch: self.epoch(),
                        revision: s.base,
                        operation: Operation::Rename {
                            id: s.item,
                            title: s.title,
                        },
                    })
                    .await?;
                }
                self.room.suggestions.remove(&s.from);
            },
            _ => return Err("Outside this view or the shared revision changed.".into()),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_grant_filters_before_delivery_presence_expires_and_changes_need_confirmation() {
        pollster::block_on(async {
            let backend = muniment::MemoryBackend::new();
            let (mut owner, a, b, id) = super::super::tests::fixture(backend.clone()).await;
            let first = Uuid::new_v4();
            let hidden = Uuid::new_v4();
            for (item, title) in [(first, "Shared"), (hidden, "Do not reveal")] {
                owner
                    .edit_owner(owner.owner_data().edit(Operation::Add {
                        id: item,
                        address: format!("https://local.test/{item}"),
                        title: title.into(),
                    }))
                    .await
                    .unwrap();
            }
            let contact = Contact::create(&b, &TERMS).unwrap();
            let guest = contact.peer();
            let root = contact.root();
            let until = now_ms() + 60000;
            assert!(
                owner
                    .invite_items(&a, contact.clone(), Items::new(), until)
                    .await
                    .is_err()
            );
            owner
                .invite_items(&a, contact.clone(), [first].into(), until)
                .await
                .unwrap();
            assert!(
                owner
                    .invite(&a, contact.clone(), false, until)
                    .await
                    .is_err()
            );
            assert!(owner.guest(guest, true).is_err());
            let shared = owner.guest_data(guest).unwrap();
            assert_eq!(shared.nodes.len(), 1);
            assert!(shared.parts.is_none() && shared.authors.is_empty() && shared.live.items_only);
            assert!(
                !serde_json::to_string(&shared)
                    .unwrap()
                    .contains(&hidden.to_string())
            );
            let session = ProjectionSession("visitor".into());
            let as_guest = Some(guest);
            let rev = shared.revision;
            let point = |id| {
                Change::Show(Some(Position {
                    cursor: Some((id, 700, 480)),
                    selected: Some(id),
                    top: None,
                }))
            };
            assert!(
                owner
                    .view_change(as_guest, session.clone(), rev, point(hidden))
                    .await
                    .is_err()
            );
            owner
                .view_change(as_guest, session.clone(), rev, point(first))
                .await
                .unwrap();
            assert_eq!(owner.owner_data().live.people[0].0, root);
            assert!(owner.guest_data(guest).unwrap().live.people.is_empty());
            owner
                .owner_view_change(ProjectionSession("owner".into()), rev, point(hidden))
                .await
                .unwrap();
            assert!(owner.guest_data(guest).unwrap().live.people.is_empty());
            owner
                .owner_view_change(ProjectionSession("owner".into()), rev, point(first))
                .await
                .unwrap();
            assert_eq!(owner.guest_data(guest).unwrap().live.people.len(), 1);
            let suggest = |item| Change::Suggest {
                item,
                title: "Suggestion".into(),
            };
            assert!(
                owner
                    .view_change(as_guest, session.clone(), rev, suggest(hidden))
                    .await
                    .is_err()
            );
            owner
                .view_change(as_guest, session.clone(), rev, suggest(first))
                .await
                .unwrap();
            assert_eq!(owner.revision(), rev);
            let lease = Uuid::new_v4();
            let tab = [41; 32];
            owner
                .admit_tab(
                    lease,
                    parts::Member {
                        person: tab,
                        expires: until,
                        editor: false,
                        permissions: Default::default(),
                    },
                )
                .unwrap();
            assert!(owner.tab_data(lease, tab).unwrap().live.empty());
            let answer = Change::Decide {
                request: owner.owner_data().live.suggestions[0].request,
                accept: true,
            };
            assert!(
                owner
                    .view_change(as_guest, session.clone(), rev, answer.clone())
                    .await
                    .is_err()
            );
            owner
                .owner_view_change(ProjectionSession("owner".into()), rev, answer)
                .await
                .unwrap();
            assert_eq!(
                owner.guest_data(guest).unwrap().nodes[0].title,
                "Suggestion"
            );
            owner.room.positions.get_mut(&root).unwrap().1 = 0;
            assert!(owner.owner_data().live.people.is_empty());
            let signer = owner.owner_root();
            drop(owner);
            let mut restarted = Owner::open(backend, id, signer).await.unwrap();
            let again = restarted.guest_data(guest).unwrap();
            assert_eq!(again.nodes.len(), 1);
            assert!(again.live.people.is_empty() && again.live.suggestions.is_empty());
            restarted.revoke_guest(&a, root).await.unwrap();
            assert!(restarted.guest_data(guest).is_err());
        });
    }
}
