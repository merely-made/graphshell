//! Distinguish eligibility, actual live history and graph disclosure.
use super::*;
use crate::resident_reservoir::common::History;

pub(crate) struct Activation(std::sync::Weak<Routes>);
impl Activation {
    pub(crate) async fn serve(&self, records: Vec<MereRecord>) {
        let Some(inner) = self.0.upgrade() else {
            return;
        };
        let routes = MereRoutes { inner };
        for record in records {
            if routes
                .inner
                .registered
                .get(record.domain.as_str())
                .is_some_and(|i| !i.kept_log)
                && routes.uses_causal_store(&record).unwrap_or(false)
                && let Err(reason) = routes.serve(&record).await
            {
                tracing::warn!(%reason,"personal domain unavailable on this device");
            }
        }
    }
}

impl MereRoutes {
    pub(crate) fn activation(&self) -> Activation {
        Activation(Arc::downgrade(&self.inner))
    }

    pub(crate) fn homes(&self) -> Result<&crate::resident_reservoir::homes::Catalog, String> {
        self.inner
            .homes
            .get()
            .ok_or_else(|| "load reservoir access first".to_string())
    }

    pub(crate) fn reservoir_app(&self, app: &AppId) -> bool {
        let route = crate::resident_reservoir::RESIDENT_RESERVOIR_ROUTE;
        AppRouteId::new(route).is_ok_and(|id| self.inner.grants.current().permits(app, &id).is_ok())
    }

    pub(crate) fn may_read(&self, record: &MereRecord, app: &AppId) -> bool {
        let Ok(route) = AppRouteId::new(mere_route_id(&record.route_key())) else {
            return false;
        };
        self.homes()
            .and_then(|h| h.guard(record))
            .and_then(|g| g.check(app.as_str()))
            .is_ok()
            && self.inner.grants.current().permits(app, &route).is_ok()
    }

    /// A missing validator may prevent serving this domain. Ask what the
    /// existing grants would permit if installed; never publish the route.
    pub(crate) fn may_list(&self, record: &MereRecord, app: &AppId) -> bool {
        let id = mere_route_id(&record.route_key());
        let Ok(candidate) = ResidentEndpointRoute::new(&id, MERE_NOTICE_POLL) else {
            return false;
        };
        let Ok(route) = AppRouteId::new(id) else {
            return false;
        };
        let mut grants = self.inner.grants.current();
        grants.grant_default(candidate);
        grants.permits(app, &route).is_ok()
    }

    pub(crate) async fn history_detail(&self, record: &MereRecord) -> (Option<String>, bool) {
        if let Some(reason) = self.inner.carry_failures.lock().await.get(&record.id) {
            return (Some((*reason).to_owned()), true);
        }
        let Some(blobs) = &self.inner.domain_blobs else {
            return (None, false);
        };
        let Some(graph) = self
            .inner
            .causal_served
            .lock()
            .await
            .get(&record.route_key())
            .cloned()
        else {
            return (None, false);
        };
        if graph.view().await.is_err() {
            return (None, true);
        }
        if graph.transferred().files().next().is_none() {
            return (None, false);
        }
        let Ok(media) = graph.media(blobs).await else {
            return (None, true);
        };
        match media.transfer_status().await {
            Ok(detail) => (detail, false),
            Err(_) => (
                Some(
                    "Some transferred files are unavailable. Check access to the originals.".into(),
                ),
                true,
            ),
        }
    }

    /// Only the active owner can establish availability. A personal
    /// preference by itself is never proof of replication or delivery.
    pub async fn history_mode(&self, record: &MereRecord) -> History {
        if self.homes().and_then(|h| h.home(record)).is_err() {
            return History::Unavailable;
        }
        let key = record.route_key();
        if let Some(local) = self.inner.served.lock().await.get(&key) {
            return if local.custody.writable().is_ok() {
                History::Local
            } else {
                History::Unavailable
            };
        }
        if let Some(log) = self.inner.logs.lock().await.get(&key) {
            return if log.available() {
                History::Local
            } else {
                History::Unavailable
            };
        }
        if self
            .inner
            .causal_served
            .lock()
            .await
            .get(&key)
            .is_some_and(|r| r.check_access().is_ok())
        {
            History::Personal
        } else {
            History::Unavailable
        }
    }
}
