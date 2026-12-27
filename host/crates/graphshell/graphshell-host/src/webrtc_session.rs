use notochord::{
    AdmittedPrincipal, AdmittedSession, LocalNetworkPolicy, RevocationLedger, SessionHello,
};
use personae::IdentityProvider;
use tokio::io::DuplexStream;
use tokio::task::JoinHandle;
use webrtc_carrier::native::{Carrier, CarrierControl, PumpEnd, stream_over_frames};
use webrtc_carrier::{DtlsFingerprint, InviteId, InviteV1, LinkChallenge};

use crate::admission::PROJECTION_PROTOCOL;
use crate::webrtc_door::{
    RedemptionState, admit_webrtc_session_with, mint_delegation, redeem, sign_challenge,
    webrtc_session_facts,
};
use crate::webrtc_join::{ToHost, ToPeer, recv_binary, recv_json, send_json, unexpected_message};

pub use crate::webrtc_join::{JoinError, JoinFrames, PeerJoin, peer_join, peer_rejoin};

impl JoinFrames for Carrier {
    async fn recv(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.recv_frame().await.map_err(|error| error.to_string())
    }

    async fn send(&mut self, payload: &[u8]) -> Result<(), String> {
        self.send_frame(payload)
            .await
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug)]
pub struct HostedInvite {
    pub invite: InviteV1,
    pub redemption: RedemptionState,
}

#[derive(Debug)]
pub struct JoinConclusion {
    pub principal: AdmittedPrincipal,
    pub claims: notochord::SessionClaims,
    pub shared_link: [u8; 16],
}

impl JoinConclusion {
    pub fn admitted_over<S>(self, stream: S, policy: &LocalNetworkPolicy) -> AdmittedSession<S> {
        AdmittedSession {
            stream,
            principal: self.principal,
            claims: self.claims,
            facts: webrtc_session_facts(self.shared_link),
            limits: policy.limits.clamped(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn host_join<P: IdentityProvider, F: JoinFrames>(
    frames: &mut F,
    provider: &P,
    hosted: &mut HostedInvite,
    channel_label: &str,
    client_fingerprint: DtlsFingerprint,
    server_fingerprint: DtlsFingerprint,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    root_authority: [u8; 32],
    delegation_ttl_ms: u64,
    now_ms: u64,
    active_sessions: u32,
) -> Result<JoinConclusion, JoinError> {
    host_join_with(
        frames,
        provider,
        hosted,
        channel_label,
        client_fingerprint,
        server_fingerprint,
        policy,
        ledger,
        root_authority,
        delegation_ttl_ms,
        now_ms,
        active_sessions,
        &crate::admission::serves_admitted,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn host_join_with<P: IdentityProvider, F: JoinFrames>(
    frames: &mut F,
    provider: &P,
    hosted: &mut HostedInvite,
    channel_label: &str,
    client_fingerprint: DtlsFingerprint,
    server_fingerprint: DtlsFingerprint,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    root_authority: [u8; 32],
    delegation_ttl_ms: u64,
    now_ms: u64,
    active_sessions: u32,
    serves: crate::admission::ActionCheck<'_>,
) -> Result<JoinConclusion, JoinError> {
    let (invite_id, client_nonce) = match recv_json::<ToHost, _>(frames).await? {
        ToHost::Open {
            invite,
            client_nonce,
        } => (InviteId::from_bytes(invite), client_nonce),
        other => return Err(unexpected_message("Open", &other)),
    };
    if invite_id != hosted.invite.rendezvous() {
        refuse(frames, "unknown invitation").await;
        return Err(JoinError::UnknownInvite);
    }

    let mut server_nonce = [0u8; 32];
    getrandom::fill(&mut server_nonce).expect("operating system random source");
    let challenge = LinkChallenge::new(
        PROJECTION_PROTOCOL,
        channel_label,
        invite_id,
        client_nonce,
        server_nonce,
        client_fingerprint,
        server_fingerprint,
    )?;
    let signature = sign_challenge(provider, &challenge)?;
    send_json(
        frames,
        &ToPeer::Challenge {
            server_nonce,
            signature,
        },
    )
    .await?;

    match recv_json::<ToHost, _>(frames).await? {
        ToHost::Redeem { subject, proof } => {
            let proof: [u8; 64] = proof
                .try_into()
                .map_err(|_| JoinError::Malformed("the redemption proof is not 64 bytes".into()))?;
            if let Err(refusal) =
                redeem(&mut hosted.redemption, &challenge, &subject, &proof, now_ms)
            {
                refuse(frames, &refusal.to_string()).await;
                return Err(refusal.into());
            }
            let mut nonce = [0u8; 32];
            getrandom::fill(&mut nonce).expect("operating system random source");
            let delegation = mint_delegation(
                provider,
                root_authority,
                subject,
                &hosted.invite,
                now_ms,
                delegation_ttl_ms,
                nonce,
            )?;
            send_json(frames, &ToPeer::Grant { delegation }).await?;
        },
        ToHost::Resume {} => {},
        other => return Err(unexpected_message("Redeem or Resume", &other)),
    }

    let hello = recv_binary(frames, "a Notochord hello").await?;
    let shared_link = challenge.shared_link();
    let (reply, outcome) =
        admit_webrtc_session_with(
            policy,
            ledger,
            &hello,
            shared_link,
            now_ms,
            active_sessions,
            serves,
        );
    frames.send(&reply).await.map_err(JoinError::Channel)?;
    let principal = outcome.map_err(JoinError::Denied)?;

    let claims = SessionHello::decode(&hello, &policy.limits.clamped())
        .map_err(|error| {
            JoinError::Malformed(format!("accepted hello did not re-decode: {error}"))
        })?
        .claims();

    Ok(JoinConclusion {
        principal,
        claims,
        shared_link,
    })
}

async fn refuse<F: JoinFrames>(frames: &mut F, reason: &str) {
    let _ = send_json(
        frames,
        &ToPeer::Refused {
            reason: reason.to_string(),
        },
    )
    .await;
}

#[derive(Debug)]
pub struct ServedJoin {
    pub session: AdmittedSession<DuplexStream>,
    pub pump: JoinHandle<PumpEnd>,
    pub control: CarrierControl,
}

impl ServedJoin {
    pub async fn finish(self) -> Result<(), JoinError> {
        drop(self.session);
        match self.pump.await {
            Ok(end) if end.is_clean() => {},
            Ok(end) => return Err(JoinError::Channel(format!("the pump ended badly: {end}"))),
            Err(join) => return Err(JoinError::Channel(format!("the pump panicked: {join}"))),
        }
        self.control
            .close()
            .await
            .map_err(|error| JoinError::Channel(format!("the carrier did not close: {error}")))
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn serve_webrtc_join<P: IdentityProvider>(
    carrier: Carrier,
    provider: &P,
    hosted: &mut HostedInvite,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    root_authority: [u8; 32],
    delegation_ttl_ms: u64,
    now_ms: u64,
    active_sessions: u32,
) -> Result<ServedJoin, JoinError> {
    serve_webrtc_join_with(
        carrier,
        provider,
        hosted,
        policy,
        ledger,
        root_authority,
        delegation_ttl_ms,
        now_ms,
        active_sessions,
        &crate::admission::serves_admitted,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn serve_webrtc_join_with<P: IdentityProvider>(
    mut carrier: Carrier,
    provider: &P,
    hosted: &mut HostedInvite,
    policy: &LocalNetworkPolicy,
    ledger: &RevocationLedger,
    root_authority: [u8; 32],
    delegation_ttl_ms: u64,
    now_ms: u64,
    active_sessions: u32,
    serves: crate::admission::ActionCheck<'_>,
) -> Result<ServedJoin, JoinError> {
    let fingerprints = carrier
        .fingerprints()
        .ok_or_else(|| JoinError::Channel("the carrier has no DTLS fingerprints yet".into()))?;
    let channel_label = carrier.channel_label().to_string();

    let joined = host_join_with(
        &mut carrier,
        provider,
        hosted,
        &channel_label,
        *fingerprints.client(),
        *fingerprints.server(),
        policy,
        ledger,
        root_authority,
        delegation_ttl_ms,
        now_ms,
        active_sessions,
        serves,
    )
    .await;

    let conclusion = match joined {
        Ok(conclusion) => conclusion,
        Err(error) => {
            let _ = carrier.close().await;
            return Err(error);
        },
    };

    let (reader, writer, control) = carrier.into_parts();
    let (stream, pump) = stream_over_frames(reader, writer);
    Ok(ServedJoin {
        session: conclusion.admitted_over(stream, policy),
        pump,
        control,
    })
}

#[cfg(test)]
mod tests;
