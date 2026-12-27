use insigne::delegation::SignedDelegationCertificate;
use notochord::{DenyReason, HandshakeError, HandshakeLimits, NetworkId, ProfileRef, SessionReply};
use personae::IdentityProvider;
use serde::{Deserialize, Serialize};
use webrtc_carrier::{DtlsFingerprint, InviteV1, LinkChallenge};

use crate::admission::PROJECTION_PROTOCOL;
use crate::webrtc_door::{
    DoorError, HostChallengeSignature, RedemptionRefusal, build_redemption_proof,
    verify_host_challenge,
};

#[allow(async_fn_in_trait)]
pub trait JoinFrames {
    async fn recv(&mut self) -> Result<Option<Vec<u8>>, String>;
    async fn send(&mut self, payload: &[u8]) -> Result<(), String>;
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(crate) enum ToHost {
    Open {
        invite: [u8; 16],
        client_nonce: [u8; 32],
    },
    Redeem {
        subject: [u8; 32],
        proof: Vec<u8>,
    },
    Resume {},
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(crate) enum ToPeer {
    Challenge {
        server_nonce: [u8; 32],
        signature: HostChallengeSignature,
    },
    Grant {
        delegation: SignedDelegationCertificate,
    },
    Refused { reason: String },
}

#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    #[error("join channel: {0}")]
    Channel(String),
    #[error("malformed join message: {0}")]
    Malformed(String),
    #[error("the join names an unknown invitation")]
    UnknownInvite,
    #[error("link challenge: {0}")]
    Challenge(#[from] webrtc_carrier::ChallengeError),
    #[error(transparent)]
    Door(#[from] DoorError),
    #[error("redemption refused: {0}")]
    Redemption(#[from] RedemptionRefusal),
    #[error("admission denied: {0:?}")]
    Denied(DenyReason),
    #[error("the host did not prove the invitation's key over this link")]
    HostUnverified,
    #[error("handshake: {0}")]
    Handshake(#[from] HandshakeError),
    #[error("no randomness for a join nonce: {0}")]
    Entropy(String),
}

#[derive(Debug)]
pub struct PeerJoin {
    pub session_id: [u8; 32],
    pub shared_link: [u8; 16],
    pub delegation: SignedDelegationCertificate,
}

#[allow(clippy::too_many_arguments)]
pub async fn peer_join<P: IdentityProvider, F: JoinFrames>(
    frames: &mut F,
    ephemeral: &P,
    invite: &InviteV1,
    channel_label: &str,
    client_fingerprint: DtlsFingerprint,
    server_fingerprint: DtlsFingerprint,
    limits: &HandshakeLimits,
) -> Result<PeerJoin, JoinError> {
    let challenge = open_and_verify(
        frames,
        invite,
        channel_label,
        client_fingerprint,
        server_fingerprint,
    )
    .await?;

    let subject = ephemeral.master_public_key().to_bytes();
    let proof = build_redemption_proof(invite.redemption_seed(), &challenge, &subject);
    send_json(
        frames,
        &ToHost::Redeem {
            subject,
            proof: proof.to_vec(),
        },
    )
    .await?;

    let delegation = match recv_json::<ToPeer, _>(frames).await? {
        ToPeer::Grant { delegation } => delegation,
        ToPeer::Refused { reason } => return Err(JoinError::Channel(reason)),
        other => return Err(unexpected_message("Grant", &other)),
    };

    hello_and_reply(frames, ephemeral, invite, &challenge, delegation, limits).await
}

#[allow(clippy::too_many_arguments)]
pub async fn peer_rejoin<P: IdentityProvider, F: JoinFrames>(
    frames: &mut F,
    ephemeral: &P,
    invite: &InviteV1,
    delegation: SignedDelegationCertificate,
    channel_label: &str,
    client_fingerprint: DtlsFingerprint,
    server_fingerprint: DtlsFingerprint,
    limits: &HandshakeLimits,
) -> Result<PeerJoin, JoinError> {
    let challenge = open_and_verify(
        frames,
        invite,
        channel_label,
        client_fingerprint,
        server_fingerprint,
    )
    .await?;
    send_json(frames, &ToHost::Resume {}).await?;
    hello_and_reply(frames, ephemeral, invite, &challenge, delegation, limits).await
}

async fn open_and_verify<F: JoinFrames>(
    frames: &mut F,
    invite: &InviteV1,
    channel_label: &str,
    client_fingerprint: DtlsFingerprint,
    server_fingerprint: DtlsFingerprint,
) -> Result<LinkChallenge, JoinError> {
    let mut client_nonce = [0u8; 32];
    fill_random(&mut client_nonce)?;
    send_json(
        frames,
        &ToHost::Open {
            invite: invite.rendezvous().to_bytes(),
            client_nonce,
        },
    )
    .await?;

    let (server_nonce, signature) = match recv_json::<ToPeer, _>(frames).await? {
        ToPeer::Challenge {
            server_nonce,
            signature,
        } => (server_nonce, signature),
        ToPeer::Refused { reason } => return Err(JoinError::Channel(reason)),
        other => return Err(unexpected_message("Challenge", &other)),
    };
    let challenge = LinkChallenge::new(
        PROJECTION_PROTOCOL,
        channel_label,
        invite.rendezvous(),
        client_nonce,
        server_nonce,
        client_fingerprint,
        server_fingerprint,
    )?;
    if !verify_host_challenge(invite.expected_host_key(), &challenge, &signature) {
        return Err(JoinError::HostUnverified);
    }
    Ok(challenge)
}

async fn hello_and_reply<P: IdentityProvider, F: JoinFrames>(
    frames: &mut F,
    ephemeral: &P,
    invite: &InviteV1,
    challenge: &LinkChallenge,
    delegation: SignedDelegationCertificate,
    limits: &HandshakeLimits,
) -> Result<PeerJoin, JoinError> {
    let shared_link = challenge.shared_link();
    let profile = ProfileRef {
        id: invite.profile_id().to_string(),
        revision: u32::try_from(invite.profile_revision())
            .map_err(|_| JoinError::Malformed("profile revision exceeds u32".into()))?,
    };
    let mut hello_nonce = [0u8; 32];
    fill_random(&mut hello_nonce)?;
    let action = notochord::RequestedAction {
        domain: invite.domain().to_string(),
        path: invite.path().to_string(),
        action: invite.action().to_string(),
    };
    let hello = crate::webrtc_door::open_webrtc_session_for(
        ephemeral,
        NetworkId(*invite.network()),
        profile,
        action,
        hello_nonce,
        shared_link,
        vec![delegation.clone()],
    )?;
    frames
        .send(&hello.encode(limits)?)
        .await
        .map_err(JoinError::Channel)?;

    let reply = recv_binary(frames, "a Notochord reply").await?;
    match SessionReply::decode(&reply, limits)? {
        SessionReply::Accept { session_id, .. } => Ok(PeerJoin {
            session_id,
            shared_link,
            delegation,
        }),
        SessionReply::Reject { reason } => Err(JoinError::Denied(reason)),
    }
}

pub(crate) async fn recv_json<T: for<'de> Deserialize<'de>, F: JoinFrames>(
    frames: &mut F,
) -> Result<T, JoinError> {
    let payload = recv_binary(frames, "a join message").await?;
    serde_json::from_slice(&payload)
        .map_err(|error| JoinError::Malformed(format!("undecodable join message: {error}")))
}

pub(crate) async fn recv_binary<F: JoinFrames>(
    frames: &mut F,
    expected: &str,
) -> Result<Vec<u8>, JoinError> {
    match frames.recv().await.map_err(JoinError::Channel)? {
        Some(payload) => Ok(payload),
        None => Err(JoinError::Channel(format!(
            "the channel closed while waiting for {expected}"
        ))),
    }
}

pub(crate) async fn send_json<T: Serialize, F: JoinFrames>(
    frames: &mut F,
    message: &T,
) -> Result<(), JoinError> {
    let payload = serde_json::to_vec(message)
        .map_err(|error| JoinError::Malformed(format!("unencodable join message: {error}")))?;
    frames.send(&payload).await.map_err(JoinError::Channel)
}

pub(crate) fn unexpected_message(expected: &str, actual: &impl std::fmt::Debug) -> JoinError {
    JoinError::Malformed(format!("expected {expected}, received {actual:?}"))
}

pub fn fill_random(buf: &mut [u8]) -> Result<(), JoinError> {
    getrandom::fill(buf).map_err(|error| JoinError::Entropy(error.to_string()))
}
