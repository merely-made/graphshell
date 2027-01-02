//! Only the trusted local Mere window sees the catalog and the destination
//! policy. Its answers address one frozen comparison, not arbitrary writes.
use super::common::{History, ledger};
use super::*;
use crate::resident_mere::copies::Page;
use catchment::{Home, HomeId};
use mere_overmap::owner_window::CopyMenu;
use pandect::{
    SessionId,
    common_graph::{Assertion, Edge, Reference},
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;
pub(in crate::resident_reservoir) mod native;
type Invitations = BTreeMap<Uuid, BTreeSet<String>>;
type ReadInvitations = dyn Fn() -> Result<Invitations, String> + Send + Sync;

#[derive(Default, Clone)]
struct Readers(Option<std::sync::Arc<ReadInvitations>>);

impl Readers {
    fn for_record(&self, id: Uuid) -> Result<BTreeSet<String>, String> {
        let Some(read) = &self.0 else {
            return Ok(BTreeSet::new());
        };
        Ok(read()?.remove(&id).unwrap_or_default())
    }
}
type Store = homes::Store;
const STALE: &str = "This import changed. Open a fresh comparison.";
#[derive(Clone, PartialEq, Eq)]
struct Path {
    from: HomeId,
    to: HomeId,
    domain: DomainId,
    session: SessionId,
}
#[derive(Clone, PartialEq, Eq)]
struct Policy {
    home: Home,
    apps: Vec<crate::resident_mere::owner_panel::AppAccess>,
    guests: BTreeSet<String>,
    search: BTreeSet<String>,
    history: History,
}
impl Policy {
    async fn read(
        readers: &Readers,
        routes: &MereRoutes,
        store: &Store,
        record: &MereRecord,
    ) -> Result<Self, String> {
        let home = store
            .home(store.home_of(record.id).ok_or(STALE)?)
            .ok_or(STALE)?;
        let apps = routes.owner_panel_apps(record).await?;
        let history = routes.history_mode(record).await;
        if history == History::Unavailable {
            return Err("Owner unavailable.".into());
        }
        Ok(Self {
            home,
            apps,
            history,
            guests: routes.import_readers(record).await?,
            search: readers.for_record(record.id.0)?,
        })
    }
    fn label(&self) -> String {
        let policy = self.home.access.named.as_ref().map_or_else(
            || "admitted applications".to_string(),
            |apps| {
                if apps.is_empty() {
                    "owner only".into()
                } else {
                    apps.iter().cloned().collect::<Vec<_>>().join(", ")
                }
            },
        );
        let list =
            |values: &BTreeSet<String>| values.iter().cloned().collect::<Vec<_>>().join(", ");
        let excluded = &self.home.access.denied;
        let except = if excluded.is_empty() {
            String::new()
        } else {
            format!(", excluding {}", list(excluded))
        };
        let mut label = format!(
            "{} · {policy}{except}. Current routes: {}. Replication: {}. This history: {}.",
            self.home.name,
            if self.apps.is_empty() {
                "none".into()
            } else {
                self.apps
                    .iter()
                    .map(|a| {
                        format!(
                            "{}{}",
                            a.application,
                            if a.ambient { " (ambient)" } else { "" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            if self.home.replication == catchment::Replication::Personal {
                "personal mesh"
            } else {
                "this device"
            },
            match self.history {
                History::Personal => "personal mesh",
                History::Local => "this device",
                History::Unavailable => "unavailable",
            },
        );
        if !self.search.is_empty() {
            label.push_str(&format!(" Search invitations: {}.", list(&self.search)));
        }
        if !self.guests.is_empty() {
            label.push_str(&format!(" Whole-session readers: {}.", list(&self.guests)));
        }
        label
    }
    fn wider(&self, to: &Policy) -> bool {
        let access = &self.home.access;
        let next = &to.home.access;
        let broader = match &next.named {
            Some(apps) => apps
                .iter()
                .any(|app| next.allows(app) && !access.allows(app)),
            None => access.named.is_some() || !access.denied.is_subset(&next.denied),
        };
        broader
            || (self.home.replication != to.home.replication
                && to.home.replication == catchment::Replication::Personal)
            || (self.history != to.history && to.history == History::Personal)
            || !to.search.is_subset(&self.search)
            || !to.guests.is_subset(&self.guests)
            || to.apps.iter().any(|a| {
                !self.apps.iter().any(|old| {
                    old.application == a.application
                        && (!a.explicit || old.explicit)
                        && (!a.ambient || old.ambient)
                })
            })
    }
}
#[derive(Clone, PartialEq, Eq)]
struct Review {
    path: Path,
    source: Policy,
    destination: Policy,
    pages: Vec<Page>,
    links: Vec<(Assertion, String)>,
}
fn record<'a>(store: &'a Store, id: HomeId, path: &Path) -> Result<&'a MereRecord, String> {
    store
        .records_in(id)
        .and_then(|records| records.get(&path.domain))
        .ok_or_else(|| STALE.to_owned())
}
async fn label(routes: &MereRoutes, store: &Store, id: Reference) -> Option<String> {
    let r = store.all_records().find(|r| r.id == id.store)?;
    ReservoirEndpoint::titles(routes, r, Some(id))
        .await
        .ok()?
        .pop()
        .map(|f| f.label)
}
impl Review {
    async fn read(
        readers: &Readers,
        store: &Store,
        routes: &MereRoutes,
        path: Path,
    ) -> Result<Self, String> {
        let from = record(store, path.from, &path)?;
        let to = record(store, path.to, &path)?;
        let source = Policy::read(readers, routes, store, from).await?;
        let destination = Policy::read(readers, routes, store, to).await?;
        let pages = routes.copyable(from, to, path.session).await?;
        let mut links = Vec::new();
        for edge in ledger(store, path.from).await?.project(|_| true) {
            if let Edge::Visible(a) = edge
                && pages.iter().any(|p| p.source == a.source)
                && let Some(title) = label(routes, store, a.target).await
            {
                links.push((a, title))
            }
        }
        Ok(Self {
            path,
            source,
            destination,
            pages,
            links,
        })
    }
}
#[derive(Default)]
pub struct Desk {
    native: native::Native,
    readers: Readers,
    menu: Option<Uuid>,
    choices: Vec<Path>,
    review: Option<Review>,
    picked: BTreeSet<usize>,
    links: BTreeSet<usize>,
    approved: bool,
}
impl Desk {
    /// Read the current search audience again at the owner's final write
    /// check, not just when the user clicks the approval button.
    pub fn watch_readers(
        &mut self,
        read: impl Fn() -> Result<Invitations, String> + Send + Sync + 'static,
    ) {
        self.readers = Readers(Some(std::sync::Arc::new(read)));
    }
    fn menu(&mut self, text: String, actions: Vec<String>) -> CopyMenu {
        let token = Uuid::new_v4();
        self.menu = Some(token);
        CopyMenu {
            token,
            text,
            actions,
        }
    }
    async fn catalog(
        &mut self,
        reservoir: &ResidentReservoir,
        routes: &MereRoutes,
        store: &Store,
    ) -> Result<CopyMenu, String> {
        *self = Self {
            readers: std::mem::take(&mut self.readers),
            ..Self::default()
        };
        let mut text = String::from(
            "Choose the original and a destination. Review one owner at a time. Originals stay in place.\n",
        );
        let mut actions = vec![];
        for source in store.homes() {
            for from in store.records_in(source.id).ok_or(STALE)?.values() {
                let mut available = false;
                for to in store.homes().filter(|h| h.id != source.id) {
                    if let Some(target) = store.records_in(to.id).and_then(|r| r.get(&from.domain))
                        && routes.can_copy_maps(from, target).await
                    {
                        let Ok(read) = routes.owner_graph(from, None).await else {
                            continue;
                        };
                        for (session, name) in read.sessions {
                            let path = Path {
                                from: source.id,
                                to: to.id,
                                domain: from.domain.clone(),
                                session,
                            };
                            actions.push(format!(
                                "{} · {} · {name} → {} · {}",
                                source.name, from.domain, to.name, to.id.0
                            ));
                            self.choices.push(path);
                            available = true;
                        }
                    }
                }
                if !available && native::apps(from.domain.as_str()).is_empty() {
                    text.push_str(&format!("{} · {}: no available Map copy. Open the destination owner or use its own verified import.\n",source.name,from.domain))
                }
            }
        }
        self.native
            .extend(reservoir, store, &mut text, &mut actions);
        Ok(self.menu(text, actions))
    }
    pub async fn respond(
        &mut self,
        reservoir: &ResidentReservoir,
        routes: &MereRoutes,
        reply: Option<(Uuid, usize)>,
    ) -> Result<CopyMenu, String> {
        let mut store = reservoir.shared.store().await?;
        let Some((id, i)) = reply else {
            return self.catalog(reservoir, routes, &store).await;
        };
        if self.menu.take() != Some(id) {
            return Err(STALE.into());
        }
        if self.review.is_none() && (self.native.in_review() || i >= self.choices.len()) {
            drop(store);
            let choice = if self.native.in_review() {
                i
            } else {
                i - self.choices.len()
            };
            // Keep the futures of individual native owners off the window
            // dispatcher’s stack, including while it polls a second service.
            let (text, actions) =
                Box::pin(
                    self.native
                        .respond(reservoir, routes, &self.readers, choice),
                )
                .await?;
            return Ok(self.menu(text, actions));
        }
        if let Some(r) = self.review.as_ref() {
            let count = r.pages.len();
            let end = count + r.links.len();
            if i < count {
                if r.pages[i].evidence.is_none() && !self.picked.remove(&i) {
                    self.picked.insert(i);
                }
                self.links.clear();
                self.approved = false;
            } else if i < end {
                let index = i - count;
                if !self.links.remove(&index) {
                    self.links.insert(index);
                }
                self.approved = false;
            } else if i == end {
                self.approved = !self.approved;
            } else if i == end + 1 {
                let review = self.review.take().ok_or(STALE)?;
                let report = self.commit(reservoir, routes, &mut store, review).await?;
                *self = Self::default();
                return Ok(self.menu(report, vec![]));
            } else {
                return Err(STALE.into());
            }
        } else {
            let path = self.choices.get(i).ok_or(STALE)?.clone();
            self.review = Some(Review::read(&self.readers, &store, routes, path).await?);
        }
        self.show()
    }
    fn show(&mut self) -> Result<CopyMenu, String> {
        let r = self.review.as_ref().ok_or(STALE)?;
        let mut text = format!(
            "Source: {}\nDestination: {}\nA new Map contains the selected pages’ addresses and titles. It inherits no invitations. Existing copies are preserved. Other material, including notes, access, browsing history and cached files, stays at the source.\n",
            r.source.label(),
            r.destination.label()
        );
        let mut actions = vec![];
        for (i, p) in r.pages.iter().enumerate() {
            let mark = if p.evidence.is_some() {
                "Already copied"
            } else if self.picked.contains(&i) {
                "Copy ✓"
            } else {
                "New copy"
            };
            actions.push(format!("{mark} · {} · {}", p.title, p.url));
        }
        for (i, (link, name)) in r.links.iter().enumerate() {
            let dest = if self
                .picked
                .iter()
                .any(|j| r.pages[*j].source == link.target)
            {
                "Link confirmed copies"
            } else {
                "Cross-Mere reference to original"
            };
            let source = r
                .pages
                .iter()
                .find(|p| p.source == link.source)
                .ok_or(STALE)?;
            actions.push(format!(
                "{} {dest} · {} → {name} · {}",
                if self.links.contains(&i) { "✓" } else { "+" },
                source.title,
                link.predicate
            ));
        }
        if r.source.wider(&r.destination) {
            text.push_str("Audience or sync differs. This can widen access. ")
        }
        text.push_str("Review all selected pages and links before confirming.");
        actions.push(
            if self.approved {
                "✓ Approved this audience and sync"
            } else {
                "Approve destination audience and sync"
            }
            .into(),
        );
        actions.push(format!(
            "Import {} pages and {} links",
            self.picked.len(),
            self.links.len()
        ));
        Ok(self.menu(text, actions))
    }
    async fn commit(
        &self,
        reservoir: &ResidentReservoir,
        routes: &MereRoutes,
        store: &mut Store,
        r: Review,
    ) -> Result<String, String> {
        if self.picked.is_empty() || !self.approved {
            return Err(
                "Select new pages and explicitly approve the audience before importing.".into(),
            );
        }
        if Review::read(&self.readers, store, routes, r.path.clone()).await? != r {
            return Err(STALE.into());
        }
        let chosen = self
            .picked
            .iter()
            .map(|i| r.pages[*i].clone())
            .collect::<Vec<_>>();
        if self
            .links
            .iter()
            .any(|i| !chosen.iter().any(|p| p.source == r.links[*i].0.source))
        {
            return Err("Choose the source of every selected link.".into());
        }
        let from = record(store, r.path.from, &r.path)?;
        let to = record(store, r.path.to, &r.path)?;
        reservoir.shared.gate.writable()?;
        let copies = routes.install_copy(from, to, &chosen).await?;
        let saved = format!(
            "Saved {} pages in a new Map in {}.",
            copies.len(),
            r.destination.home.name
        );
        if self.links.is_empty() {
            return Ok(saved);
        }
        let links = self.copy_links(reservoir, routes, store, &r, &copies).await;
        Ok(match links {
            Ok(()) => format!("{saved} Confirmed {} links.", self.links.len()),
            Err(e) => format!(
                "{saved} Link save not confirmed: {e}. Check the destination; do not repeat the import."
            ),
        })
    }
    async fn copy_links(
        &self,
        reservoir: &ResidentReservoir,
        routes: &MereRoutes,
        store: &mut Store,
        r: &Review,
        copies: &BTreeMap<Reference, Reference>,
    ) -> Result<(), String> {
        if Policy::read(
            &self.readers,
            routes,
            store,
            record(store, r.path.to, &r.path)?,
        )
        .await?
            != r.destination
        {
            return Err(STALE.into());
        }
        let mut links = ledger(store, r.path.to).await?;
        let original = ledger(store, r.path.from).await?;
        for i in &self.links {
            let (a, expected) = &r.links[*i];
            if original.held(a.id) != Some(a)
                || label(routes, store, a.target).await.as_ref() != Some(expected)
            {
                return Err(STALE.into());
            }
            let source = *copies.get(&a.source).ok_or(STALE)?;
            let target = *copies.get(&a.target).unwrap_or(&a.target);
            if label(routes, store, source).await.is_none()
                || label(routes, store, target).await.is_none()
            {
                return Err(STALE.into());
            }
            links.assert(Assertion {
                id: Uuid::new_v4(),
                source,
                target,
                predicate: a.predicate,
                via: "mere-panel".into(),
                created_at_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| STALE)?
                    .as_millis() as u64,
            })?;
        }
        reservoir.shared.gate.writable()?;
        store
            .save_links(r.path.to, &links)
            .await
            .map_err(|e| e.to_string())?;
        reservoir.shared.revision.fetch_add(1, Ordering::SeqCst);
        reservoir.shared.changed.notify_one();
        Ok(())
    }
}
