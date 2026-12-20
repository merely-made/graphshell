use personae::delegation::Issue;
use std::sync::Arc;

use insigne::delegation::{
    CapabilityScope, DelegationCertificate, DelegationParent, SignedDelegationCertificate,
};
use notochord::{
    AdmittedSession, LocalNetworkPolicy, NetworkId, ProfileRef, RevocationLedger, ServiceAccess,
    ServiceRule, TrustedRoot,
};
use personae::delegation::DelegationError;
use personae::{IdentityError, IdentityProvider, InMemoryProvider, RetainedKeys};
use tokio::io::DuplexStream;

use crate::door::browser_carrier::{BrowserSessionClient, admit_local_session};
use crate::door::browser_host::{BrowserHostError, now_ms};
use crate::door::device_broker::DeviceSurface;
use crate::door::identity_endpoint::IdentityEndpoint;
use crate::door::resident_identity::ResidentIdentity;
use djinn::door::link::LocalLink;
use graphshell_host::admission::{CONNECT_ACTION, GRAPHSHELL_DOMAIN, PROJECTION_SERVICE};
use graphshell_host::lifecycle::SessionAuthority;

const NETWORK_DOMAIN: &[u8] = b"mere.graphshell/local-browser-network/v1";
const ROOT_DOMAIN: &[u8] = b"mere.graphshell/local-browser-root/v1";
const PROFILE_ID: &str = "mere.base";

pub(crate) struct LocalSession {
    pub client: BrowserSessionClient,
    pub admitted: AdmittedSession<DuplexStream>,
    pub revocations: RevocationLedger,
}

pub trait DoorIdentity: Send + Sync {
    fn door_keys(&self) -> Result<Arc<RetainedKeys>, IdentityError>;
}

impl DoorIdentity for InMemoryProvider {
    fn door_keys(&self) -> Result<Arc<RetainedKeys>, IdentityError> {
        RetainedKeys::capture(self, &door_salts(self.master_public_key().to_bytes())).map(Arc::new)
    }
}

pub fn door_salts(subject: [u8; 32]) -> Vec<Vec<u8>> {
    let network = local_network(subject);
    vec![
        insigne::delegation::delegation_signing_salt(&local_scope(network)),
        notochord::network_session_signing_salt(&network),
    ]
}

pub(crate) async fn admit_local_client<D: DoorIdentity + ?Sized>(
    door: &D,
    link: &LocalLink,
    session_duration_ms: u64,
) -> Result<LocalSession, BrowserHostError> {
    let keys = door.door_keys().map_err(BrowserHostError::DoorKeys)?;
    let identity = keys.as_ref();
    let subject = identity.master_public_key().to_bytes();
    let network = local_network(subject);
    let root = local_root(subject);
    let grant = local_grant(
        identity,
        network,
        root,
        link.host_nonce,
        now_ms().saturating_add(session_duration_ms),
    )?;
    let profile = ProfileRef {
        id: PROFILE_ID.to_string(),
        revision: 1,
    };
    let mut policy = LocalNetworkPolicy::closed(network);
    policy.trusted_roots = vec![TrustedRoot {
        authority: root,
        issuer: subject,
    }];
    policy.accepted_profiles = vec![profile.clone()];
    policy.services.insert(
        PROJECTION_SERVICE.to_string(),
        ServiceRule::new(
            ServiceAccess::MemberOnly,
            GRAPHSHELL_DOMAIN,
            [CONNECT_ACTION],
            false,
            Some(1),
        ),
    );
    let revocations = RevocationLedger::new();
    let (client, admitted) = admit_local_session(
        identity,
        network,
        profile,
        vec![grant],
        link,
        &policy,
        &revocations,
        now_ms(),
    )
    .await?;
    Ok(LocalSession {
        client,
        admitted,
        revocations,
    })
}

pub(crate) fn identity_endpoint_for<A: ResidentIdentity + ?Sized>(
    personae: Arc<A>,
    authority: &SessionAuthority,
    surface: DeviceSurface,
) -> IdentityEndpoint<A> {
    let mut endpoint =
        IdentityEndpoint::for_admitted_with_cards(personae, authority, surface.cards);
    endpoint.with_decisions(surface.decisions);
    if let Some(reader) = surface.blob_reader.clone() {
        endpoint.with_reader(Box::new(move |resource| reader(resource)));
    }
    if !surface.released_blobs.is_empty() {
        let count = surface.released_blobs.len();
        match endpoint.release_transfer(surface.released_blobs) {
            Ok(()) => tracing::info!(blobs = count, "released transfer blobs to this client"),
            Err(error) => tracing::warn!(%error, "transfer blobs were not released"),
        }
    }
    endpoint
}

fn local_network(subject: [u8; 32]) -> NetworkId {
    let mut hasher = blake3::Hasher::new();
    hasher.update(NETWORK_DOMAIN);
    hasher.update(&subject);
    NetworkId(*hasher.finalize().as_bytes())
}

fn local_scope(network: NetworkId) -> CapabilityScope {
    CapabilityScope {
        domain: GRAPHSHELL_DOMAIN.to_string(),
        resource: network.0.to_vec(),
        path_prefix: PROJECTION_SERVICE.to_string(),
        actions: [CONNECT_ACTION.to_string()].into_iter().collect(),
    }
}

fn local_root(subject: [u8; 32]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(ROOT_DOMAIN);
    hasher.update(&subject);
    *hasher.finalize().as_bytes()
}

fn local_grant<P: IdentityProvider>(
    identity: &P,
    network: NetworkId,
    root: [u8; 32],
    nonce: [u8; 32],
    expires_at_ms: u64,
) -> Result<SignedDelegationCertificate, DelegationError> {
    let issued_at_ms = now_ms().saturating_sub(5_000);
    SignedDelegationCertificate::issue(
        identity,
        DelegationCertificate::new(
            DelegationParent::Root(root),
            identity.master_public_key().to_bytes(),
            identity.master_public_key().to_bytes(),
            local_scope(network),
            issued_at_ms,
            issued_at_ms,
            Some(expires_at_ms),
            1,
            nonce,
        ),
    )
}

#[cfg(test)]
mod tests {
    use crate::door::browser_carrier::BrowserMessage;
    use ostiary::wire::BrowserChallenge;

    #[test]
    fn two_labels_on_one_challenge_do_not_share_a_link() {
        let challenge = BrowserChallenge::fresh().expect("nonce");
        let connect = BrowserMessage::Connect {
            schema: "mere.graphshell/browser-connect/v1".to_string(),
            host_nonce: challenge.host_nonce.clone(),
            client_nonce: challenge.host_nonce.clone(),
        };
        let app = crate::door::browser_carrier::accept_local(
            "turnstone".to_string(),
            &challenge,
            connect.clone(),
        )
        .unwrap();
        let browser = crate::door::browser_carrier::accept_local(
            "chrome-extension://abc/".to_string(),
            &challenge,
            connect,
        )
        .unwrap();
        assert_ne!(app.shared_link, browser.shared_link);
    }
}
