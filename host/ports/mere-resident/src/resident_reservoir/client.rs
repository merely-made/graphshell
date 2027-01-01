//! An admitted app gets the permitted choices, never the raw home catalog.
use super::common::{Change, LINK_INTENT, LINK_SCHEMA, LinkV1, Reading};
use super::*;
use catchment::HomeId;
use chirograph::{CarrierRequestBody, CarrierResponseBody};
use graphshell_door::projection::AppBrokerClient;
use ostiary::app_admission::AppRouteId;
use ostiary::declaration::AppDeclaration;

pub struct Client(pub(super) AppBrokerClient);
pub struct Selection {
    pub reading: Reading,
    session: ProjectionSession,
    stamp: ContentHash,
    epoch: SceneEpoch,
    revision: Revision,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Client {
    pub async fn connect(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
    ) -> Result<Self, String> {
        let route = AppRouteId::new(RESIDENT_RESERVOIR_ROUTE).map_err(err)?;
        AppBrokerClient::open_declared_route_at(endpoint, app, route, declaration)
            .await
            .map(Self)
            .map_err(err)
    }

    pub async fn choices(&mut self) -> Result<Vec<(HomeId, String)>, String> {
        Ok(self
            .0
            .open_session()
            .await
            .map_err(err)?
            .descriptor
            .projections
            .into_iter()
            .filter_map(|p| Some((ReservoirEndpoint::parse_home(&p.request.session)?, p.label)))
            .collect())
    }

    pub async fn read(&mut self, home: HomeId) -> Result<Selection, String> {
        let request = self
            .0
            .open_session()
            .await
            .map_err(err)?
            .descriptor
            .projections
            .into_iter()
            .find(|p| ReservoirEndpoint::parse_home(&p.request.session) == Some(home))
            .ok_or("unknown Mere")?
            .request;
        let snapshot = self.0.snapshot(request).await.map_err(err)?;
        let session = snapshot.session;
        let offer = snapshot
            .presentation
            .offers
            .values()
            .flatten()
            .find(|o| o.codec == PresentationCodec::PortableCardV1)
            .ok_or("missing graph")?;
        let bytes = self
            .0
            .resource(session.clone(), offer.resource)
            .await
            .map_err(err)?;
        let card: PortableCardV1 = serde_json::from_slice(&bytes).map_err(err)?;
        let value = card
            .values
            .into_iter()
            .find(|v| v.label == "Graph v1")
            .ok_or("missing graph v1")?;
        let reading: Reading = serde_json::from_str(&value.value).map_err(err)?;
        if reading.home != home || ReservoirEndpoint::parse_home(&session) != Some(home) {
            return Err("wrong Mere".into());
        }
        Ok(Selection {
            stamp: reading.stamp()?,
            reading,
            session,
            epoch: snapshot.scene.epoch,
            revision: snapshot.scene.revision,
        })
    }

    /// Consumes the reviewed selection. Never retry a lost reply.
    pub async fn submit(
        &mut self,
        seen: Selection,
        change: Change,
    ) -> Result<IntentResult, String> {
        let intent = IntentInvocation {
            target: RESERVOIR_INSTANCE,
            session: seen.session,
            observed_epoch: seen.epoch,
            observed_revision: seen.revision,
            intent: LINK_INTENT.into(),
            payload: chirograph::wire::encode(&LinkV1 {
                schema: LINK_SCHEMA.into(),
                observed: seen.stamp,
                change,
            })
            .map_err(err)?,
        };
        match self
            .0
            .request_body(CarrierRequestBody::Intent(intent))
            .await
            .map_err(err)?
        {
            CarrierResponseBody::Intent(answer) => Ok(answer),
            _ => Err("link was not confirmed".into()),
        }
    }

    pub async fn close(self) -> Result<(), String> {
        self.0.close().await.map_err(err)
    }
}
