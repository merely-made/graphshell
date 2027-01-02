//! Test the physical history, not just the catalog entry. The new home is
//! populated before opting into the mesh and reopened under the same IDs.
use super::*;
use crate::resident_mere::{fixture::context, mere_route_id};
use crate::resident_reservoir::common::{History, Reading};
use crate::sync::paired_devices::{Device, pair, wait};
use catchment::{HomeAccess, Replication};
use chirograph::{PortableCardV1, ResourceRequest};
use graphshell_endpoint::{PresentationSource, ProjectionCatalog, ProjectionSource};

#[path = "personal_meres_fleet.rs"]
mod fleet;

#[path = "domain_transfer_tests.rs"]
mod transfer;

const OWNED: &str = "chosen-music";

struct Side {
    resident: ResidentReservoir,
    routes: MereRoutes,
    catalog: AppEndpointCatalog,
}

impl Side {
    async fn start(root: &Path, device: &Device, sync: bool) -> Self {
        Self::with_domain(root, device, sync, OWNED).await
    }

    async fn with_domain(root: &Path, device: &Device, sync: bool, name: &str) -> Self {
        let resident = ResidentReservoir::open(root, device.keys.clone())
            .await
            .unwrap();
        let catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
        let grants = AppRouteGrants::new(AllowedAppRoutes::none());
        crate::applications::install(
            &grants,
            vec![crate::applications::grant_for(
                &AppId::new("woodshed"),
                &crate::resident_reservoir::mere_client_declaration(),
                None,
            )],
        );
        grants.update(|t| t.serve(ResidentReservoir::route()));
        let owner = DomainRegistration::new(
            name,
            AppId::new("woodshed"),
            "v1",
            Authority::graph(Arc::new(|_, graph| read(graph).map(drop))),
        )
        .with_causal_history();
        let mut routes = MereRoutes::new(root.into(), resident.persona(), catalog.clone(), grants)
            .with_registry(&DomainRegistry::new().register(owner).unwrap())
            .unwrap();
        if sync {
            routes = routes
                .with_domain_transport(Some(device.host.clone()), device.custody.clone())
                .with_domain_blobs(device.blobs.clone());
        }
        catalog
            .update(|c| resident.register(c, Some(routes.clone())))
            .await
            .unwrap();
        // Djinn registers the reservoir under the catalog lock, then
        // starts private routes after releasing it.
        routes.load_access(&resident).await.unwrap();
        for record in resident.meres().await.unwrap() {
            routes.serve(&record).await.unwrap();
        }
        Self {
            resident,
            routes,
            catalog,
        }
    }

    async fn client(&self, r: &MereRecord) -> Client {
        let route = mere_route_id(&r.route_key());
        let open = self
            .catalog
            .update(|c| c.open(&route, &context("woodshed")))
            .await
            .unwrap();
        DomainClient::over(open, r.domain.as_str(), "woodshed".into())
    }
    async fn facts(&self, r: &MereRecord) -> Reading {
        self.projection(r).await.2
    }
    async fn projection(
        &self,
        r: &MereRecord,
    ) -> (
        ResidentEndpointSession,
        chirograph::ProjectionSnapshot,
        Reading,
    ) {
        let mut endpoint = self
            .catalog
            .update(|c| c.open("reservoir", &context("woodshed")))
            .await
            .unwrap();
        let id = self
            .resident
            .homes()
            .await
            .unwrap()
            .into_iter()
            .find(|h| h.id.partition(r.persona, &r.domain) == r.id)
            .unwrap()
            .id;
        let request = endpoint
            .describe()
            .projections
            .into_iter()
            .find(|p| p.request.session.0.ends_with(&id.0.to_string()))
            .unwrap()
            .request;
        let mut refresh = true;
        let (view, bytes) = loop {
            let view = endpoint.snapshot(request.clone()).unwrap();
            let result = endpoint.resource(ResourceRequest {
                session: view.session.clone(),
                resource: view.presentation.offers.values().flatten().next().unwrap().resource,
            });
            match result {
                Ok(found) => break (view, found.bytes),
                Err(e) if refresh && e.message == crate::resident_reservoir::STALE_RESOURCE => {
                    refresh = false;
                }
                Err(e) => panic!("read the offered graph: {e}"),
            }
        };
        let card: PortableCardV1 = serde_json::from_slice(&bytes).unwrap();
        (
            endpoint,
            view,
            serde_json::from_str(&card.values[1].value).unwrap(),
        )
    }
    async fn close(self) {
        self.routes.close_domains().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn additional_home_carries_supported_history_after_opt_in_without_touching_the_default() {
    let tmp = tempfile::tempdir().unwrap();
    let identity = personae::InMemoryProvider::from_seed([0x62; 32]);
    let (a, b) = pair(&identity, tmp.path()).await;
    let left = tmp.path().join("left-home");
    let right = tmp.path().join("right-home");
    let first = Side::start(&left, &a, false).await;
    let home = first
        .resident
        .create_home("Charts".into(), HomeAccess::default())
        .await
        .unwrap();
    let record = first
        .resident
        .ensure_in(
            &first.routes,
            &AppId::new("woodshed"),
            home.id,
            DomainId::new(OWNED).unwrap(),
        )
        .await
        .unwrap();
    let input = [("session", "kept only by the domain owner")];
    let mut client = first.client(&record).await;
    change(&mut client, &input).await;
    drop(client);
    let seen = first.facts(&record).await;
    assert_eq!(seen.owners[0].history, History::Local);
    let reference = seen
        .facts
        .iter()
        .find(|f| f.reference.node == ResourceNode::for_term(&format!("{PREFIX}session")).id())
        .unwrap()
        .reference;
    assert!(!serde_json::to_string(&seen).unwrap().contains(input[0].1));
    first
        .resident
        .configure_home(&home, home.access.clone(), Replication::Personal)
        .await
        .unwrap();
    first.close().await;

    let far = Side::start(&right, &b, true).await;
    assert!(far.resident.meres().await.unwrap().is_empty());
    let near = Side::start(&left, &a, true).await;
    assert_eq!(near.routes.history_mode(&record).await, History::Personal);
    wait("the supported owner attaches independently", async || {
        far.routes.history_mode(&record).await == History::Personal
    })
    .await;
    let starter = far.routes.seed_starter(&record).await;
    let mut remote = far.client(&record).await;
    until(&mut remote, "opted-in record reaches its owner", |lines| {
        together(lines).unwrap() == Some(kept(&input))
    })
    .await;
    // Even a starter that sorts first must not displace the source session.
    let live = remote.lines().await.unwrap();
    assert_eq!(live.len(), 1);
    assert_ne!(live[0].id, starter);
    change(&mut remote, &[("other", "return edit")]).await;
    let after = remote.lines().await.unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, live[0].id);
    drop(remote);
    assert!(
        far.facts(&record)
            .await
            .facts
            .iter()
            .any(|f| f.reference == reference)
    );
    assert_eq!(far.resident.meres().await.unwrap(), vec![record]);
    near.close().await;
    far.close().await;
    a.stop().await;
    b.stop().await;
}
