use super::transfer::Body;
use super::*;
use crate::coop::{Owner, access::Grant, now_ms};
use chirograph::{ProjectionSession, ResourceChunkRequest, ResourceChunkResponse};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    item: Item,
    #[serde(with = "super::transfer::deposit")]
    deposit: Option<Arc<Body>>,
}
impl Entry {
    fn allows(&self, p: Person) -> bool {
        self.item
            .audience
            .as_ref()
            .is_some_and(|audience| audience.contains(&p))
    }
    fn permits(&self, actor: Person, key: Key) -> bool {
        self.item.key == key && self.allows(actor)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Receipt {
    actor: Person,
    digest: ContentHash,
    keys: Vec<Key>,
    #[serde(default)]
    undo_arrangement: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(in crate::coop) struct Collection {
    entries: BTreeMap<Uuid, Entry>,
    associations: BTreeMap<Uuid, Association>,
    receipts: BTreeMap<Uuid, Receipt>,
}
impl Collection {
    pub(in crate::coop) fn validate(&self) -> Result<(), String> {
        for (id, e) in &self.entries {
            let i = &e.item;
            if *id != i.key.item
                || !e.allows(i.contributor)
                || match (&e.deposit, i.terms.mode) {
                    (Some(body), Mode::Deposit) => {
                        body.hash != i.resource
                            || body.key != i.key
                            || i.bytes != body.bytes.len() as u64
                            || i.credit != body.selection.credit
                    },
                    (None, Mode::Live) => false,
                    _ => true,
                }
            {
                return Err("stored contribution failed validation".into());
            }
        }
        Ok(())
    }

    fn lookup(&self, actor: Person, key: Key) -> Result<&Entry, String> {
        self.entries
            .get(&key.item)
            .filter(|e| e.permits(actor, key))
            .ok_or_else(|| "unavailable contribution".into())
    }
    fn owned(&mut self, actor: Person, key: Key) -> Result<&mut Entry, String> {
        self.entries
            .get_mut(&key.item)
            .filter(|e| e.item.key == key && e.item.contributor == actor)
            .ok_or_else(|| "unavailable contribution".into())
    }
}

#[derive(Default)]
pub(in crate::coop) struct Active {
    pub(in crate::coop) tabs: BTreeMap<Person, (Uuid, Member)>,
    providers: BTreeMap<Key, (Person, ProjectionSession, Arc<Body>)>,
    points: BTreeMap<Person, (ProjectionSession, Point)>,
}
impl Active {
    pub(in crate::coop) fn disconnect(
        &mut self,
        person: Person,
        session: Option<&ProjectionSession>,
    ) {
        self.providers
            .retain(|_, (p, s, _)| *p != person || session.is_some_and(|current| s != current));
        self.points
            .retain(|p, (s, _)| *p != person || session.is_some_and(|current| s != current));
    }
    pub(in crate::coop) fn clear_point(&mut self, person: Person) {
        self.points.remove(&person);
    }
}

fn privilege(permissions: Permissions, action: &Action) -> bool {
    match action {
        Action::Publish(_) | Action::Resume { .. } | Action::Newer(_) => permissions.contribute,
        Action::Point { .. } => permissions.point,
        Action::Authorize { export, .. } => {
            if *export {
                permissions.export
            } else {
                permissions.retain
            }
        },
        Action::Associate {
            kind: Relation::Arrangement(_),
            ..
        } => permissions.arrange,
        Action::Associate { .. } => permissions.annotate,
        Action::Approve(grants) => permissions.contribute || grants.iter().all(|g| !g.allow),
        Action::Withdraw(_) | Action::EndSession | Action::StopPointing | Action::Undo(_) => true,
    }
}

impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Owner<B> {
    fn person_active(&self, p: Person) -> bool {
        self.owner_root() == p
            || self
                .active
                .tabs
                .get(&p)
                .is_some_and(|(_, m)| m.expires > now_ms())
            || self
                .saved
                .members
                .iter()
                .any(|m| m.invitation.guest.root() == p && m.active(now_ms()))
    }
    fn body<'a>(&'a self, e: &'a Entry) -> Option<&'a Arc<Body>> {
        // Deposited selections survive their contributor going offline.
        if let Some(body) = &e.deposit {
            return Some(body);
        }
        self.active
            .providers
            .get(&e.item.key)
            .filter(|(person, _, _)| self.person_active(*person))
            .map(|(_, _, body)| body)
    }
    pub(in crate::coop) fn part_view(&self, grant: Option<&Grant>) -> View {
        let actor = grant.map_or_else(|| self.owner_root(), |g| g.invitation.guest.root());
        let permissions = grant.map_or(Permissions::OWNER, |g| g.permissions);
        self.part_view_for(actor, permissions)
    }
    pub(in crate::coop) fn part_view_for(&self, actor: Person, permissions: Permissions) -> View {
        let now = now_ms();
        let mut participants: Vec<_> = self
            .saved
            .members
            .iter()
            .filter(|m| m.active(now))
            .map(|g| Member {
                person: g.invitation.guest.root(),
                editor: g.invitation.write,
                permissions: if actor == self.owner_root() || actor == g.invitation.guest.root() {
                    g.permissions
                } else {
                    Permissions::default()
                },
                expires: g
                    .invitation
                    .grant
                    .certificate
                    .expires_at_ms
                    .unwrap_or_default(),
            })
            .collect();
        participants.extend(
            self.active
                .tabs
                .values()
                .filter(|(_, m)| m.expires > now)
                .map(|(_, m)| {
                    let mut m = m.clone();
                    if actor != self.owner_root() && actor != m.person {
                        m.permissions = Permissions::default();
                    }
                    m
                }),
        );
        let collection = &self.saved.collection;
        let items = collection
            .entries
            .values()
            .filter(|e| e.allows(actor))
            .map(|e| {
                let mut item = e.item.clone();
                item.available = self.body(e).is_some();
                if item.contributor != actor {
                    item.audience = None
                }
                item
            })
            .collect();
        let associations = collection
            .associations
            .values()
            .filter(|a| {
                a.anchors
                    .iter()
                    .all(|anchor| collection.lookup(actor, anchor.key).is_ok())
            })
            .cloned()
            .collect();
        let points = self
            .active
            .points
            .values()
            .map(|(_, p)| p)
            .filter(|p| {
                p.expires > now
                    && self.person_active(p.actor)
                    && collection
                        .lookup(actor, p.anchor.key)
                        .is_ok_and(|e| e.allows(p.actor) && self.body(e).is_some())
            })
            .cloned()
            .collect();
        View {
            version: 1,
            actor,
            owner: self.owner_root(),
            participants,
            permissions,
            items,
            associations,
            points,
        }
    }

    fn resolve_anchor(&self, actor: Person, a: &Anchor) -> Result<&Entry, String> {
        let entry = self.saved.collection.lookup(actor, a.key)?;
        let body = self.body(entry).ok_or("reading unavailable")?;
        if !body.selection.resolves(&a.target) {
            return Err("undisclosed target".into());
        }
        Ok(entry)
    }

    pub(in crate::coop) fn part_chunk(
        &self,
        actor: Person,
        req: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, String> {
        if !self.person_active(actor) {
            return Err("access ended".into());
        }
        let body = self
            .saved
            .collection
            .entries
            .values()
            .filter(|e| e.item.resource == req.resource && e.allows(actor))
            .find_map(|e| self.body(e))
            .ok_or("undisclosed reading")?;
        if req.offset >= body.bytes.len() as u64 {
            return Err("offset outside reading".into());
        }
        Ok(ResourceChunkResponse::from_slice(
            req.session,
            req.resource,
            &body.bytes,
            req.offset,
            req.length,
        ))
    }

    pub fn owner_chunk(&self, req: ResourceChunkRequest) -> Result<ResourceChunkResponse, String> {
        self.part_chunk(self.owner_root(), req)
    }

    pub async fn owner_parts(&mut self, command: Command) -> Result<(), String> {
        let view = self.part_view(None);
        self.apply_parts(view, ProjectionSession("owner".into()), command)
            .await
    }

    pub(in crate::coop) async fn guest_parts(
        &mut self,
        peer: Person,
        session: ProjectionSession,
        command: Command,
    ) -> Result<(), String> {
        self.guest(peer, false)?;
        let view = self.part_view(Some(self.member(peer)?));
        self.apply_parts(view, session, command).await
    }

    pub(in crate::coop) async fn apply_parts(
        &mut self,
        view: View,
        session: ProjectionSession,
        command: Command,
    ) -> Result<(), String> {
        if command.graph != *self.graph_id().as_uuid() || command.epoch != self.epoch() {
            return Err("wrong graph or retired session".into());
        }
        if matches!(&command.action, Action::EndSession) {
            self.active.disconnect(view.actor, Some(&session));
            return Ok(());
        }
        if !privilege(view.permissions, &command.action) {
            return Err("action is not granted".into());
        }
        let actor = view.actor;
        let id = command.request;
        let hash = digest(&command)?;
        if let Some(previous) = self.saved.collection.receipts.get(&id) {
            if matches!(&command.action, Action::Undo(_))
                && !previous.undo_arrangement.is_some_and(|arrangement| {
                    if arrangement {
                        view.permissions.arrange
                    } else {
                        view.permissions.annotate
                    }
                })
            {
                return Err("Undo is no longer granted".into());
            }
            if previous.actor != actor
                || previous.digest != hash
                || previous.keys.iter().any(|key| view.item(*key).is_err())
            {
                return Err("request unavailable".into());
            }
            return Ok(());
        }
        if command.revision != self.revision() || command.observed != view.stamp()? {
            return Err("collection changed; refresh and review again".into());
        }
        // Presence and live reattachment are session-scoped, never part of the history.
        match command.action {
            Action::Authorize { key, export } => {
                let allowed = if export {
                    view.can_export(key)
                } else {
                    view.can_retain(key)
                };
                if !allowed || !view.item(key)?.available {
                    return Err("copy outside current terms".into());
                }
                return Ok(());
            },
            Action::Point { anchor, expires } => {
                if !self.resolve_anchor(actor, &anchor)?.item.terms.point
                    || expires <= now_ms()
                    || expires > now_ms().saturating_add(60_000)
                {
                    return Err("point outside terms or lifetime".into());
                }
                self.active.points.insert(
                    actor,
                    (
                        session,
                        Point {
                            actor,
                            anchor,
                            expires,
                        },
                    ),
                );
                return Ok(());
            },
            Action::StopPointing => {
                self.active.clear_point(actor);
                return Ok(());
            },
            Action::Resume { key, selection } => {
                let entry = self.saved.collection.lookup(actor, key)?;
                let body = Body::from_selection(key, *selection)?;
                if entry.item.contributor != actor
                    || entry.item.terms.mode != Mode::Live
                    || entry.item.resource != body.hash
                {
                    return Err("live revision was not approved".into());
                }
                self.active.providers.insert(key, (actor, session, body));
                return Ok(());
            },
            _ => {},
        }
        let mut saved = self.saved.clone();
        let collection = &mut saved.collection;
        let mut attach = None;
        let mut retire = None;
        let mut keys = Vec::new();
        let mut undo_arrangement = None;
        match command.action {
            Action::Publish(publication) => {
                let Publication {
                    key,
                    replaces,
                    selection,
                    terms,
                    audience,
                } = *publication;
                if !audience.contains(&actor)
                    || !audience.contains(&self.owner_root())
                    || !audience.iter().all(|p| self.person_active(*p))
                {
                    return Err("confirm host, contributor and current audience".into());
                }
                if let Some(previous) = replaces {
                    let old = collection.owned(actor, previous)?;
                    if previous.item != key.item
                        || key.revision == previous.revision
                        || old.item.terms.mode == Mode::Deposit
                    {
                        return Err("deposits are fixed; contribute another selection".into());
                    }
                    retire = Some(previous);
                } else if collection.entries.contains_key(&key.item) {
                    return Err("duplicate contribution".into());
                }
                if collection
                    .receipts
                    .values()
                    .any(|receipt| receipt.keys.contains(&key))
                {
                    return Err("revision already used".into());
                }
                let body = Body::from_selection(key, selection)?;
                let item = Item {
                    key,
                    contributor: actor,
                    credit: body.selection.credit.clone(),
                    terms,
                    resource: body.hash,
                    bytes: body.bytes.len() as u64,
                    available: false,
                    newer: false,
                    audience: Some(audience),
                };
                let deposit = match terms.mode {
                    Mode::Deposit => Some(body),
                    Mode::Live => {
                        attach = Some((key, body));
                        None
                    },
                };
                collection.entries.insert(key.item, Entry { item, deposit });
                keys.push(key);
            },
            Action::Newer(key) => {
                let entry = collection.owned(actor, key)?;
                if entry.item.terms.mode != Mode::Live {
                    return Err("deposits are fixed".into());
                }
                entry.item.newer = true;
                keys.push(key);
            },
            Action::Approve(grants) => {
                if grants.is_empty() {
                    return Err("empty audience change".into());
                }
                for Approval { key, person, allow } in grants {
                    if person == actor
                        || person == self.owner_root()
                        || (allow && (!view.permissions.contribute || !self.person_active(person)))
                    {
                        return Err("recipient or contributor is not permitted".into());
                    }
                    let audience = collection
                        .owned(actor, key)?
                        .item
                        .audience
                        .as_mut()
                        .ok_or("missing audience")?;
                    if allow {
                        audience.insert(person);
                    } else {
                        audience.remove(&person);
                    }
                    keys.push(key);
                }
            },
            Action::Withdraw(key) => {
                collection.owned(actor, key)?;
                collection.entries.remove(&key.item);
                retire = Some(key);
            },
            Action::Associate { anchors, kind } => {
                if anchors.is_empty() || !valid_relation(&kind, anchors.len()) {
                    return Err("invalid association".into());
                }
                for a in &anchors {
                    self.resolve_anchor(actor, a)?;
                    keys.push(a.key);
                }
                collection.associations.insert(
                    id,
                    Association {
                        id,
                        actor,
                        anchors,
                        kind,
                    },
                );
            },
            Action::Undo(previous) => {
                let a = collection
                    .associations
                    .get(&previous)
                    .ok_or("association unavailable")?;
                let arrangement = matches!(&a.kind, Relation::Arrangement(_));
                if !(if arrangement {
                    view.permissions.arrange
                } else {
                    view.permissions.annotate
                }) {
                    return Err("Undo is not granted".into());
                }
                undo_arrangement = Some(arrangement);
                if a.actor != actor || a.anchors.iter().any(|a| view.item(a.key).is_err()) {
                    return Err("cannot undo another person's association".into());
                }
                keys = a.anchors.iter().map(|a| a.key).collect();
                collection.associations.remove(&previous);
            },
            _ => unreachable!(),
        }
        collection.receipts.insert(
            id,
            Receipt {
                actor,
                digest: hash,
                keys,
                undo_arrangement,
            },
        );
        self.save(saved).await?;
        if let Some(key) = retire {
            self.active.providers.remove(&key);
        }
        if let Some((key, body)) = attach {
            self.active.providers.insert(key, (actor, session, body));
        }
        Ok(())
    }
}

fn valid_relation(kind: &Relation, n: usize) -> bool {
    let valid = |s: &String| !s.trim().is_empty() && s.len() <= MAX_TEXT;
    match kind {
        Relation::Annotation(s) | Relation::Tag(s) => n == 1 && valid(s),
        Relation::Link(s) => n == 2 && valid(s),
        Relation::Group(s) => valid(s),
        Relation::Arrangement(positions) => positions.len() == n,
    }
}
