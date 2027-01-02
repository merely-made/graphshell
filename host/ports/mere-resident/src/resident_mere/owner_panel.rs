use super::*;
use djinn::door::app_admission::AllowedAppRoutes;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AppAccess {
    pub application: String,
    pub explicit: bool,
    pub ambient: bool,
}

fn apps_with_access(policy: &AllowedAppRoutes, domain: &str) -> Result<Vec<AppAccess>, String> {
    let explicit = AppRouteId::new(mere_route_id(domain)).map_err(|e| e.to_string())?;
    let ambient = AppRouteId::new(ambient_mere_route_id(domain)).map_err(|e| e.to_string())?;
    let candidates: BTreeSet<_> = policy
        .iter()
        .filter(|(_, route)| *route == &explicit || *route == &ambient)
        .map(|(app, _)| app)
        .collect();
    Ok(candidates
        .into_iter()
        .filter_map(|app| {
            let explicit = policy.permits(app, &explicit).is_ok();
            let ambient = policy.permits(app, &ambient).is_ok();
            (explicit || ambient).then(|| AppAccess {
                application: app.as_str().to_owned(),
                explicit,
                ambient,
            })
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GraphAccess {
    pub name: String,
    pub guest: Option<(String, bool)>,
}

impl MereRoutes {
    pub async fn owner_panel_apps(&self, mere: &MereRecord) -> Result<Vec<AppAccess>, String> {
        if mere.persona != self.persona() || self.homes()?.home(mere).is_err() {
            return Err("The mere belongs to another persona.".into());
        }
        let domain = &*mere.route_key();
        if let Some(shared) = self.inner.served.lock().await.get(domain).cloned() {
            shared.custody.writable()?;
        } else if let Some(log) = self.inner.logs.lock().await.get(domain).cloned() {
            if !log.available() {
                return Err("The history is locked.".into());
            }
            let application = log.owner();
            self.homes()?.guard(mere)?.check(application)?;
            return Ok(apps_with_access(&self.inner.grants.current(), domain)?
                .into_iter()
                .filter(|entry| entry.application == application)
                .collect());
        } else if let Some(replica) = self.inner.causal_served.lock().await.get(domain).cloned() {
            replica.check_access()?;
        } else {
            return Err("The domain is unavailable.".into());
        }
        let guard = self.homes()?.guard(mere)?;
        let mut apps = apps_with_access(&self.inner.grants.current(), domain)?;
        apps.retain(|a| guard.check(&a.application).is_ok());
        Ok(apps)
    }

    /// Bound histories may add a record to an existing session. Whole
    /// session readers can then see it; an item invitation cannot expand.
    /// A copied Map always starts a separate session with no guests.
    pub(crate) async fn import_readers(
        &self,
        record: &MereRecord,
    ) -> Result<BTreeSet<String>, String> {
        let mut readers = BTreeSet::new();
        let Some(shared) = self
            .inner
            .served
            .lock()
            .await
            .get(&record.route_key())
            .cloned()
        else {
            return Ok(readers);
        };
        if !shared.domain_bound() {
            return Ok(readers);
        }
        if shared.mere != record.id || shared.persona != record.persona {
            return Err("The selected mere changed.".into());
        }
        shared.custody.writable()?;
        let live = shared.sessions().list().await.map_err(|e| e.to_string())?;
        for m in live.into_iter().filter(|m| m.trashed.is_none()) {
            let custody = shared
                .coop_custody
                .as_ref()
                .ok_or("Session readers unavailable.")?;
            let owner = coop_identity(custody)?;
            for g in graphshell_host::coop::read_session_readers(
                shared.backend.clone(),
                m.session_id,
                owner,
                graphshell_host::coop::now_ms(),
            )
            .await?
            {
                readers.insert(graphshell_host::coop::hex(&g.identity));
            }
            if coop_identity(custody)? != owner {
                return Err("Session owner changed.".into());
            }
        }
        shared.custody.writable()?;
        Ok(readers)
    }

    pub async fn owner_panel_graph(
        &self,
        mere: &MereRecord,
        graph: SessionId,
    ) -> Result<GraphAccess, String> {
        let shared = self
            .inner
            .served
            .lock()
            .await
            .get(&mere.route_key())
            .cloned()
            .ok_or("Graph invitation information unavailable.")?;
        if shared.mere != mere.id || shared.persona != mere.persona {
            return Err("The focused mere has changed.".into());
        }
        shared.custody.writable()?;
        let manifest = shared
            .sessions()
            .list()
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|m| m.session_id == graph && m.trashed.is_none())
            .ok_or("The focused graph is unavailable.")?;
        let custody = shared
            .coop_custody
            .as_ref()
            .ok_or("Graph co-op custody unavailable.")?;
        let epoch = custody
            .custody_epoch()
            .map_err(|_| "Graph custody unavailable.")?;
        let owner = coop_identity(custody)?;
        let grant = graphshell_host::coop::read_guest_access(
            shared.backend.clone(),
            graph,
            owner,
            graphshell_host::coop::now_ms(),
        )
        .await?;
        shared.custody.writable()?;
        if coop_identity(custody)? != owner || custody.custody_epoch().ok() != Some(epoch) {
            return Err("The focused graph owner has changed.".into());
        }
        Ok(GraphAccess {
            name: manifest
                .display_name
                .unwrap_or_else(|| graph.as_uuid().to_string()),
            guest: grant.map(|g| (graphshell_host::coop::hex(&g.identity), g.can_edit)),
        })
    }
}

fn coop_identity(
    custody: &Arc<dyn dramatis_resident::custody_host::ResidentCustody>,
) -> Result<[u8; 32], String> {
    if custody.is_locked() {
        return Err("Graph co-op custody is locked.".into());
    }
    Ok(custody.master_public_key().to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn owner_panel_reads_live_direct_and_ambient_policy() {
        let fixture = super::super::fixture::fixture(51, "scratch").await;
        let mere = fixture
            .reservoir
            .meres()
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.domain.as_str() == "scratch")
            .unwrap();
        let app = AppId::new("knot-editor");
        let explicit = AppRouteId::new(mere_route_id("scratch")).unwrap();
        let ambient = AppRouteId::new(ambient_mere_route_id("scratch")).unwrap();
        fixture.grants.grant(
            app.clone(),
            ResidentEndpointRoute::new(ambient.as_str(), MERE_NOTICE_POLL).unwrap(),
        );
        let find = |rows: Vec<AppAccess>| rows.into_iter().find(|r| r.application == app.as_str());
        let before = find(fixture.routes.owner_panel_apps(&mere).await.unwrap()).unwrap();
        assert!(before.explicit && before.ambient);
        fixture
            .grants
            .update(|p| p.set_denied(app.clone(), explicit.clone(), true));
        let ambient_only = find(fixture.routes.owner_panel_apps(&mere).await.unwrap()).unwrap();
        assert!(ambient_only.ambient && !ambient_only.explicit);
        fixture
            .grants
            .update(|p| p.set_denied(app.clone(), ambient.clone(), true));
        assert!(find(fixture.routes.owner_panel_apps(&mere).await.unwrap()).is_none());
        fixture
            .grants
            .update(|p| p.set_denied(app.clone(), explicit.clone(), false));
        assert!(
            find(fixture.routes.owner_panel_apps(&mere).await.unwrap())
                .unwrap()
                .explicit
        );
    }
}
