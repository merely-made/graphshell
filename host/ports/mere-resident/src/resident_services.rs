use std::collections::BTreeSet;

use djinn::door::app_admission::{AllowedAppRoutes, AppRouteGrants};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::{AppGrant, NamePattern};
use serde::{Deserialize, Serialize};

use crate::resident_mere::mere_route_id;
use crate::resident_reservoir::{RESIDENT_RESERVOIR_ROUTE, ReservoirLane};
use crate::resident_status::RESIDENT_APP;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservoirStateV1 {
    Off,
    Unavailable,
    Open,
}

impl From<&ReservoirLane> for ReservoirStateV1 {
    fn from(lane: &ReservoirLane) -> Self {
        match lane {
            ReservoirLane::Off => Self::Off,
            ReservoirLane::Unavailable(_) => Self::Unavailable,
            ReservoirLane::Open(_) => Self::Open,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MereCountV1 {
    pub configured: usize,
    pub opened: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceV1 {
    pub name: String,
    pub opened: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServicesV1 {
    pub reservoir: ReservoirStateV1,
    pub meres: MereCountV1,
    pub routes: Vec<ServiceV1>,
    pub applications: Vec<ServiceV1>,
}

pub struct ServiceReport {
    pub grants: AppRouteGrants,
    pub reservoir: ReservoirStateV1,
    pub applications: Vec<AppId>,
    pub unopened_meres: BTreeSet<String>,
}

impl ServiceReport {
    pub fn current(&self) -> ServicesV1 {
        let allowed = self.grants.current();
        let served = served(&allowed);
        let is_served = |name: &str| served.iter().any(|route| route.as_str() == name);
        let opened = served
            .iter()
            .filter(|route| route.as_str().starts_with(&mere_route_id("")))
            .count();
        let unopened = self
            .unopened_meres
            .iter()
            .filter(|domain| !is_served(&mere_route_id(domain)))
            .count();
        let mut routes: BTreeSet<&str> = served
            .iter()
            .map(AppRouteId::as_str)
            .filter(|name| !name.contains('/'))
            .collect();
        if self.reservoir != ReservoirStateV1::Off {
            routes.insert(RESIDENT_RESERVOIR_ROUTE);
        }
        let mut applications: BTreeSet<&AppId> = self
            .applications
            .iter()
            .filter(|app| {
                allowed
                    .app_grant(app)
                    .is_some_and(|grant| *grant != AppGrant::new((*app).clone()))
            })
            .collect();
        applications.extend(allowed.iter().map(|(app, _)| app));
        ServicesV1 {
            reservoir: self.reservoir,
            meres: MereCountV1 {
                configured: opened + unopened,
                opened,
            },
            routes: routes
                .into_iter()
                .map(|name| ServiceV1 {
                    name: name.into(),
                    opened: is_served(name),
                })
                .collect(),
            applications: applications
                .into_iter()
                .filter(|app| app.as_str() != RESIDENT_APP)
                .map(|app| ServiceV1 {
                    name: app.as_str().into(),
                    opened: served.iter().any(|route| allowed.permits(app, route).is_ok()),
                })
                .collect(),
        }
    }
}

fn served(allowed: &AllowedAppRoutes) -> Vec<AppRouteId> {
    let mut asking = allowed.clone();
    let every = AppId::new("the services report");
    let mut grant = AppGrant::new(every.clone());
    grant.routes = vec![NamePattern::prefix("")];
    asking.grant_app(grant);
    asking
        .iter()
        .filter(|(app, _)| **app == every)
        .map(|(_, route)| route.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ostiary::route::ResidentEndpointRoute;

    use super::*;

    fn route(id: &str) -> ResidentEndpointRoute {
        ResidentEndpointRoute::new(id, Duration::from_millis(50)).unwrap()
    }

    fn granted(app: &str, routes: &[&str]) -> AppGrant {
        let mut grant = AppGrant::new(AppId::new(app));
        grant.routes = routes.iter().map(|name| NamePattern::exact(*name)).collect();
        grant
    }

    fn service(name: &str, opened: bool) -> ServiceV1 {
        ServiceV1 {
            name: name.into(),
            opened,
        }
    }

    fn report(reservoir: ReservoirStateV1) -> ServiceReport {
        let grants = AppRouteGrants::new(AllowedAppRoutes::none());
        grants.update(|routes| {
            routes.serve(route("identity"));
            routes.grant_app(crate::applications::resident_grant());
            routes.grant_app(granted("turnstone", &["identity", "reservoir"]));
            routes.grant_app(granted("knot", &["reservoir"]));
        });
        ServiceReport {
            grants,
            reservoir,
            applications: vec![AppId::new("turnstone"), AppId::new("knot")],
            unopened_meres: BTreeSet::new(),
        }
    }

    #[test]
    fn a_configured_reservoir_that_did_not_open_is_reported_so() {
        let services = report(ReservoirStateV1::Unavailable).current();
        assert_eq!(services.reservoir, ReservoirStateV1::Unavailable);
        assert_eq!(
            services.routes,
            [service("identity", true), service("reservoir", false)]
        );
        assert_eq!(
            services.applications,
            [service("knot", false), service("turnstone", true)]
        );
        let services = report(ReservoirStateV1::Off).current();
        assert_eq!(services.routes, [service("identity", true)]);
    }

    #[test]
    fn meres_are_counted_as_they_open_and_never_named() {
        let mut report = report(ReservoirStateV1::Open);
        report.unopened_meres = BTreeSet::from(["private-b".into(), "private-c".into()]);
        report.grants.update(|routes| {
            routes.serve(route("reservoir"));
            routes.serve(route("mere/private-a"));
        });
        report.grants.grant_default(route("ambient/mere/private-a"));
        report.grants.grant_default(route("coop/private-a"));
        let services = report.current();
        assert_eq!(services.meres, MereCountV1 { configured: 3, opened: 1 });
        assert_eq!(
            services.routes,
            [service("identity", true), service("reservoir", true)]
        );
        let text = serde_json::to_string(&services).unwrap();
        assert!(!text.contains("private"), "{text}");
        report.grants.update(|routes| routes.serve(route("mere/private-b")));
        assert_eq!(
            report.current().meres,
            MereCountV1 { configured: 3, opened: 2 }
        );
    }

    #[test]
    fn applications_follow_the_owners_grants() {
        let report = report(ReservoirStateV1::Off);
        report
            .grants
            .update(|routes| routes.grant_app(AppGrant::new(AppId::new("knot"))));
        report
            .grants
            .update(|routes| routes.grant_app(granted("cleromancy", &["identity"])));
        assert_eq!(
            report.current().applications,
            [service("cleromancy", true), service("turnstone", true)]
        );
    }
}
