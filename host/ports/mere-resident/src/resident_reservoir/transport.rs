//! The legacy session still enumerates only the personal partitions.
//! A separate projection per permitted home carries its current graph.
use super::*;
use catchment::HomeId;
use ostiary::app_admission::AppRouteId;
use uuid::Uuid;

const PREFIX: &str = "mere.common-graph/v1/";

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl ReservoirEndpoint {
    pub(super) fn declared(&self, key: &str) -> bool {
        let Ok(route) = AppRouteId::new(crate::resident_mere::mere_route_id(key)) else {
            return false;
        };
        self.declaration
            .as_ref()
            .is_none_or(|d| d.declares_route(&route))
    }

    pub(super) fn choose_action() -> AdvertisedAction {
        AdvertisedAction {
            intent: IntentReference(RESERVOIR_ENSURE_IN_INTENT.into()),
            label: "Open in a chosen Mere".into(),
            explanation: "Open this domain only in the selected Mere.".into(),
            payload_schema: ENSURE_IN_SCHEMA.into(),
            ..Self::ensure_action()
        }
    }

    pub(super) fn enroll(
        &self,
        intent: &IntentInvocation,
    ) -> Result<MereRecord, homes::Enrollment> {
        let persona = self.shared.persona;
        let (home, name) = if intent.intent.as_str() == RESERVOIR_ENSURE_IN_INTENT {
            let e: EnsureInV1 = chirograph::wire::decode(&intent.payload).map_err(err)?;
            if e.schema != ENSURE_IN_SCHEMA {
                return Err("unknown ensure-in schema".into());
            }
            (HomeId(Uuid::parse_str(&e.home).map_err(err)?), e.domain)
        } else {
            let e: EnsureMereV1 = chirograph::wire::decode(&intent.payload).map_err(err)?;
            if e.schema != ENSURE_MERE_SCHEMA {
                return Err("unknown ensure-mere schema".into());
            }
            (HomeId::personal(persona), e.domain)
        };
        let domain = DomainId::new(name).map_err(err)?;
        let key = if home == HomeId::personal(persona) {
            domain.to_string()
        } else {
            format!("{domain}/{}", home.partition(persona, &domain))
        };
        if !self.declared(&key) {
            return Err("the application did not declare this domain route".into());
        }
        self.run(self.shared.enroll(
            self.routes.as_ref(),
            self.application.as_ref(),
            home,
            domain,
        ))
    }

    pub(super) fn parse_home(session: &ProjectionSession) -> Option<HomeId> {
        Some(HomeId(session.0.strip_prefix(PREFIX)?.parse().ok()?))
    }

    pub(super) fn offers(&self) -> Vec<ProjectionOffer> {
        let mut offers = vec![ProjectionOffer {
            label: "This persona's meres".into(),
            request: Self::request(),
        }];
        if let Some(app) = &self.application {
            self.run(async {
                if let Ok(store) = self.shared.store().await {
                    for home in store.homes().filter(|h| h.access.allows(app.as_str())) {
                        offers.push(ProjectionOffer {
                            label: home.name,
                            request: ProjectionRequest {
                                session: ProjectionSession(format!("{PREFIX}{}", home.id.0)),
                                ..Self::request()
                            },
                        });
                    }
                }
            });
        }
        offers
    }

    pub(super) fn for_session(
        &self,
        session: &ProjectionSession,
    ) -> Result<Vec<ServedCard>, String> {
        if *session == Self::session() {
            return self.cards();
        }
        let home = Self::parse_home(session).ok_or("unknown reservoir projection")?;
        let reading = self.run(self.read(home))?;
        let mut card = PortableCardV1 {
            title: "Common graph".into(),
            values: vec![
                CardValueV1 {
                    label: "Coverage".into(),
                    value: if reading.incomplete {
                        "Incomplete"
                    } else {
                        "Complete"
                    }
                    .into(),
                },
                CardValueV1 {
                    label: "Graph v1".into(),
                    value: serde_json::to_string(&reading).map_err(err)?,
                },
            ],
            media: Vec::new(),
            badges: Vec::new(),
        };
        for owner in &reading.owners {
            if let Some(detail) = &owner.detail {
                card.values.push(CardValueV1 {
                    label: format!("{} sync", owner.domain),
                    value: detail.clone(),
                });
            }
            card.values.push(CardValueV1 {
                label: owner.domain.clone(),
                value: match owner.history {
                    common::History::Personal => "Personal mesh",
                    common::History::Local => "This device",
                    common::History::Unavailable => "Owner unavailable",
                }
                .into(),
            });
        }
        Ok(vec![ServedCard {
            source: "common".into(),
            label: card.title.clone(),
            bytes: serde_json::to_vec(&card).map_err(err)?,
            actions: vec![AdvertisedAction {
                intent: IntentReference(common::LINK_INTENT.into()),
                label: "Edit a link".into(),
                explanation: "Assert or withdraw a relation here after checking both owners."
                    .into(),
                payload_schema: common::LINK_SCHEMA.into(),
                ..Self::ensure_action()
            }],
        }])
    }
}
