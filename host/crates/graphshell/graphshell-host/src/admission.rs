use insigne::delegation::SignedDelegationCertificate;
use notochord::{
    AdmittedPrincipal, DenyReason, HandshakeError, LocalNetworkPolicy, NetworkId, ProfileRef,
    ProofBinding, RequestedAction, RevocationLedger, SessionDecision, SessionFacts, SessionHello,
    TrafficClass, admit, respond,
};
use personae::IdentityProvider;

pub const GRAPHSHELL_DOMAIN: &str = "mere.graphshell";

pub const PROJECTION_SERVICE: &str = "/services/projection";

pub const CONNECT_ACTION: &str = "connect";

pub const AMBIENT_ACTION: &str = "ambient";

pub const PROJECTION_PROTOCOL: &[u8] = b"mere/graphshell/v1";

pub fn connect_action() -> RequestedAction {
    RequestedAction {
        domain: GRAPHSHELL_DOMAIN.to_string(),
        path: PROJECTION_SERVICE.to_string(),
        action: CONNECT_ACTION.to_string(),
    }
}

pub fn open_session<P: IdentityProvider>(
    identity: &P,
    network: NetworkId,
    profile: ProfileRef,
    class: TrafficClass,
    nonce: [u8; 32],
    binding: &ProofBinding,
    delegations: Vec<SignedDelegationCertificate>,
) -> Result<SessionHello, HandshakeError> {
    open_session_for(
        identity,
        network,
        profile,
        connect_action(),
        class,
        nonce,
        binding,
        delegations,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn open_session_for<P: IdentityProvider>(
    identity: &P,
    network: NetworkId,
    profile: ProfileRef,
    action: RequestedAction,
    class: TrafficClass,
    nonce: [u8; 32],
    binding: &ProofBinding,
    delegations: Vec<SignedDelegationCertificate>,
) -> Result<SessionHello, HandshakeError> {
    SessionHello::issue(
        identity,
        network,
        profile,
        action,
        class,
        nonce,
        binding,
        delegations,
    )
}

pub fn open_network_bound_session<P: IdentityProvider>(
    identity: &P,
    network: NetworkId,
    profile: ProfileRef,
    class: TrafficClass,
    nonce: [u8; 32],
    binding: &ProofBinding,
    delegations: Vec<SignedDelegationCertificate>,
) -> Result<SessionHello, HandshakeError> {
    SessionHello::issue_network_bound(
        identity,
        network,
        profile,
        connect_action(),
        class,
        nonce,
        binding,
        delegations,
    )
}

pub fn serves_action(principal: &AdmittedPrincipal) -> bool {
    principal.action == connect_action()
}

pub type ActionCheck<'a> =
    &'a (dyn Fn(&AdmittedPrincipal, &[SignedDelegationCertificate]) -> bool + Send + Sync);

pub(crate) fn serves_admitted(
    principal: &AdmittedPrincipal,
    _chain: &[SignedDelegationCertificate],
) -> bool {
    serves_action(principal)
}

pub fn admit_session(
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    hello_bytes: &[u8],
    facts: &SessionFacts,
    now_ms: u64,
    active_sessions: u32,
) -> (Vec<u8>, Result<AdmittedPrincipal, DenyReason>) {
    admit_session_with(
        policy,
        ledger,
        hello_bytes,
        facts,
        now_ms,
        active_sessions,
        &serves_admitted,
    )
}

pub fn admit_session_with(
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    hello_bytes: &[u8],
    facts: &SessionFacts,
    now_ms: u64,
    active_sessions: u32,
    serves: ActionCheck<'_>,
) -> (Vec<u8>, Result<AdmittedPrincipal, DenyReason>) {
    let (reply, outcome) = admit(policy, ledger, hello_bytes, facts, now_ms, active_sessions);
    let principal = match outcome {
        Ok(principal) => principal,
        Err(reason) => return (reply, Err(reason)),
    };
    let chain = SessionHello::decode(hello_bytes, &policy.limits.clamped())
        .map(|hello| hello.claims().delegations);
    if chain.is_ok_and(|chain| serves(&principal, &chain)) {
        return (reply, Ok(principal));
    }
    unserved_refusal(policy, ledger, hello_bytes, facts, now_ms, active_sessions)
}

pub(crate) fn unserved_refusal(
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    hello_bytes: &[u8],
    facts: &SessionFacts,
    now_ms: u64,
    active_sessions: u32,
) -> (Vec<u8>, Result<AdmittedPrincipal, DenyReason>) {
    let mut offers_nothing = policy.clone();
    for rule in offers_nothing.services.values_mut() {
        rule.actions.clear();
    }
    let (reply, decision) = respond(
        &offers_nothing,
        ledger,
        hello_bytes,
        facts,
        now_ms,
        active_sessions,
    );
    match decision {
        SessionDecision::Deny { reason } => (reply, Err(reason)),
        SessionDecision::Accept { .. } => {
            unreachable!("a policy that offers no action admits none")
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insigne::delegation::{
        CapabilityScope, DelegationCertificate, DelegationParent, SignedDelegationCertificate,
    };
    use notochord::{CarrierKind, ServiceAccess, ServiceRule, SessionReply, TrustedRoot};
    use personae::InMemoryProvider;
    use personae::delegation::Issue;
    use std::collections::BTreeMap;

    const NETWORK: NetworkId = NetworkId([3; 32]);
    const ROOT_AUTHORITY: [u8; 32] = [7; 32];
    const NOW_MS: u64 = 50;

    fn owner() -> InMemoryProvider {
        InMemoryProvider::from_seed([1; 32])
    }

    fn viewer() -> InMemoryProvider {
        InMemoryProvider::from_seed([4; 32])
    }

    fn stranger() -> InMemoryProvider {
        InMemoryProvider::from_seed([11; 32])
    }

    fn profile_ref() -> ProfileRef {
        ProfileRef {
            id: "mere.base".into(),
            revision: 1,
        }
    }

    fn projection_grant(
        subject: [u8; 32],
        path: &str,
        domain: &str,
    ) -> SignedDelegationCertificate {
        grant_for(subject, path, domain, CONNECT_ACTION)
    }

    fn grant_for(
        subject: [u8; 32],
        path: &str,
        domain: &str,
        action: &str,
    ) -> SignedDelegationCertificate {
        SignedDelegationCertificate::issue(
            &owner(),
            DelegationCertificate::new(
                DelegationParent::Root(ROOT_AUTHORITY),
                owner().master_public_key().to_bytes(),
                subject,
                CapabilityScope {
                    domain: domain.into(),
                    resource: NETWORK.0.to_vec(),
                    path_prefix: path.into(),
                    actions: [action.to_string()].into_iter().collect(),
                },
                5,
                10,
                Some(100),
                1,
                [1; 32],
            ),
        )
        .expect("issue certificate")
    }

    fn policy() -> LocalNetworkPolicy {
        let mut policy = LocalNetworkPolicy::closed(NETWORK);
        policy.accepted_profiles = vec![profile_ref()];
        policy.trusted_roots = vec![TrustedRoot {
            authority: ROOT_AUTHORITY,
            issuer: owner().master_public_key().to_bytes(),
        }];
        policy.services = BTreeMap::from([(
            PROJECTION_SERVICE.to_string(),
            ServiceRule::new(
                ServiceAccess::MemberOnly,
                GRAPHSHELL_DOMAIN,
                [CONNECT_ACTION],
                false,
                None,
            ),
        )]);
        policy
    }

    fn binding() -> ProofBinding {
        ProofBinding::initiator(PROJECTION_PROTOCOL, None, None)
    }

    fn facts() -> SessionFacts {
        SessionFacts::new(PROJECTION_PROTOCOL, CarrierKind::Iroh)
    }

    fn hello_from<P: IdentityProvider>(
        identity: &P,
        binding: &ProofBinding,
        delegations: Vec<SignedDelegationCertificate>,
    ) -> Vec<u8> {
        open_session(
            identity,
            NETWORK,
            profile_ref(),
            TrafficClass::Interactive,
            [5; 32],
            binding,
            delegations,
        )
        .expect("issue hello")
        .encode(&LocalNetworkPolicy::closed(NETWORK).limits.clamped())
        .expect("encode hello")
    }

    #[test]
    fn a_granted_viewer_is_admitted_and_named() {
        let viewer = viewer();
        let subject = viewer.master_public_key().to_bytes();
        let hello = hello_from(
            &viewer,
            &binding(),
            vec![projection_grant(
                subject,
                PROJECTION_SERVICE,
                GRAPHSHELL_DOMAIN,
            )],
        );

        let (reply, outcome) = admit_session(
            &policy(),
            &RevocationLedger::default(),
            &hello,
            &facts(),
            NOW_MS,
            0,
        );
        assert!(
            SessionReply::decode(&reply, &policy().limits.clamped())
                .expect("a well-formed reply")
                .is_accept()
        );
        let principal = outcome.expect("a granted viewer opens a projection session");
        assert_eq!(
            principal.subject, subject,
            "the admitted principal is the peer, established by the handshake"
        );
        assert_eq!(principal.action, connect_action());
    }

    #[test]
    fn an_ungranted_stranger_is_refused() {
        let hello = hello_from(&stranger(), &binding(), Vec::new());
        let (_, outcome) = admit_session(
            &policy(),
            &RevocationLedger::default(),
            &hello,
            &facts(),
            NOW_MS,
            0,
        );
        assert!(
            outcome.is_err(),
            "no chain, no session: MemberOnly means a delegation is required"
        );
    }

    #[test]
    fn a_grant_for_another_service_does_not_open_projections() {
        let viewer = viewer();
        let subject = viewer.master_public_key().to_bytes();
        let hello = hello_from(
            &viewer,
            &binding(),
            vec![projection_grant(subject, "/services/murm", "mere.network")],
        );
        let (_, outcome) = admit_session(
            &policy(),
            &RevocationLedger::default(),
            &hello,
            &facts(),
            NOW_MS,
            0,
        );
        assert!(
            outcome.is_err(),
            "a Murm grant is not a Graphshell grant, even for the same subject"
        );
    }

    #[test]
    fn an_action_the_owner_allows_but_this_host_does_not_serve_is_refused_in_the_reply() {
        const ADMINISTER: &str = "administer";
        let mut permissive = policy();
        permissive
            .services
            .get_mut(PROJECTION_SERVICE)
            .expect("the projection rule")
            .actions
            .insert(ADMINISTER.to_string());
        let viewer = viewer();
        let subject = viewer.master_public_key().to_bytes();
        let mut requested = connect_action();
        requested.action = ADMINISTER.to_string();
        let hello = open_session_for(
            &viewer,
            NETWORK,
            profile_ref(),
            requested,
            TrafficClass::Interactive,
            [5; 32],
            &binding(),
            vec![grant_for(
                subject,
                PROJECTION_SERVICE,
                GRAPHSHELL_DOMAIN,
                ADMINISTER,
            )],
        )
        .expect("issue hello")
        .encode(&permissive.limits.clamped())
        .expect("encode hello");

        let (reply, outcome) = admit_session(
            &permissive,
            &RevocationLedger::default(),
            &hello,
            &facts(),
            NOW_MS,
            0,
        );
        assert_eq!(
            SessionReply::decode(&reply, &permissive.limits.clamped())
                .expect("a well-formed reply"),
            SessionReply::Reject {
                reason: DenyReason::ActionNotOffered
            },
            "the reply the peer reads is the refusal"
        );
        assert_eq!(
            outcome.unwrap_err(),
            DenyReason::ActionNotOffered,
            "and it agrees with the outcome the host acts on"
        );
    }

    #[test]
    fn a_captured_hello_does_not_open_a_different_connection() {
        let viewer = viewer();
        let subject = viewer.master_public_key().to_bytes();
        let hello = hello_from(
            &viewer,
            &binding(),
            vec![projection_grant(
                subject,
                PROJECTION_SERVICE,
                GRAPHSHELL_DOMAIN,
            )],
        );

        let elsewhere =
            SessionFacts::authenticated(PROJECTION_PROTOCOL, CarrierKind::Iroh, [42; 32]);
        let (_, outcome) = admit_session(
            &policy(),
            &RevocationLedger::default(),
            &hello,
            &elsewhere,
            NOW_MS,
            0,
        );
        assert!(
            outcome.is_err(),
            "a proof minted for one connection is worthless on another"
        );
    }
}
