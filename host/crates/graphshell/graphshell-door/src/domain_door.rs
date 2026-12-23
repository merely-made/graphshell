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
        intent: RESERVOIR_ENSURE_MERE_INTENT.into(),
        payload: chirograph::wire::encode(&EnsureMereV1::new(domain)).map_err(err)?,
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
