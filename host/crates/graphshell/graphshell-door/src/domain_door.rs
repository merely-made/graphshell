use chirograph::{
    CarrierRequestBody, CarrierResponseBody, IntentInvocation, IntentResult, ProjectionSession,
};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::AppDeclaration;
use sceno::InstanceId;
use serde::{Deserialize, Serialize};

use crate::projection::AppBrokerClient;

pub const RESIDENT_RESERVOIR_ROUTE: &str = "reservoir";
pub const RESERVOIR_ENSURE_MERE_INTENT: &str = "mere.reservoir.ensure";
pub const ENSURE_MERE_SCHEMA: &str = "mere.reservoir.ensure/v1";
pub const RESERVOIR_ENSURE_IN_INTENT: &str = "mere.reservoir.ensure-in";
pub const ENSURE_IN_SCHEMA: &str = "mere.reservoir.ensure-in/v1";

/// A separate intent so older residents cannot ignore a selected home and
/// accidentally create the record in the personal default instead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnsureInV1 {
    pub schema: String,
    pub domain: String,
    pub home: String,
}

impl EnsureInV1 {
    pub fn new(domain: impl Into<String>, home: impl Into<String>) -> Self {
        Self {
            schema: ENSURE_IN_SCHEMA.into(),
            domain: domain.into(),
            home: home.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnsureMereV1 {
    pub schema: String,
    pub domain: String,
}

impl EnsureMereV1 {
    pub fn new(domain: impl Into<String>) -> Self {
        Self {
            schema: ENSURE_MERE_SCHEMA.to_string(),
            domain: domain.into(),
        }
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub async fn ensure_domain(
    endpoint: &str,
    app: &AppId,
    declaration: &AppDeclaration,
    domain: &str,
) -> Result<String, String> {
    ensure_domain_for(endpoint, app, declaration, domain, None, None).await
}

fn enrollment(
    found: &str,
    expected: Option<&str>,
    domain: &str,
    home: Option<&str>,
) -> Result<(&'static str, Vec<u8>), String> {
    if found.is_empty() || expected.is_some_and(|wanted| wanted != found) {
        return Err("the running resident keeps another persona's data".into());
    }
    match home {
        Some(id) if expected.is_some() && !id.trim().is_empty() => Ok((
            RESERVOIR_ENSURE_IN_INTENT,
            chirograph::wire::encode(&EnsureInV1::new(domain, id)).map_err(err)?,
        )),
        Some(_) => Err("a selected home needs its persona and ID".into()),
        None => Ok((
            RESERVOIR_ENSURE_MERE_INTENT,
            chirograph::wire::encode(&EnsureMereV1::new(domain)).map_err(err)?,
        )),
    }
}

/// Verify the persona on this connection before sending a mutation.
/// The caller supplies the selected home UUID, never a physical store ID.
///
/// # Errors
/// Reject a different resident, unavailable home, invalid declaration or
/// refused enrollment. Never retry a selected request against the default.
pub async fn ensure_domain_for(
    endpoint: &str,
    app: &AppId,
    declaration: &AppDeclaration,
    domain: &str,
    expected_persona: Option<&str>,
    home: Option<&str>,
) -> Result<String, String> {
    let route = AppRouteId::new(RESIDENT_RESERVOIR_ROUTE).map_err(err)?;
    let mut reservoir =
        AppBrokerClient::open_declared_route_at(endpoint, app.clone(), route, declaration.clone())
            .await
            .map_err(err)?;
    let persona = reservoir
        .read_cards()
        .await
        .map_err(err)?
        .into_iter()
        .flat_map(|card| card.card.values)
        .find(|value| value.label == "Persona")
        .ok_or("resident did not disclose persona")?
        .value;
    let (intent, payload) = enrollment(&persona, expected_persona, domain, home)?;
    let request = reservoir
        .open_session()
        .await
        .map_err(err)?
        .descriptor
        .projections
        .into_iter()
        .next()
        .ok_or("no reservoir projection")?
        .request;
    let session: ProjectionSession = request.session.clone();
    let snapshot = reservoir.snapshot(request).await.map_err(err)?;
    let ensure = IntentInvocation {
        session,
        target: InstanceId(0),
        observed_epoch: snapshot.scene.epoch,
        observed_revision: snapshot.scene.revision,
        intent: intent.into(),
        payload,
    };
    match reservoir
        .request_body(CarrierRequestBody::Intent(ensure))
        .await
        .map_err(err)?
    {
        CarrierResponseBody::Intent(IntentResult::Accepted) => {},
        other => return Err(format!("the resident refused: {other:?}")),
    }
    reservoir.close().await.map_err(err)?;
    Ok(persona)
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOME: &str = "00000000-0000-4000-8000-000000000042";

    #[test]
    fn default_and_selected_enrollment_cannot_be_confused() {
        let (intent, body) = enrollment("me", None, "notes", None).unwrap();
        assert_eq!(intent, RESERVOIR_ENSURE_MERE_INTENT);
        assert_eq!(
            body,
            chirograph::wire::encode(&EnsureMereV1::new("notes")).unwrap()
        );
        let (intent, body) = enrollment("me", Some("me"), "notes", Some(HOME)).unwrap();
        assert_eq!(intent, RESERVOIR_ENSURE_IN_INTENT);
        let request: EnsureInV1 = chirograph::wire::decode(&body).unwrap();
        assert_eq!(request, EnsureInV1::new("notes", HOME));
        assert_eq!(request.schema, ENSURE_IN_SCHEMA);
        assert!(chirograph::wire::decode::<EnsureMereV1>(&body).is_err());
    }

    #[test]
    fn persona_mismatch_never_constructs_an_enrollment_mutation() {
        for home in [None, Some(HOME)] {
            assert!(enrollment("other", Some("me"), "notes", home).is_err());
        }
        assert!(enrollment("me", None, "notes", Some(HOME)).is_err());
        assert!(enrollment("me", Some("me"), "notes", Some("")).is_err());
    }
}
