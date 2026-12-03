// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The resident's services, as its status reports them (long-runs D59, D73):
//! what it was configured for and which of it opened, so an update that loses
//! one can be rolled back.
//!
//! Names only. A mere's routes carry its domain, so meres are counted and not
//! named, and why a service did not open stays in the log: a reason can hold
//! a path. Read from the door's grants as they stand, so a mere or an
//! application admitted later is counted.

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
    /// Off by the owner's setting.
    Off,
    /// On, and it could not open.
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
    /// The meres the reservoir holds, and those whose route is served.
    pub meres: MereCountV1,
    /// The resident's own routes, none of a mere's.
    pub routes: Vec<ServiceV1>,
    /// The applications the owner granted; opened is one the door lets onto a
    /// served route.
    pub applications: Vec<ServiceV1>,
}

/// What the resident composed at start, read against the door's grants.
pub struct ServiceReport {
    pub grants: AppRouteGrants,
    pub reservoir: ReservoirStateV1,
    /// The applications the owner's settings granted at start.
    pub applications: Vec<AppId>,
    /// The domains whose mere route did not open at start.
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
        // Every route name with a domain or a peer in it has a slash.
        let mut routes: BTreeSet<&str> = served
            .iter()
            .map(AppRouteId::as_str)
            .filter(|name| !name.contains('/'))
            .collect();
        if self.reservoir != ReservoirStateV1::Off {
            routes.insert(RESIDENT_RESERVOIR_ROUTE);
        }
        // Granted at start and not removed since, and any admitted since.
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

/// Every route the door serves. The grants list routes by application, so a
/// copy of them is asked as one that may open any.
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
        // Knot's one route is the reservoir's.
        assert_eq!(
            services.applications,
            [service("knot", false), service("turnstone", true)]
        );
        // Off by the owner's setting, it was not configured.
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
        // One that opens later leaves the unopened.
        report.grants.update(|routes| routes.serve(route("mere/private-b")));
        assert_eq!(
            report.current().meres,
            MereCountV1 { configured: 3, opened: 2 }
        );
    }

    #[test]
    fn applications_follow_the_owners_grants() {
        let report = report(ReservoirStateV1::Off);
        // Removed while running, as the grant watch empties a grant.
        report
            .grants
            .update(|routes| routes.grant_app(AppGrant::new(AppId::new("knot"))));
        // A yes to the consent prompt.
        report
            .grants
            .update(|routes| routes.grant_app(granted("cleromancy", &["identity"])));
        assert_eq!(
            report.current().applications,
            [service("cleromancy", true), service("turnstone", true)]
        );
    }
}
