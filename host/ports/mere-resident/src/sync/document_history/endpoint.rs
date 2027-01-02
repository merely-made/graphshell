use super::{PrivateHistory, err};
use chirograph::{
    CarrierFailure, ContentHash, EndpointDescriptor, IntentInvocation, IntentResult, PortableCardV1,
    ProjectionOffer, ProjectionRequest, ProjectionSnapshot, ResourceRequest, ResourceResponse,
};
use djinn::door::app_admission::AppRouteGrants;
use graphshell_host::endpoint_catalog::ResidentEndpoint;
use ostiary::{
    app_admission::{AppId, AppRouteId},
    route::ResidentEndpointRoute,
};
use pandect::document::history::{self, COMMAND, Command, LIST_SCHEMA, ROUTE, SESSION};
use std::{collections::BTreeMap, sync::Arc};

impl PrivateHistory {
    pub(crate) async fn register(
        self: &Arc<Self>,
        catalog: &crate::door::app_broker::AppEndpointCatalog,
        grants: AppRouteGrants,
    ) -> Result<(), String> {
        let route = ResidentEndpointRoute::new(ROUTE, std::time::Duration::from_millis(500))
            .map_err(err)?;
        let service = Arc::downgrade(self);
        let auth = grants.clone();
        catalog
            .update(|catalog| {
                catalog.register_erased(ROUTE, "Document history", move |context| {
                    if context.application() != Some("turnstone") {
                        return Err(
                            "this private history belongs to the admitted document application"
                                .into(),
                        );
                    }
                    let service = service.upgrade().ok_or("document history unavailable")?;
                    Ok(Box::new(Endpoint {
                        service,
                        grants: auth.clone(),
                        disclosed: BTreeMap::new(),
                    }))
                })
            })
            .await
            .map_err(err)?;
        grants.update(|allowed| allowed.serve(route));
        Ok(())
    }
}

struct Endpoint {
    service: Arc<PrivateHistory>,
    grants: AppRouteGrants,
    disclosed: BTreeMap<ContentHash, Vec<u8>>,
}

impl Endpoint {
    fn check(&self, session: &chirograph::ProjectionSession) -> Result<(), String> {
        if session.0 != SESSION {
            return Err("not the document history session".into());
        }
        self.grants
            .current()
            .permits(
                &AppId::new("turnstone"),
                &AppRouteId::new(ROUTE).map_err(err)?,
            )
            .map_err(err)?;
        self.service.lane.current()?;
        Ok(())
    }
}

impl ResidentEndpoint for Endpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Document history".into(),
            projections: vec![ProjectionOffer {
                label: "Document history".into(),
                request: crate::resident_status::request(SESSION),
            }],
        }
    }

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, CarrierFailure> {
        crate::resident_projection::check_card_version(request.version)?;
        self.check(&request.session)?;
        let listing = run(self.service.read())?;
        let mut card = PortableCardV1 {
            title: "Document history".into(),
            values: Vec::new(),
            badges: Vec::new(),
            media: Vec::new(),
        };
        let mut disclosed = BTreeMap::new();
        let info = history::pack(&(LIST_SCHEMA, listing.len() as u64))?;
        for bytes in std::iter::once(Ok(info)).chain(listing.iter().map(history::pack)) {
            let bytes = bytes?;
            let hash = ContentHash::of(&bytes);
            card.media.push(hash);
            disclosed.insert(hash, bytes);
        }
        let bytes = serde_json::to_vec(&card).map_err(err)?;
        let mut snapshot =
            crate::resident_status::card_snapshot(request, "Document history", &bytes);
        snapshot.cache_policy.purge_on_revocation = true;
        disclosed.insert(ContentHash::of(&bytes), bytes);
        self.disclosed = disclosed;
        Ok(snapshot)
    }

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, CarrierFailure> {
        self.check(&request.session)?;
        let bytes = match self.disclosed.get(&request.resource) {
            Some(bytes) => bytes.clone(),
            None if self.disclosed.is_empty() => {
                return Err("history resource was not disclosed".into());
            },
            None => run(self.service.body(*request.resource.as_bytes()))?,
        };
        Ok(ResourceResponse::new(request.session, bytes))
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, CarrierFailure> {
        self.check(&intent.session)?;
        if intent.intent != COMMAND
            || intent.target != sceno::InstanceId(0)
            || self.disclosed.is_empty()
        {
            return Err("the history action is not offered to this session".into());
        }
        let (schema, command): (String, Command) = history::unpack(&intent.payload)?;
        if schema != COMMAND {
            return Err("unsupported document history command".into());
        }
        match run(self.service.command(command)) {
            Ok(()) => Ok(IntentResult::Accepted),
            Err(reason) => Ok(IntentResult::Rejected { reason }),
        }
    }
}

fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(future))
}
