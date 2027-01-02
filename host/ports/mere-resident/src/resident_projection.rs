use std::sync::Arc;
use std::time::Duration;

use ostiary::route::ResidentEndpointRoute;
use graphshell_host::admission::{AMBIENT_ACTION, CONNECT_ACTION, GRAPHSHELL_DOMAIN};
use graphshell_host::carrier::ProjectionRefusal;
use graphshell_host::endpoint_catalog::ResidentEndpointCatalog;
use graphshell_host::projection_host::{
    ResidentProjectionError, ResidentProjectionHost, RouteSelector, SelectedRoute,
    ServedProjection, SharedCatalog,
};
use insigne::delegation::SignedDelegationCertificate;
use mere_overmap::wire::{REMOTE_AMBIENT_SERVICE, REMOTE_MERE_SERVICE, RemoteMereRequest};
use notochord::{
    AdmittedPrincipal, LocalNetworkPolicy, NetworkId, ProfileRef, ServiceAccess, ServiceRule,
    TrustedRoot,
};
use transport::Transport;

/// Card endpoints advertise the legacy ceiling. A request can narrow it,
/// never switch the encoding on its own (also applies to direct calls).
pub(crate) fn check_card_version(version: chirograph::ProtocolVersion) -> Result<(), &'static str> {
    if version.common(chirograph::ProtocolVersion::V1) == Some(version) {
        Ok(())
    } else {
        Err("unsupported resident card protocol version")
    }
}

pub const RESIDENT_PROJECTION_LABEL: &[u8] = b"resident-projection";

const REMOTE_NOTICE_POLL: Duration = Duration::from_millis(50);

pub fn dial_policy(
    network: NetworkId,
    roots: Vec<TrustedRoot>,
    accepted_profiles: Vec<ProfileRef>,
    max_sessions: Option<u32>,
) -> LocalNetworkPolicy {
    let mut policy = LocalNetworkPolicy::closed(network);
    policy.trusted_roots = roots;
    policy.accepted_profiles = accepted_profiles;
    policy.services.insert(
        REMOTE_MERE_SERVICE.to_string(),
        ServiceRule::new(
            ServiceAccess::MemberOnly,
            GRAPHSHELL_DOMAIN,
            [CONNECT_ACTION],
            false,
            max_sessions,
        ),
    );
    policy.services.insert(
        REMOTE_AMBIENT_SERVICE.to_string(),
        ServiceRule::new(
            ServiceAccess::MemberOnly,
            GRAPHSHELL_DOMAIN,
            [AMBIENT_ACTION],
            false,
            max_sessions,
        ),
    );
    policy
}

pub fn select_mere_route(
    principal: &AdmittedPrincipal,
    chain: &[SignedDelegationCertificate],
) -> Result<SelectedRoute, String> {
    let action = &principal.action;
    let request = RemoteMereRequest::parse(&action.domain, &action.path, &action.action)
        .ok_or("this host serves remote mere routes only")?;
    let leaf = chain
        .last()
        .ok_or("a remote mere route needs a delegation")?;
    if !request.named_by(&leaf.certificate.scope.path_prefix) {
        return Err(format!(
            "the delegation does not name {} for {}",
            request.application,
            request.route_id()
        ));
    }
    let route = ResidentEndpointRoute::new(request.route_id(), REMOTE_NOTICE_POLL)
        .map_err(|error| error.to_string())?;
    Ok(SelectedRoute {
        route,
        application: Some(request.application),
    })
}

pub async fn bind_dial_transport(
    keys: &dyn personae::DeviceKeyProvider,
    persona: personae::PersonaId,
    bind: transport::BindIps,
) -> Result<transport::IrohTransport, String> {
    let key = keys
        .device_carrier(persona, RESIDENT_PROJECTION_LABEL)
        .map_err(|error| error.to_string())?;
    transport::IrohTransport::builder_for(&key)
        .alpns(vec![graphshell_host::carrier::projection_alpn()])
        .bind_ips(bind)
        .bind()
        .await
        .map_err(|error| error.to_string())
}

pub struct ResidentDialHost {
    host: ResidentProjectionHost,
}

impl ResidentDialHost {
    pub fn new(policy: LocalNetworkPolicy) -> Self {
        let selector: RouteSelector = Arc::new(select_mere_route);
        Self {
            host: ResidentProjectionHost::selecting(
                policy,
                ResidentEndpointCatalog::new(),
                selector,
            ),
        }
    }

    pub fn catalog(&self) -> SharedCatalog {
        self.host.catalog()
    }

    pub fn live_sessions(&self) -> u32 {
        self.host.live_sessions()
    }

    pub async fn accept_one<T, N>(
        &mut self,
        transport: &T,
        now_ms: N,
    ) -> Result<Result<ServedProjection, ProjectionRefusal>, ResidentProjectionError>
    where
        T: Transport,
        N: Fn() -> u64 + Send + 'static,
    {
        self.host.accept_one(transport, now_ms).await
    }

    pub async fn serve<T, N>(mut self, transport: Arc<T>, now_ms: N) -> ResidentProjectionError
    where
        T: Transport,
        N: Fn() -> u64 + Clone + Send + 'static,
    {
        loop {
            match self.accept_one(transport.as_ref(), now_ms.clone()).await {
                Ok(Ok(served)) => {
                    tracing::info!(session = %served.session().0, "remote mere session admitted");
                },
                Ok(Err(refusal)) => {
                    tracing::info!(?refusal, "remote mere session refused");
                },
                Err(error) => return error,
            }
        }
    }
}

#[cfg(test)]
#[test]
fn the_wire_spells_graphshells_actions() {
    use mere_overmap::wire::{REMOTE_AMBIENT_ACTION, REMOTE_DOMAIN, REMOTE_MERE_ACTION};
    assert_eq!(REMOTE_DOMAIN, GRAPHSHELL_DOMAIN);
    assert_eq!(REMOTE_MERE_ACTION, CONNECT_ACTION);
    assert_eq!(REMOTE_AMBIENT_ACTION, AMBIENT_ACTION);
    assert!(REMOTE_MERE_SERVICE.starts_with(graphshell_host::admission::PROJECTION_SERVICE));
    assert!(REMOTE_AMBIENT_SERVICE.starts_with(graphshell_host::admission::PROJECTION_SERVICE));
}
