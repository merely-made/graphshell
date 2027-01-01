//! Cross-domain reading is separate from route enrollment. Only the
//! trusted owner window can transition a pending request to a grant.
use super::common::{Fact, History, Reading};
use super::*;
use crate::resident_status::PanelOpener;
use catchment::{HomeId, MereId};
use mere_overmap::owner_window::{Alternative, Focus, Pick};
use pandect::common_graph::Reference;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, OnceLock},
    time::Instant,
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct Requests {
    panel: OnceLock<PanelOpener>,
    sessions: Mutex<BTreeMap<Uuid, Entry>>,
}
#[derive(Clone)]
struct Entry {
    app: AppId,
    request: Uuid,
    home: HomeId,
    opened: Instant,
    allowed: Option<(MereId, Option<Reference>)>,
}
const CLOSED: &str = "The requested view is unavailable or has been withdrawn";
impl Requests {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<Uuid, Entry>>, String> {
        let mut m = self.sessions.lock().map_err(|_| CLOSED)?;
        m.retain(|_, r| r.allowed.is_some() || r.opened.elapsed() < Duration::from_secs(180));
        Ok(m)
    }
    pub(super) fn release(&self, connection: Uuid) {
        if let Ok(mut m) = self.lock() {
            m.remove(&connection);
        }
    }
}

impl ResidentReservoir {
    pub fn install_picker(&self, panel: PanelOpener) {
        let _ = self.shared.picks.panel.set(panel);
    }

    /// Run in the pinned owner viewer, never through a public app route.
    pub async fn pending_pick(&self, routes: &MereRoutes) -> Option<Pick> {
        self.shared.gate.writable().ok()?;
        let entry = self
            .shared
            .picks
            .lock()
            .ok()?
            .values()
            .filter(|r| r.allowed.is_none())
            .min_by_key(|r| r.opened)
            .cloned()?;
        self.candidates(routes, &entry).await.ok()
    }

    async fn candidates(&self, routes: &MereRoutes, e: &Entry) -> Result<Pick, String> {
        let store = self.shared.store.lock().await;
        let home = store
            .home(e.home)
            .filter(|h| h.access.allows(e.app.as_str()))
            .ok_or(CLOSED)?;
        let mut choices = vec![];
        for r in store.records_in(e.home).ok_or(CLOSED)?.values() {
            let Ok(facts) = permitted(routes, &store, &e.app, r, None).await else {
                continue;
            };
            if facts.is_empty() {
                continue;
            }
            let domain = r.domain.to_string();
            for fact in facts {
                choices.push(Alternative {
                    store: r.id,
                    domain: domain.clone(),
                    label: fact.label,
                    item: Some(fact.reference),
                });
            }
            choices.push(Alternative {
                store: r.id,
                domain: domain.clone(),
                item: None,
                label: format!("All permitted items in {domain}, including new items"),
            });
        }
        self.shared.gate.writable()?;
        Ok(Pick {
            id: e.request,
            app: e.app.as_str().to_owned(),
            home: home.name.clone(),
            alternatives: choices,
        })
    }

    /// Rebuild on approval. Neither an old list index nor a changed title is consent.
    pub async fn decide_pick(
        &self,
        routes: &MereRoutes,
        id: Uuid,
        choice: Option<Alternative>,
    ) -> Result<(), String> {
        let (connection, e) = self
            .shared
            .picks
            .lock()?
            .iter()
            .find(|(_, r)| r.request == id && r.allowed.is_none())
            .map(|(c, e)| (*c, e.clone()))
            .ok_or(CLOSED)?;
        let Some(choice) = choice else {
            self.shared.picks.release(connection);
            return Ok(());
        };
        if !self
            .candidates(routes, &e)
            .await?
            .alternatives
            .contains(&choice)
        {
            return Err(CLOSED.into());
        }
        let mut map = self.shared.picks.lock()?;
        let held = map
            .get_mut(&connection)
            .filter(|h| h.request == id && h.allowed.is_none())
            .ok_or(CLOSED)?;
        held.allowed = Some((choice.store, choice.item));
        Ok(())
    }
}

async fn permitted(
    routes: &MereRoutes,
    store: &homes::Store,
    app: &AppId,
    r: &MereRecord,
    one: Option<Reference>,
) -> Result<Vec<Fact>, String> {
    let allowed = || {
        routes.reservoir_app(app)
            && store.allows_record(r.id, app.as_str())
            && routes.may_read(r, app)
    };
    if !allowed()
        || one.is_some_and(|f| f.store != r.id)
        || routes.history_mode(r).await == History::Unavailable
    {
        return Err(CLOSED.into());
    }
    let facts = ReservoirEndpoint::titles(routes, r, one).await?;
    if !allowed() || one.is_some_and(|f| facts.len() != 1 || facts[0].reference != f) {
        return Err(CLOSED.into());
    }
    Ok(facts)
}

impl ReservoirEndpoint {
    // Handoff to the trusted local window, never a grant of the entire
    // owner's graph to this caller. Re-read on the original connection.
    pub(super) fn inspect(
        &self,
        home: HomeId,
        item: Reference,
        temporary: bool,
    ) -> Result<(), String> {
        let panel = self
            .shared
            .picks
            .panel
            .get()
            .ok_or("Open the installed Mere viewer to inspect this item.")?;
        let view = if temporary {
            self.run(self.read_pick())?.ok_or(CLOSED)?
        } else {
            self.run(self.read(home))?
        };
        let fact = view
            .facts
            .iter()
            .find(|f| view.home == home && item == f.reference)
            .ok_or(CLOSED)?;
        panel(Focus {
            domain: Some(DomainId::new(&fact.domain).map_err(|_| CLOSED)?),
            mere_id: Some(item.store),
            graph: Some(item.session),
        })
    }
    pub(super) fn ask_pick(&self, home: HomeId) -> Result<(), String> {
        let staff = &self.shared.picks;
        let panel = staff
            .panel
            .get()
            .ok_or("Use an installed resident with its trusted Mere window to request access.")?;
        let app = self.application.as_ref().ok_or(CLOSED)?;
        let permitted = self.run(async {
            self.shared
                .store
                .lock()
                .await
                .home(home)
                .is_some_and(|h| h.access.allows(app.as_str()))
        });
        if !permitted {
            return Err(CLOSED.into());
        }
        {
            let mut rows = staff.lock()?;
            if rows.len() >= 64 || rows.contains_key(&self.connection) {
                return Err(CLOSED.into());
            }
            rows.insert(
                self.connection,
                Entry {
                    app: app.clone(),
                    request: Uuid::new_v4(),
                    home,
                    opened: Instant::now(),
                    allowed: None,
                },
            );
        }
        if let Err(reason) = panel(Focus::default()) {
            staff.release(self.connection);
            return Err(reason);
        }
        Ok(())
    }

    pub(super) async fn read_pick(&self) -> Result<Option<Reading>, String> {
        let held = self
            .shared
            .picks
            .lock()?
            .get(&self.connection)
            .cloned()
            .ok_or(CLOSED)?;
        if self.application.as_ref() != Some(&held.app) {
            return Err(CLOSED.into());
        }
        let Some((store_id, item)) = held.allowed else {
            return Ok(None);
        };
        let routes = self.routes.as_ref().ok_or(CLOSED)?;
        self.shared.gate.writable()?;
        let store = self.shared.store.lock().await;
        let record = store
            .records_in(held.home)
            .and_then(|rows| rows.values().find(|r| r.id == store_id))
            .ok_or(CLOSED)?;
        let links = common::ledger(&store, held.home).await?;
        let facts = permitted(routes, &store, &held.app, record, item).await?;
        let references: BTreeSet<_> = facts.iter().map(|f| f.reference).collect();
        let edges = links.project(|r| references.contains(&r));
        self.shared.gate.writable()?;
        Ok(Some(Reading {
            home: held.home,
            incomplete: true,
            owners: vec![],
            facts,
            edges,
        }))
    }
}
