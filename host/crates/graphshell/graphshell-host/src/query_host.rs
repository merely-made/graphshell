use std::sync::Arc;
use std::time::Duration;

use chirograph::{
    ContentHash, EndpointDescriptor, IntentInvocation, IntentResult, MAX_QUERY_TEXT_BYTES,
    PreparedQueryResult, ProjectionRequest, ProjectionSnapshot, QueryRequest, QueryResponse,
    ResourceRequest, ResourceResponse,
};
use insigne::delegation::SignedDelegationCertificate;
use mere::dataset::{IndexedDataset, View};
use mere::query::{Answer, plain_text};
use notochord::{
    AdmittedPrincipal, LocalNetworkPolicy, NetworkId, ProfileRef, ServiceAccess, ServiceRule,
    TrustedRoot,
};
use ostiary::route::ResidentEndpointRoute;

use crate::admission::PROJECTION_SERVICE;
use crate::endpoint_catalog::{ResidentEndpoint, ResidentEndpointCatalog};
use crate::invitation::{InvitationTerms, QUERY_ACTION};
use crate::lifecycle::AdmittedEndpointContext;
use crate::projection_host::{ResidentProjectionHost, SelectedRoute};

pub const QUERY_ROUTE: &str = "mere-query";

const ONLY_QUERIES: &str = "this endpoint answers its one granted query";

const UNTYPED: &str =
    "an answer to a peer has no types, so it cannot be the graph of a CONSTRUCT or a DESCRIBE";

pub fn query_policy(
    terms: &InvitationTerms,
    network: NetworkId,
    owner_root: [u8; 32],
    accepted_profiles: Vec<ProfileRef>,
    max_sessions: Option<u32>,
) -> LocalNetworkPolicy {
    let mut policy = LocalNetworkPolicy::closed(network);
    policy.trusted_roots = vec![TrustedRoot {
        authority: owner_root,
        issuer: owner_root,
    }];
    policy.accepted_profiles = accepted_profiles;
    policy.services.insert(
        PROJECTION_SERVICE.to_string(),
        ServiceRule::new(
            ServiceAccess::MemberOnly,
            terms.domain,
            [QUERY_ACTION],
            false,
            max_sessions,
        ),
    );
    policy
}

pub fn query_host(
    policy: LocalNetworkPolicy,
    terms: InvitationTerms,
    dataset: Arc<IndexedDataset>,
    admits: impl Fn(&AdmittedPrincipal, &[SignedDelegationCertificate]) -> Result<(), String>
    + Send
    + Sync
    + 'static,
) -> Result<ResidentProjectionHost, String> {
    let mut catalog = ResidentEndpointCatalog::new();
    catalog
        .register_erased(QUERY_ROUTE, "Mere query", move |context| {
            QueryEndpoint::bind(Arc::clone(&dataset), &terms, context)
                .map(|endpoint| Box::new(endpoint) as Box<dyn ResidentEndpoint>)
        })
        .map_err(|error| error.to_string())?;
    let selector = Arc::new(
        move |principal: &AdmittedPrincipal, chain: &[SignedDelegationCertificate]| {
            admits(principal, chain)?;
            terms
                .granted_query(&principal.action)
                .ok_or("this grant names no query")?;
            Ok(SelectedRoute {
                route: ResidentEndpointRoute::new(QUERY_ROUTE, Duration::from_millis(100))
                    .map_err(|error| error.to_string())?,
                application: None,
            })
        },
    );
    Ok(ResidentProjectionHost::selecting(policy, catalog, selector))
}

pub struct QueryEndpoint {
    granted: ContentHash,
    dataset: Arc<IndexedDataset>,
    result: Option<PreparedQueryResult>,
}

impl QueryEndpoint {
    pub fn bind(
        dataset: Arc<IndexedDataset>,
        terms: &InvitationTerms,
        context: &AdmittedEndpointContext,
    ) -> Result<Self, String> {
        let (_, granted) = context
            .action()
            .and_then(|action| terms.granted_query(action))
            .ok_or("this session was not granted a query")?;
        Ok(Self {
            granted,
            dataset,
            result: None,
        })
    }
}

impl ResidentEndpoint for QueryEndpoint {
    fn requires_blocking(&self) -> bool {
        true
    }

    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Mere query".into(),
            projections: Vec::new(),
        }
    }

    fn snapshot(&mut self, _: ProjectionRequest) -> Result<ProjectionSnapshot, chirograph::CarrierFailure> {
        Err(ONLY_QUERIES.into())
    }

    fn resource(&mut self, _: ResourceRequest) -> Result<ResourceResponse, chirograph::CarrierFailure> {
        Err(ONLY_QUERIES.into())
    }

    fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, chirograph::CarrierFailure> {
        Err(ONLY_QUERIES.into())
    }

    fn query(&mut self, request: QueryRequest) -> Result<QueryResponse, chirograph::CarrierFailure> {
        if !request.text_within_bound() {
            return Err(format!("query text exceeds {MAX_QUERY_TEXT_BYTES} bytes").into());
        }
        if request.digest() != self.granted {
            return Err("query is not enabled by this invitation".into());
        }
        if self.result.is_none() {
            let answered =
                mere::query::sparql_on(&self.dataset, &request.query, View::Live, Default::default())
                    .map_err(String::from)?;
            if matches!(answered.answer, Answer::Graph(_)) {
                return Err(UNTYPED.into());
            }
            let (columns, rows) = answered.table(plain_text);
            self.result = Some(PreparedQueryResult::new(columns, rows));
        }
        self.result
            .as_ref()
            .expect("computed above")
            .page(&request)
            .map_err(|error| error.to_string().into())
    }
}

#[cfg(test)]
#[path = "query_host_tests.rs"]
mod tests;
