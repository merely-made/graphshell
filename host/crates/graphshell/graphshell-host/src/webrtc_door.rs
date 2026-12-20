use insigne::DerivedKeyAttestation;
use insigne::delegation::{
    CapabilityScope, DelegationCertificate, DelegationParent, SignedDelegationCertificate,
};
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
use notochord::{
    AdmittedPrincipal, DenyReason, LocalNetworkPolicy, RevocationLedger, SessionFacts,
};
use notochord::{
    HandshakeError, NetworkId, ProfileRef, RequestedAction, SessionHello, TrafficClass,
};
use personae::delegation::DelegationError;
use personae::delegation::Issue;
use personae::{Ed25519Keypair, Ed25519PublicKey, Ed25519Signature};
use personae::{IdentityError, IdentityProvider};
use serde::{Deserialize, Serialize};
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
use transport::{AcceptedSession, Alpn, IngressContext};
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
use webrtc_carrier::InviteId;
use webrtc_carrier::{
    InviteError, InviteV1, LinkChallenge, ReleaseRefV1, challenge_signature_bytes,
    redemption_signing_bytes,
};

use crate::admission::{PROJECTION_PROTOCOL, connect_action, open_session};
use notochord::ProofBinding;

pub const WEBRTC_HOST_SIGNING_SALT: &[u8] = b"mere.graphshell/webrtc-host-signing/v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteTerms {
    pub network: NetworkId,
    pub profile: ProfileRef,
    pub action: RequestedAction,
    pub expires_at_ms: u64,
    pub max_uses: u32,
    pub release: ReleaseRefV1,
}

impl InviteTerms {
    pub fn projection(
        network: NetworkId,
        profile: ProfileRef,
        expires_at_ms: u64,
        max_uses: u32,
        release: ReleaseRefV1,
    ) -> Self {
        Self {
            network,
            profile,
            action: connect_action(),
            expires_at_ms,
            max_uses,
            release,
        }
    }
}

#[derive(Debug)]
pub struct SignedInviteDescriptor {
    pub invite: InviteV1,
    pub signer: DerivedKeyAttestation,
    signature: Vec<u8>,
}

impl SignedInviteDescriptor {
    pub fn from_parts(invite: InviteV1, signer: DerivedKeyAttestation, signature: Vec<u8>) -> Self {
        Self {
            invite,
            signer,
            signature,
        }
    }

    pub fn verify(&self, expected_host_key: &[u8; 32]) -> bool {
        if self.invite.expected_host_key() != expected_host_key {
            return false;
        }
        verify_derived(
            &self.signer,
            expected_host_key,
            &self.signature,
            &self.invite.signing_bytes(),
        )
    }

    pub fn signature(&self) -> &[u8] {
        &self.signature
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedemptionState {
    verifier: Ed25519PublicKey,
    remaining_uses: u32,
    expires_at_ms: u64,
}

impl RedemptionState {
    pub fn new(verifier: Ed25519PublicKey, remaining_uses: u32, expires_at_ms: u64) -> Self {
        Self {
            verifier,
            remaining_uses,
            expires_at_ms,
        }
    }

    pub fn verifier(&self) -> Ed25519PublicKey {
        self.verifier
    }

    pub fn remaining_uses(&self) -> u32 {
        self.remaining_uses
    }

    pub fn expires_at_ms(&self) -> u64 {
        self.expires_at_ms
    }
}

#[derive(Debug)]
pub struct InviteIssue {
    pub descriptor: SignedInviteDescriptor,
    pub redemption: RedemptionState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostChallengeSignature {
    pub signer: DerivedKeyAttestation,
    signature: Vec<u8>,
}

impl HostChallengeSignature {
    pub fn signature(&self) -> &[u8] {
        &self.signature
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RedemptionRefusal {
    #[error("the invitation expired")]
    Expired,
    #[error("the invitation has no remaining uses")]
    Exhausted,
    #[error("the redemption proof did not verify")]
    BadProof,
}

#[derive(Debug, thiserror::Error)]
pub enum DoorError {
    #[error("invitation rejected: {0}")]
    Invite(#[from] InviteError),
    #[error("delegation rejected: {0}")]
    Delegation(#[from] DelegationError),
    #[error("identity provider could not produce the host signing key: {0}")]
    Identity(#[from] IdentityError),
    #[error("the invitation names another host key")]
    WrongHost,
    #[error("the invitation expired before the delegation was minted")]
    InviteExpired,
}

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub fn issue_invite<P: IdentityProvider>(
    provider: &P,
    terms: &InviteTerms,
) -> Result<InviteIssue, DoorError> {
    let mut rendezvous = [0u8; webrtc_carrier::INVITE_ID_BYTES];
    getrandom::fill(&mut rendezvous).expect("operating system random source");
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).expect("operating system random source");

    let host_key = provider.master_public_key().to_bytes();
    let verifier = Ed25519Keypair::from_seed(seed).public_key();

    let invite = InviteV1::new(
        InviteId::from_bytes(rendezvous),
        seed,
        host_key,
        terms.network.0,
        terms.profile.id.clone(),
        u64::from(terms.profile.revision),
        terms.action.domain.clone(),
        terms.action.path.clone(),
        terms.action.action.clone(),
        terms.expires_at_ms,
        terms.max_uses,
        terms.release,
    )?;

    let signer = provider.attest_derived_key(WEBRTC_HOST_SIGNING_SALT)?;
    let (_, signature) =
        provider.sign_derived(WEBRTC_HOST_SIGNING_SALT, &invite.signing_bytes())?;
    let signature = signature.to_vec();

    Ok(InviteIssue {
        descriptor: SignedInviteDescriptor {
            invite,
            signer,
            signature,
        },
        redemption: RedemptionState {
            verifier,
            remaining_uses: terms.max_uses,
            expires_at_ms: terms.expires_at_ms,
        },
    })
}

pub fn sign_challenge<P: IdentityProvider>(
    provider: &P,
    challenge: &LinkChallenge,
) -> Result<HostChallengeSignature, DoorError> {
    let signer = provider.attest_derived_key(WEBRTC_HOST_SIGNING_SALT)?;
    let (_, signature) = provider.sign_derived(
        WEBRTC_HOST_SIGNING_SALT,
        &challenge_signature_bytes(challenge),
    )?;
    let signature = signature.to_vec();
    Ok(HostChallengeSignature { signer, signature })
}

pub fn redeem(
    state: &mut RedemptionState,
    challenge: &LinkChallenge,
    subject: &[u8; 32],
    proof: &[u8; 64],
    now_ms: u64,
) -> Result<(), RedemptionRefusal> {
    if now_ms > state.expires_at_ms {
        return Err(RedemptionRefusal::Expired);
    }
    if state.remaining_uses == 0 {
        return Err(RedemptionRefusal::Exhausted);
    }
    let message = redemption_signing_bytes(challenge, subject);
    if !state
        .verifier
        .verify(&message, &Ed25519Signature::from_bytes(proof))
    {
        return Err(RedemptionRefusal::BadProof);
    }
    state.remaining_uses -= 1;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn mint_delegation<P: IdentityProvider>(
    provider: &P,
    root_authority: [u8; 32],
    subject: [u8; 32],
    invite: &InviteV1,
    now_ms: u64,
    ttl_ms: u64,
    nonce: [u8; 32],
) -> Result<SignedDelegationCertificate, DoorError> {
    let issuer = provider.master_public_key().to_bytes();
    if &issuer != invite.expected_host_key() {
        return Err(DoorError::WrongHost);
    }
    if now_ms > invite.expires_at_ms() {
        return Err(DoorError::InviteExpired);
    }
    let expires_at_ms = now_ms.saturating_add(ttl_ms).min(invite.expires_at_ms());

    Ok(SignedDelegationCertificate::issue(
        provider,
        DelegationCertificate::new(
            DelegationParent::Root(root_authority),
            issuer,
            subject,
            CapabilityScope {
                domain: invite.domain().to_string(),
                resource: invite.network().to_vec(),
                path_prefix: invite.path().to_string(),
                actions: [invite.action().to_string()].into_iter().collect(),
            },
            now_ms,
            now_ms,
            Some(expires_at_ms),
            0,
            nonce,
        ),
    )?)
}

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub fn webrtc_session_facts(shared_link: [u8; 16]) -> SessionFacts {
    AcceptedSession::new(
        (),
        Alpn::from_bytes(PROJECTION_PROTOCOL),
        None,
        IngressContext::webrtc(shared_link),
    )
    .session_facts()
}

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub fn admit_webrtc_session(
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    hello_bytes: &[u8],
    shared_link: [u8; 16],
    now_ms: u64,
    active_sessions: u32,
) -> (Vec<u8>, Result<AdmittedPrincipal, DenyReason>) {
    admit_webrtc_session_with(
        policy,
        ledger,
        hello_bytes,
        shared_link,
        now_ms,
        active_sessions,
        &crate::admission::serves_admitted,
    )
}

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub fn admit_webrtc_session_with(
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    hello_bytes: &[u8],
    shared_link: [u8; 16],
    now_ms: u64,
    active_sessions: u32,
    serves: crate::admission::ActionCheck<'_>,
) -> (Vec<u8>, Result<AdmittedPrincipal, DenyReason>) {
    crate::admission::admit_session_with(
        policy,
        ledger,
        hello_bytes,
        &webrtc_session_facts(shared_link),
        now_ms,
        active_sessions,
        serves,
    )
}

pub fn verify_host_challenge(
    expected_host_key: &[u8; 32],
    challenge: &LinkChallenge,
    signature: &HostChallengeSignature,
) -> bool {
    verify_derived(
        &signature.signer,
        expected_host_key,
        &signature.signature,
        &challenge_signature_bytes(challenge),
    )
}

pub fn build_redemption_proof(
    seed: &[u8; 32],
    challenge: &LinkChallenge,
    subject: &[u8; 32],
) -> [u8; 64] {
    Ed25519Keypair::from_seed(*seed)
        .sign(&redemption_signing_bytes(challenge, subject))
        .to_bytes()
}

pub fn link_binding(shared_link: [u8; 16]) -> ProofBinding {
    ProofBinding::initiator(PROJECTION_PROTOCOL.to_vec(), None, Some(shared_link))
}

pub fn open_webrtc_session<P: IdentityProvider>(
    ephemeral: &P,
    network: NetworkId,
    profile: ProfileRef,
    nonce: [u8; 32],
    shared_link: [u8; 16],
    delegations: Vec<SignedDelegationCertificate>,
) -> Result<SessionHello, HandshakeError> {
    open_session(
        ephemeral,
        network,
        profile,
        TrafficClass::Interactive,
        nonce,
        &link_binding(shared_link),
        delegations,
    )
}

pub fn open_webrtc_session_for<P: IdentityProvider>(
    ephemeral: &P,
    network: NetworkId,
    profile: ProfileRef,
    action: RequestedAction,
    nonce: [u8; 32],
    shared_link: [u8; 16],
    delegations: Vec<SignedDelegationCertificate>,
) -> Result<SessionHello, HandshakeError> {
    crate::admission::open_session_for(
        ephemeral,
        network,
        profile,
        action,
        TrafficClass::Interactive,
        nonce,
        &link_binding(shared_link),
        delegations,
    )
}

fn verify_derived(
    signer: &DerivedKeyAttestation,
    expected_master: &[u8; 32],
    signature: &[u8],
    message: &[u8],
) -> bool {
    let Ok(checked) = signer.check(WEBRTC_HOST_SIGNING_SALT) else {
        return false;
    };
    if checked.master() != expected_master {
        return false;
    }
    let Ok(derived) = Ed25519PublicKey::from_bytes(checked.derived()) else {
        return false;
    };
    let Ok(signature) = <[u8; 64]>::try_from(signature) else {
        return false;
    };
    derived.verify(message, &Ed25519Signature::from_bytes(&signature))
}

#[cfg(all(test, feature = "native", not(target_arch = "wasm32")))]
mod tests {

    use super::*;
    use crate::admission::{GRAPHSHELL_DOMAIN, PROJECTION_SERVICE};

    #[test]
    fn the_local_link_binding_is_transports_link_binding() {
        let link = [0x42; 16];
        assert_eq!(
            link_binding(link),
            transport::initiator_link_binding(&Alpn::from_bytes(PROJECTION_PROTOCOL), link),
        );
    }
    use crate::carrier::projection_policy;
    use insigne::delegation::{DelegationRevocation, SignedDelegationRevocation};
    use notochord::{ChainFault, SessionReply, TrustedRoot};
    use personae::InMemoryProvider;
    use webrtc_carrier::{
        DTLS_FINGERPRINT_BYTES, DtlsFingerprint, FingerprintRole, INVITE_FRAGMENT_PREFIX,
        MAX_INVITE_BYTES,
    };

    const NETWORK: NetworkId = NetworkId([3; 32]);
    const ROOT_AUTHORITY: [u8; 32] = [7; 32];
    const NOW_MS: u64 = 50;
    const TTL_MS: u64 = 30;
    const INVITE_EXPIRY_MS: u64 = 10_000;
    const HELLO_NONCE: [u8; 32] = [5; 32];
    const DELEGATION_NONCE: [u8; 32] = [4; 32];

    fn profile() -> ProfileRef {
        ProfileRef {
            id: "mere.base".into(),
            revision: 1,
        }
    }

    fn host() -> InMemoryProvider {
        InMemoryProvider::from_seed([1; 32])
    }

    fn policy() -> LocalNetworkPolicy {
        projection_policy(
            NETWORK,
            vec![TrustedRoot {
                authority: ROOT_AUTHORITY,
                issuer: host().master_public_key().to_bytes(),
            }],
            vec![profile()],
            None,
        )
    }

    fn release() -> ReleaseRefV1 {
        ReleaseRefV1 {
            manifest_blake3: [0x5a; 32],
            publisher_key_id: [0x6b; 32],
        }
    }

    fn terms(expires_at_ms: u64, max_uses: u32) -> InviteTerms {
        InviteTerms::projection(NETWORK, profile(), expires_at_ms, max_uses, release())
    }

    fn challenge(client_digest: u8, server_nonce: u8) -> LinkChallenge {
        LinkChallenge::new(
            PROJECTION_PROTOCOL,
            "mere-graphshell",
            InviteId::from_bytes([9; 16]),
            [0x11; 32],
            [server_nonce; 32],
            DtlsFingerprint::new(
                FingerprintRole::Client,
                [client_digest; DTLS_FINGERPRINT_BYTES],
            ),
            DtlsFingerprint::new(FingerprintRole::Server, [0xbb; DTLS_FINGERPRINT_BYTES]),
        )
        .expect("a well-formed link challenge")
    }

    struct Join {
        host: InMemoryProvider,
        browser: InMemoryProvider,
        subject: [u8; 32],
        descriptor: SignedInviteDescriptor,
        redemption: RedemptionState,
        challenge: LinkChallenge,
    }

    impl Join {
        fn new(max_uses: u32, invite_expiry_ms: u64) -> Self {
            let host = host();
            let issue =
                issue_invite(&host, &terms(invite_expiry_ms, max_uses)).expect("issue invite");
            let browser = InMemoryProvider::from_seed([2; 32]);
            let subject = browser.master_public_key().to_bytes();
            Self {
                host,
                browser,
                subject,
                descriptor: issue.descriptor,
                redemption: issue.redemption,
                challenge: challenge(0xaa, 0x22),
            }
        }

        fn host_key(&self) -> [u8; 32] {
            self.host.master_public_key().to_bytes()
        }

        fn proof(&self) -> [u8; 64] {
            build_redemption_proof(
                self.descriptor.invite.redemption_seed(),
                &self.challenge,
                &self.subject,
            )
        }

        fn redeem_at(&mut self, now_ms: u64) -> Result<(), RedemptionRefusal> {
            let proof = self.proof();
            redeem(
                &mut self.redemption,
                &self.challenge,
                &self.subject,
                &proof,
                now_ms,
            )
        }

        fn mint(&self, now_ms: u64, ttl_ms: u64) -> Result<SignedDelegationCertificate, DoorError> {
            mint_delegation(
                &self.host,
                ROOT_AUTHORITY,
                self.subject,
                &self.descriptor.invite,
                now_ms,
                ttl_ms,
                DELEGATION_NONCE,
            )
        }

        fn grant_for(&self, action: &str, expires_at_ms: u64) -> SignedDelegationCertificate {
            SignedDelegationCertificate::issue(
                &self.host,
                DelegationCertificate::new(
                    DelegationParent::Root(ROOT_AUTHORITY),
                    self.host_key(),
                    self.subject,
                    CapabilityScope {
                        domain: GRAPHSHELL_DOMAIN.into(),
                        resource: NETWORK.0.to_vec(),
                        path_prefix: PROJECTION_SERVICE.into(),
                        actions: [action.to_string()].into_iter().collect(),
                    },
                    NOW_MS,
                    NOW_MS,
                    Some(expires_at_ms),
                    0,
                    DELEGATION_NONCE,
                ),
            )
            .expect("issue the grant")
        }

        fn hello(&self, delegations: Vec<SignedDelegationCertificate>, link: [u8; 16]) -> Vec<u8> {
            open_webrtc_session(
                &self.browser,
                NETWORK,
                profile(),
                HELLO_NONCE,
                link,
                delegations,
            )
            .expect("issue hello")
            .encode(&policy().limits.clamped())
            .expect("encode hello")
        }
    }

    fn admitted_join() -> (Join, SignedDelegationCertificate) {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);

        let signed = sign_challenge(&join.host, &join.challenge).expect("host signs");
        assert!(verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &signed
        ));
        join.redeem_at(NOW_MS).expect("the first redemption");
        let minted = join.mint(NOW_MS, TTL_MS).expect("mint");
        (join, minted)
    }

    #[test]
    fn a_valid_invite_admits_the_browser_subject_for_exactly_connect() {
        let (join, minted) = admitted_join();
        assert!(
            join.descriptor.verify(&join.host_key()),
            "the descriptor the browser read must verify against the key it named"
        );

        let hello = join.hello(vec![minted], join.challenge.shared_link());
        let (reply, outcome) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            join.challenge.shared_link(),
            NOW_MS,
            0,
        );

        let principal = outcome.expect("a valid invite opens a projection session");
        assert_eq!(
            principal.subject, join.subject,
            "the admitted principal is the subject the browser generated locally"
        );
        assert_eq!(principal.action, connect_action());
        assert!(
            SessionReply::decode(&reply, &policy().limits.clamped())
                .expect("a well-formed reply")
                .is_accept()
        );
    }

    #[test]
    fn the_host_retains_a_verifier_rather_than_the_redemption_seed() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        assert_eq!(
            join.redemption.verifier(),
            Ed25519Keypair::from_seed(*join.descriptor.invite.redemption_seed()).public_key(),
            "the retained verifier is the seed's public half and nothing more"
        );
        assert_eq!(join.redemption.remaining_uses(), 1);
        assert_eq!(join.redemption.expires_at_ms(), INVITE_EXPIRY_MS);
    }

    #[test]
    fn the_three_signing_domains_do_not_overlap() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let challenge_bytes = challenge_signature_bytes(&join.challenge);
        let proof_bytes = redemption_signing_bytes(&join.challenge, &join.subject);
        assert_ne!(challenge_bytes, proof_bytes);
        assert_ne!(challenge_bytes, join.descriptor.invite.signing_bytes());
        assert_ne!(
            challenge_bytes,
            join.challenge.encode(),
            "a host signature must not double as a signature over the bare transcript"
        );
    }

    #[test]
    fn a_one_use_invite_refuses_its_second_redemption() {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);
        join.redeem_at(NOW_MS).expect("the first redemption");
        assert_eq!(join.redemption.remaining_uses(), 0);

        assert_eq!(
            join.redeem_at(NOW_MS),
            Err(RedemptionRefusal::Exhausted),
            "the ceiling is a ceiling, not a rate"
        );

        let second = challenge(0xaa, 0x33);
        let hello = join.hello(Vec::new(), second.shared_link());
        let (_, outcome) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            second.shared_link(),
            NOW_MS,
            0,
        );
        assert_eq!(
            outcome.unwrap_err(),
            DenyReason::Delegation(ChainFault::Empty)
        );
    }

    #[test]
    fn a_refused_redemption_costs_the_invitation_nothing() {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);
        let wrong = [0u8; 64];
        assert_eq!(
            redeem(
                &mut join.redemption,
                &join.challenge,
                &join.subject,
                &wrong,
                NOW_MS
            ),
            Err(RedemptionRefusal::BadProof)
        );
        assert_eq!(
            join.redemption.remaining_uses(),
            1,
            "a wrong proof must not spend someone else's invitation"
        );
        join.redeem_at(NOW_MS)
            .expect("the real holder still redeems");
    }

    #[test]
    fn a_proof_bound_to_another_subject_does_not_redeem() {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);
        let other = InMemoryProvider::from_seed([12; 32])
            .master_public_key()
            .to_bytes();
        let proof = build_redemption_proof(
            join.descriptor.invite.redemption_seed(),
            &join.challenge,
            &other,
        );
        assert_eq!(
            redeem(
                &mut join.redemption,
                &join.challenge,
                &join.subject,
                &proof,
                NOW_MS
            ),
            Err(RedemptionRefusal::BadProof)
        );
    }

    #[test]
    fn a_proof_from_another_connection_does_not_redeem() {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);
        let elsewhere = challenge(0xaa, 0x55);
        let proof = build_redemption_proof(
            join.descriptor.invite.redemption_seed(),
            &elsewhere,
            &join.subject,
        );
        assert_eq!(
            redeem(
                &mut join.redemption,
                &join.challenge,
                &join.subject,
                &proof,
                NOW_MS
            ),
            Err(RedemptionRefusal::BadProof)
        );
    }

    #[test]
    fn a_scope_that_does_not_cover_the_requested_action_is_not_covered() {
        let (join, _) = admitted_join();
        let hello = join.hello(
            vec![join.grant_for("administer", NOW_MS + TTL_MS)],
            join.challenge.shared_link(),
        );
        let (_, outcome) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            join.challenge.shared_link(),
            NOW_MS,
            0,
        );
        assert_eq!(outcome.unwrap_err(), DenyReason::ActionNotCovered);
    }

    #[test]
    fn an_action_this_door_does_not_serve_is_not_offered() {
        let (join, _) = admitted_join();
        let mut permissive = policy();
        permissive
            .services
            .get_mut(PROJECTION_SERVICE)
            .expect("the projection rule")
            .actions
            .insert("administer".to_string());

        let link = join.challenge.shared_link();
        let hello = SessionHello::issue(
            &join.browser,
            NETWORK,
            profile(),
            RequestedAction {
                domain: GRAPHSHELL_DOMAIN.into(),
                path: PROJECTION_SERVICE.into(),
                action: "administer".into(),
            },
            TrafficClass::Interactive,
            HELLO_NONCE,
            &link_binding(link),
            vec![join.grant_for("administer", NOW_MS + TTL_MS)],
        )
        .expect("issue an administer hello")
        .encode(&permissive.limits.clamped())
        .expect("encode hello");

        let (reply, outcome) = admit_webrtc_session(
            &permissive,
            &RevocationLedger::new(),
            &hello,
            link,
            NOW_MS,
            0,
        );
        assert_eq!(
            SessionReply::decode(&reply, &permissive.limits.clamped())
                .expect("a well-formed reply"),
            SessionReply::Reject {
                reason: DenyReason::ActionNotOffered
            },
            "the peer is refused in the reply, not accepted and then closed on"
        );
        assert_eq!(outcome.unwrap_err(), DenyReason::ActionNotOffered);
    }

    #[test]
    fn the_minted_scope_is_the_invitation_and_nothing_wider() {
        let (join, minted) = admitted_join();
        let scope = &minted.certificate.scope;
        assert_eq!(scope.domain, join.descriptor.invite.domain());
        assert_eq!(scope.path_prefix, join.descriptor.invite.path());
        assert_eq!(
            scope.actions,
            [join.descriptor.invite.action().to_string()]
                .into_iter()
                .collect()
        );
        assert_eq!(scope.resource, join.descriptor.invite.network().to_vec());
        assert_eq!(
            minted.certificate.remaining_delegation_depth, 0,
            "a redeemed browser cannot pass its grant on"
        );
        assert_eq!(minted.certificate.subject, join.subject);
        assert_eq!(minted.certificate.issuer, join.host_key());
    }

    #[test]
    fn a_delegation_whose_ttl_has_passed_is_refused_as_expired() {
        let (join, minted) = admitted_join();
        let hello = join.hello(vec![minted], join.challenge.shared_link());
        let (_, outcome) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            join.challenge.shared_link(),
            NOW_MS + TTL_MS + 1,
            0,
        );
        assert_eq!(
            outcome.unwrap_err(),
            DenyReason::Delegation(ChainFault::Expired)
        );
    }

    #[test]
    fn an_expired_invitation_refuses_at_redemption() {
        let mut join = Join::new(1, INVITE_EXPIRY_MS);
        assert_eq!(
            join.redeem_at(INVITE_EXPIRY_MS + 1),
            Err(RedemptionRefusal::Expired)
        );
        assert_eq!(
            join.redemption.remaining_uses(),
            1,
            "an expired invitation is refused, not consumed"
        );
        assert!(matches!(
            join.mint(INVITE_EXPIRY_MS + 1, TTL_MS),
            Err(DoorError::InviteExpired)
        ));
    }

    #[test]
    fn a_session_grant_never_outlives_the_invitation_that_bought_it() {
        let (join, _) = admitted_join();
        let generous = join
            .mint(NOW_MS, INVITE_EXPIRY_MS * 4)
            .expect("mint with a ttl past the invitation");
        assert_eq!(
            generous.certificate.expires_at_ms,
            Some(INVITE_EXPIRY_MS),
            "the tighter of the host's ttl and the owner's invite expiry wins"
        );
    }

    #[test]
    fn a_revoked_delegation_is_refused() {
        let (join, minted) = admitted_join();
        let revocation = SignedDelegationRevocation::issue(
            &join.host,
            DelegationRevocation::new(
                minted.certificate.id(),
                join.host_key(),
                minted.certificate.scope.clone(),
                NOW_MS,
                [0x1d; 32],
            ),
        )
        .expect("issue the revocation");

        let mut ledger = RevocationLedger::new();
        ledger.fold(revocation.check().expect("the statement must check"));

        let hello = join.hello(vec![minted], join.challenge.shared_link());
        let (_, outcome) = admit_webrtc_session(
            &policy(),
            &ledger,
            &hello,
            join.challenge.shared_link(),
            NOW_MS,
            0,
        );
        assert_eq!(
            outcome.unwrap_err(),
            DenyReason::Delegation(ChainFault::Revoked)
        );
    }

    #[test]
    fn a_challenge_signature_does_not_verify_under_another_host_key() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let signed = sign_challenge(&join.host, &join.challenge).expect("host signs");
        assert!(verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &signed
        ));

        let impostor = InMemoryProvider::from_seed([99; 32]);
        assert!(
            !verify_host_challenge(
                &impostor.master_public_key().to_bytes(),
                &join.challenge,
                &signed
            ),
            "a browser that expected another host must not accept this channel"
        );

        let relay_signed = sign_challenge(&impostor, &join.challenge).expect("impostor signs");
        assert!(!verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &relay_signed
        ));
    }

    #[test]
    fn a_tampered_challenge_signature_does_not_verify() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let mut signed = sign_challenge(&join.host, &join.challenge).expect("host signs");
        signed.signature[0] ^= 1;
        assert!(!verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &signed
        ));

        let elsewhere = challenge(0xaa, 0x44);
        let for_elsewhere = sign_challenge(&join.host, &elsewhere).expect("host signs");
        assert!(!verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &for_elsewhere
        ));
    }

    #[test]
    fn a_tampered_derived_key_attestation_does_not_verify() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let impostor = InMemoryProvider::from_seed([99; 32]);
        let mut signed = sign_challenge(&join.host, &join.challenge).expect("host signs");
        signed.signer = impostor
            .attest_derived_key(WEBRTC_HOST_SIGNING_SALT)
            .expect("attest");
        assert!(!verify_host_challenge(
            &join.host_key(),
            &join.challenge,
            &signed
        ));
        assert!(!verify_host_challenge(
            &impostor.master_public_key().to_bytes(),
            &join.challenge,
            &signed
        ));
    }

    #[test]
    fn an_invite_descriptor_does_not_verify_under_another_host_key() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        assert!(join.descriptor.verify(&join.host_key()));
        assert!(
            !join.descriptor.verify(
                &InMemoryProvider::from_seed([99; 32])
                    .master_public_key()
                    .to_bytes()
            )
        );
    }

    #[test]
    fn a_minted_delegation_must_come_from_the_host_the_invite_names() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let impostor = InMemoryProvider::from_seed([99; 32]);
        assert!(matches!(
            mint_delegation(
                &impostor,
                ROOT_AUTHORITY,
                join.subject,
                &join.descriptor.invite,
                NOW_MS,
                TTL_MS,
                DELEGATION_NONCE,
            ),
            Err(DoorError::WrongHost)
        ));
    }

    #[test]
    fn a_substituted_fingerprint_invalidates_the_session_proof() {
        let first = challenge(0xaa, 0x22);
        let second = challenge(0xac, 0x22);
        assert_ne!(
            first.shared_link(),
            second.shared_link(),
            "one substituted fingerprint must move the link, or nothing below tests anything"
        );

        let (join, minted) = admitted_join();
        let hello = join.hello(vec![minted], first.shared_link());
        let (_, outcome) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            second.shared_link(),
            NOW_MS,
            0,
        );
        assert_eq!(outcome.unwrap_err(), DenyReason::SessionProofInvalid);
    }

    #[test]
    fn an_oversized_invite_is_refused_before_it_is_parsed() {
        let too_long = vec![0u8; MAX_INVITE_BYTES + 1];
        assert!(matches!(
            InviteV1::decode(&too_long),
            Err(InviteError::Oversize {
                got,
                max,
            }) if got == MAX_INVITE_BYTES + 1 && max == MAX_INVITE_BYTES
        ));

        let body = "A".repeat(MAX_INVITE_BYTES * 4);
        let fragment = format!("{INVITE_FRAGMENT_PREFIX}{body}");
        assert!(matches!(
            InviteV1::parse_fragment(&fragment),
            Err(InviteError::Oversize { .. })
        ));
    }

    #[test]
    fn a_captured_hello_cannot_cross_webrtc_connections() {
        let (join, minted) = admitted_join();
        let reconnect = challenge(0xaa, 0x77);
        assert_ne!(join.challenge.shared_link(), reconnect.shared_link());

        let hello = join.hello(vec![minted], join.challenge.shared_link());
        let (_, first) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            join.challenge.shared_link(),
            NOW_MS,
            0,
        );
        assert!(first.is_ok(), "the hello is valid on its own connection");

        let (_, replayed) = admit_webrtc_session(
            &policy(),
            &RevocationLedger::new(),
            &hello,
            reconnect.shared_link(),
            NOW_MS,
            0,
        );
        assert_eq!(replayed.unwrap_err(), DenyReason::SessionProofInvalid);
    }

    #[test]
    fn a_refused_session_yields_a_refusal_reply_and_no_principal() {
        let stranger = InMemoryProvider::from_seed([13; 32]);
        let link = challenge(0xaa, 0x22).shared_link();
        let hello =
            open_webrtc_session(&stranger, NETWORK, profile(), HELLO_NONCE, link, Vec::new())
                .expect("issue hello")
                .encode(&policy().limits.clamped())
                .expect("encode hello");

        let (reply, outcome) =
            admit_webrtc_session(&policy(), &RevocationLedger::new(), &hello, link, NOW_MS, 0);
        assert_eq!(
            outcome.unwrap_err(),
            DenyReason::Delegation(ChainFault::Empty)
        );

        assert!(!reply.is_empty(), "a refusal is still written");
        let decoded = SessionReply::decode(&reply, &policy().limits.clamped())
            .expect("a well-formed refusal");
        assert!(!decoded.is_accept());
        assert!(matches!(
            decoded,
            SessionReply::Reject {
                reason: DenyReason::Delegation(ChainFault::Empty)
            }
        ));
    }

    #[test]
    fn an_altered_release_reference_breaks_the_invite_signature() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let original = &join.descriptor.invite;
        let altered = InviteV1::new(
            original.rendezvous(),
            *original.redemption_seed(),
            *original.expected_host_key(),
            *original.network(),
            original.profile_id(),
            original.profile_revision(),
            original.domain(),
            original.path(),
            original.action(),
            original.expires_at_ms(),
            original.max_uses(),
            ReleaseRefV1 {
                manifest_blake3: [0xff; 32],
                publisher_key_id: release().publisher_key_id,
            },
        )
        .expect("the altered invite is still well-formed");
        assert_ne!(altered.signing_bytes(), original.signing_bytes());

        let forged = SignedInviteDescriptor::from_parts(
            altered,
            join.descriptor.signer.clone(),
            join.descriptor.signature().to_vec(),
        );
        assert!(
            !forged.verify(&join.host_key()),
            "a rewritten release reference must not verify"
        );
    }

    #[test]
    fn a_rewritten_expected_host_key_does_not_verify() {
        let join = Join::new(1, INVITE_EXPIRY_MS);
        let impostor = InMemoryProvider::from_seed([99; 32]);
        let original = &join.descriptor.invite;
        let altered = InviteV1::new(
            original.rendezvous(),
            *original.redemption_seed(),
            impostor.master_public_key().to_bytes(),
            *original.network(),
            original.profile_id(),
            original.profile_revision(),
            original.domain(),
            original.path(),
            original.action(),
            original.expires_at_ms(),
            original.max_uses(),
            original.release(),
        )
        .expect("well-formed");

        let forged = SignedInviteDescriptor::from_parts(
            altered,
            join.descriptor.signer.clone(),
            join.descriptor.signature().to_vec(),
        );
        assert!(!forged.verify(&impostor.master_public_key().to_bytes()));
        assert!(!forged.verify(&join.host_key()));
    }

    #[test]
    fn webrtc_facts_authenticate_nobody_and_carry_the_link() {
        let link = challenge(0xaa, 0x22).shared_link();
        let facts = webrtc_session_facts(link);
        assert_eq!(facts.authenticated_initiator, None);
        assert_eq!(facts.ingress.shared_link, Some(link));
        assert_eq!(facts.ingress.local_interface, None);
        assert_eq!(facts.transport, notochord::CarrierKind::Other);
        assert_eq!(
            facts.proof_binding(),
            link_binding(link),
            "the responder's binding must be the one the browser signed against"
        );
    }
}
