// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use graphshell_host::{
    admission::PROJECTION_SERVICE,
    carrier::{admit_stream_with, projection_alpn},
};
use notochord::{
    LocalNetworkPolicy, NetworkId, ProfileRef, ServiceAccess, ServiceRule, SessionReply,
    TrustedRoot, initiate_session, read_frame, write_frame,
};
use std::{sync::Weak, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::PeerID;

#[derive(Serialize, Deserialize)]
pub(super) enum Read {
    Check,
    Search(String),
    Session(Option<SessionId>),
}
#[derive(Serialize, Deserialize)]
pub(super) enum Reading {
    Current,
    Matches(Vec<SearchHit>),
    Graph(SavedGraph),
}

const DEADLINE: Duration = Duration::from_secs(20);
const MAX_RESULT: u32 = 8 * 1024 * 1024;
fn profile() -> ProfileRef {
    ProfileRef {
        id: "djinn.mere-search".into(),
        revision: 1,
    }
}

pub(super) async fn bind(service: &RemoteSearch, server: bool) -> Result<IrohTransport, String> {
    let key = service
        .custody
        .derived_keypair(TERMS.salt)
        .map_err(|e| e.to_string())?;
    let port = if server {
        match std::fs::read_to_string(service.root.join("port")) {
            Ok(s) => Some(
                s.trim()
                    .parse::<u16>()
                    .map_err(|_| "Invalid saved remote search port.")?,
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        }
    } else {
        None
    };
    IrohTransport::builder_for(&key)
        .bind_ips(service.bind)
        .bind_port(port)
        .alpns(if server {
            vec![projection_alpn()]
        } else {
            vec![]
        })
        .bind()
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn listen(service: Weak<RemoteSearch>, transport: Arc<IrohTransport>) {
    let slots = Arc::new(tokio::sync::Semaphore::new(8));
    loop {
        let Ok(accepted) = transport.accept(projection_alpn()).await else {
            break;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let Some(service) = service.upgrade() else {
            break;
        };
        let (mut stream, facts) = accepted.into_session();
        tokio::spawn(async move {
            let _slot = slot;
            let exchange = async {
                // This prefix only selects a candidate policy; the bound hello
                // must then present that exact signed invitation as its guest.
                let mut id = [0u8; 32];
                stream
                    .read_exact(&mut id)
                    .await
                    .map_err(|e| e.to_string())?;
                let key = hex(&id);
                let h = service.load("issued", &key)?;
                let i = &h.invitation;
                let auth = OwnerIdentity::for_search(service.custody.clone(), i.session)?;
                let mut policy =
                    LocalNetworkPolicy::closed(NetworkId(TERMS.network(i.owner.root(), i.session)));
                policy.trusted_roots = vec![TrustedRoot {
                    issuer: i.owner.root(),
                    authority: i.owner.root(),
                }];
                policy.accepted_profiles = vec![profile()];
                policy.services.insert(
                    PROJECTION_SERVICE.into(),
                    ServiceRule::new(
                        ServiceAccess::MemberOnly,
                        TERMS.domain,
                        ["connect"],
                        false,
                        Some(8),
                    ),
                );
                let check =
                    |p: &notochord::AdmittedPrincipal,
                     c: &[insigne::delegation::SignedDelegationCertificate]| {
                        i.admits(&TERMS, p, c, false, now_ms()).is_ok()
                    };
                let Ok(mut admitted) = admit_stream_with(
                    stream,
                    &facts,
                    &policy,
                    &Default::default(),
                    now_ms(),
                    0,
                    &check,
                )
                .await
                .map_err(|e| e.to_string())?
                else {
                    return Ok(());
                };
                let bytes = read_frame(&mut admitted.stream, 8192)
                    .await
                    .map_err(|e| e.to_string())?;
                let op: Read = chirograph::wire::decode(&bytes).map_err(|e| e.to_string())?;
                let mut result = service.read_grant(&key, &h, op).await;
                if !auth.current()
                    || !service.root.join("enabled").is_file()
                    || service.load("issued", &key).is_err()
                {
                    result = Err("The invitation is no longer available.".into());
                }
                let mut bytes = chirograph::wire::encode(&result).map_err(|e| e.to_string())?;
                if bytes.len() > MAX_RESULT as usize {
                    bytes = chirograph::wire::encode(&Result::<Reading, String>::Err(
                        "The result is too large to transfer.".into(),
                    ))
                    .map_err(|e| e.to_string())?;
                }
                write_frame(&mut admitted.stream, &bytes, MAX_RESULT)
                    .await
                    .map_err(|e| e.to_string())?;
                admitted.stream.shutdown().await.map_err(|e| e.to_string())
            };
            let _ = tokio::time::timeout(DEADLINE, exchange).await;
        });
    }
}

impl RemoteSearch {
    async fn read_grant(&self, key: &str, h: &Handoff, op: Read) -> Result<Reading, String> {
        if !self.root.join("enabled").is_file() || self.load("issued", key).is_err() {
            return Err("Remote search is unavailable.".into());
        }
        let row = self.record(&h.focus(None)).await?;
        let reading = match op {
            Read::Check => Ok(Reading::Current),
            Read::Session(id) => self
                .routes
                .owner_saved_graph(&row, id)
                .await
                .map(Reading::Graph),
            Read::Search(q) => {
                let q = q.trim().to_lowercase();
                if q.is_empty() || q.len() > 4096 {
                    return Err("Invalid query length.".into());
                }
                let first = self.routes.owner_saved_graph(&row, None).await?;
                let mut hits = Vec::new();
                for (id, name) in &first.sessions {
                    let other;
                    let g = if first.selected == Some(*id) {
                        &first
                    } else {
                        other = self.routes.owner_saved_graph(&row, Some(*id)).await?;
                        &other
                    };
                    hits.extend(g.nodes.iter().filter(|n| n.matches_query(&q)).map(|n| {
                        SearchHit {
                            focus: h.focus(Some(*id)),
                            record: n.key.clone(),
                            title: n.title.clone(),
                            session: name.clone(),
                        }
                    }));
                }
                Ok(Reading::Matches(hits))
            },
        }?;
        self.routes.check_owner_readable(&row).await?;
        Ok(reading)
    }
}

pub(super) async fn ask(service: &RemoteSearch, h: &Handoff, op: Read) -> Result<Reading, String> {
    tokio::time::timeout(DEADLINE, async {
        let server = service
            .listener
            .lock()
            .await
            .as_ref()
            .map(|l| l.transport.clone());
        let t = match server {
            Some(t) => t,
            None => Arc::new(bind(service, false).await?),
        };
        let owner = PeerID::from_bytes(&h.invitation.owner.peer()).map_err(|e| e.to_string())?;
        if t.add_peer_ticket(&h.card.ticket)
            .await
            .map_err(|e| e.to_string())?
            != owner
        {
            return Err("The invitation ticket names another owner.".into());
        }
        let session = t
            .connect_session(owner, projection_alpn())
            .await
            .map_err(|e| e.to_string())?;
        let hello = h.invitation.hello_bound(
            &TERMS,
            service.custody.as_ref(),
            profile(),
            &session.proof_binding(),
        )?;
        let mut stream = session.stream;
        stream
            .write_all(&h.invitation.grant.certificate.id().0)
            .await
            .map_err(|e| e.to_string())?;
        if !matches!(
            initiate_session(&mut stream, &hello, &Default::default())
                .await
                .map_err(|e| e.to_string())?,
            SessionReply::Accept { .. }
        ) {
            return Err("The owner declined this invitation.".into());
        }
        let request = chirograph::wire::encode(&op).map_err(|e| e.to_string())?;
        write_frame(&mut stream, &request, 8192)
            .await
            .map_err(|e| e.to_string())?;
        let bytes = read_frame(&mut stream, MAX_RESULT)
            .await
            .map_err(|e| e.to_string())?;
        chirograph::wire::decode::<Result<Reading, String>>(&bytes).map_err(|e| e.to_string())?
    })
    .await
    .map_err(|_| "The remote reservoir did not respond in time.".to_string())?
}
