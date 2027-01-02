//! An app may create a local Mere. The application wire format cannot
//! specify policies, partition IDs, or a sync mode.
use super::*;
use catchment::{HomeAccess, HomeId};
use chirograph::{CarrierRequestBody, CarrierResponseBody};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CREATE_INTENT: &str = "mere.reservoir.create-home";
pub const CREATE_SCHEMA: &str = "mere.reservoir.create-home/v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateHomeV1 {
    pub schema: String,
    pub request: Uuid,
    pub name: String,
}

fn label(request: Uuid) -> String {
    format!("Created Mere {request}")
}

impl ReservoirEndpoint {
    pub(super) fn create_action() -> AdvertisedAction {
        AdvertisedAction {
            intent: IntentReference(CREATE_INTENT.into()),
            label: "Create a Mere on this device".into(),
            explanation: "Use default access. The owner controls replication and permissions.".into(),
            payload_schema: CREATE_SCHEMA.into(),
            ..Self::ensure_action()
        }
    }

    pub(super) fn create_local(&mut self, payload: &[u8]) -> Result<(), String> {
        let request: CreateHomeV1 = chirograph::wire::decode(payload).map_err(|e| e.to_string())?;
        let app = self
            .application
            .as_ref()
            .ok_or("an admitted application is required")?;
        if request.schema != CREATE_SCHEMA
            || request.request.is_nil()
            || !self
                .routes
                .as_ref()
                .is_some_and(|routes| routes.reservoir_app(app))
        {
            return Err("invalid or unauthorized local Mere request".into());
        }
        let reservoir = ResidentReservoir {
            shared: self.shared.clone(),
        };
        let home = self.run(reservoir.create_home(request.name, HomeAccess::default()))?;
        self.created = Some((request.request, home.id));
        Ok(())
    }

    pub(super) fn creation(&self, store: &homes::Store) -> Option<CardValueV1> {
        let (request, id) = self.created?;
        let app = self.application.as_ref()?;
        store
            .home(id)
            .filter(|h| h.access.allows(app.as_str()))
            .map(|h| CardValueV1 {
                label: label(request),
                value: h.id.0.to_string(),
            })
    }
}

impl client::Client {
    /// Read the confirmation from this same connection. Never infer an ID
    /// from a possibly duplicate name or automatically repeat a creation.
    pub async fn create_local(&mut self, name: String) -> Result<HomeId, String> {
        let request = Uuid::new_v4();
        self.0.open_session().await.map_err(|e| e.to_string())?;
        let snapshot = self
            .0
            .snapshot(chirograph::ProjectionRequest {
                version: self.0.projection_version(),
                ..ReservoirEndpoint::request()
            })
            .await
            .map_err(|e| e.to_string())?;
        let intent = IntentInvocation {
            target: RESERVOIR_INSTANCE,
            session: snapshot.session,
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: CREATE_INTENT.into(),
            payload: chirograph::wire::encode(&CreateHomeV1 {
                schema: CREATE_SCHEMA.into(),
                request,
                name,
            })
            .map_err(|e| e.to_string())?,
        };
        match self
            .0
            .request_body(CarrierRequestBody::Intent(intent))
            .await
            .map_err(|e| e.to_string())?
        {
            CarrierResponseBody::Intent(IntentResult::Accepted) => {},
            other => return Err(format!("local Mere not confirmed: {other:?}")),
        }
        let confirmed = label(request);
        self.0
            .read_cards()
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .flat_map(|c| c.card.values)
            .find(|v| v.label == confirmed)
            .and_then(|v| v.value.parse().ok())
            .map(HomeId)
            .ok_or_else(|| {
                "the Mere was created but its ID was not confirmed; refresh the list".into()
            })
    }
}
