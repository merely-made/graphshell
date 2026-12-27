//! WebRTC is a transport for one explicitly opened, expiring Co-op scope.
//! The claim secret is carried only in the fragment handed to the user.
//! It never appears in the HTTP signaling response or diagnostic messages.
use super::*;
use crate::{
    carrier::projection_policy,
    endpoint_catalog::ResidentEndpointCatalog,
    projection_host::{ResidentProjectionHost, admit_webrtc_catalog},
    signaling::{SignalingConfig, SignalingHooks, serve_signaling},
    webrtc_door::{InviteTerms, issue_invite},
    webrtc_session::HostedInvite,
};
use notochord::{NetworkId, ProfileRef, TrustedRoot};
use ostiary::route::ResidentEndpointRoute;
use personae::{IdentityProvider, InMemoryProvider};
use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::{net::TcpListener, sync::Mutex as AsyncMutex};
use webrtc_carrier::{ReleaseRefV1, native::CarrierConfig};
mod participants;
mod session;
use participants::Scoped;
use session::Bound;

/// Dropping the grant also retires already admitted callbacks. The listener
/// is not the authority, a surviving data channel cannot keep this alive.
pub struct Bridge {
    live: Arc<AtomicBool>,
    expires: u64,
    listener: tokio::task::JoinHandle<()>,
    pub fragment: String,
}
impl Bridge {
    pub fn current(&self) -> bool {
        self.expires > now_ms() && self.live.load(Ordering::Acquire) && !self.listener.is_finished()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.live.store(false, Ordering::Release);
        self.listener.abort();
    }
}

fn encode(value: &str) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            output.push(char::from(b));
        } else {
            let _ = write!(output, "%{b:02X}");
        }
    }
    output
}

async fn serve(
    graph: SessionId,
    mode: &'static str,
    expires: u64,
    bind: impl Fn(&AdmittedEndpointContext) -> Result<Box<dyn Scoped>, String> + Send + Sync + 'static,
) -> Result<Bridge, String> {
    if expires <= now_ms() {
        return Err("This graph invitation expired".into());
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
    let provider = Arc::new(InMemoryProvider::from_seed(seed));
    let root = provider.master_public_key().to_bytes();
    let network = NetworkId(network(root, graph));
    let profile = ProfileRef {
        id: "mere.base".into(),
        revision: 1,
    };
    let policy = projection_policy(
        network.clone(),
        vec![TrustedRoot {
            authority: root,
            issuer: root,
        }],
        vec![profile.clone()],
        Some(1),
    );
    // This private release is a scoped, live capability, not a signed application bundle.
    let release = ReleaseRefV1 {
        manifest_blake3: *blake3::hash(
            &chirograph::wire::encode(&(parts::SCHEMA, graph, mode, expires, root))
                .map_err(|e| e.to_string())?,
        )
        .as_bytes(),
        publisher_key_id: root,
    };
    let issue = issue_invite(
        &*provider,
        &InviteTerms::projection(network, profile, expires, u32::MAX, release),
    )
    .map_err(|e| e.to_string())?;
    let invite = issue.descriptor.invite.to_fragment();
    let hosted = Arc::new(AsyncMutex::new(HostedInvite {
        invite: issue.descriptor.invite,
        redemption: issue.redemption,
    }));
    let mut catalog = ResidentEndpointCatalog::new();
    let live = Arc::new(AtomicBool::new(true));
    let active = live.clone();
    let claimed = Mutex::new(None);
    catalog
        .register_resumable_notifying("coop.web", "Invited document parts", move |ctx| {
            if !active.load(Ordering::Acquire) || expires <= now_ms() {
                return Err("Browser session ended".into());
            }
            // First successfully admitted WebRTC subject owns this handoff. A
            // second key, even holding a copy of the fragment, cannot rejoin.
            let mut claimant = claimed.lock().map_err(|_| "Browser grant lock")?;
            if claimant.is_some_and(|first| first != ctx.subject()) {
                return Err("Invitation bound to another tab identity".into());
            }
            let source = bind(ctx)?;
            *claimant = Some(ctx.subject());
            Ok(Bound::new(ctx.clone(), source, active.clone(), expires))
        })
        .map_err(|e| e.to_string())?;
    let route = ResidentEndpointRoute::new("coop.web", Duration::from_millis(180))
        .map_err(|e| e.to_string())?;
    let host = Arc::new(AsyncMutex::new(ResidentProjectionHost::new(
        policy, route, catalog,
    )));
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    let listener = TcpListener::bind(address)
        .await
        .map_err(|e| e.to_string())?;
    let signal = format!(
        "http://{}",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let fragment = format!(
        "#document-coop={mode}&signal={}&invite={}",
        encode(&signal),
        encode(&invite)
    );
    let config = SignalingConfig {
        bind: address,
        advertise: vec![address.ip()],
        fragment: String::new(),
        carrier: CarrierConfig::default(),
    };
    let hooks = SignalingHooks::joined(move |_, answerer| {
        let host = host.clone();
        let hosted = hosted.clone();
        let provider = provider.clone();
        tokio::spawn(async move {
            let Ok(Ok(carrier)) =
                tokio::time::timeout(Duration::from_secs(25), answerer.accept()).await
            else {
                return;
            };
            let served = {
                let mut hosted = hosted.lock().await;
                tokio::time::timeout(
                    Duration::from_secs(25),
                    admit_webrtc_catalog(
                        &host,
                        carrier,
                        &*provider,
                        &mut hosted,
                        root,
                        expires.saturating_sub(now_ms()),
                        now_ms,
                    ),
                )
                .await
            };
            if let Ok(Ok(server)) = served {
                let _ = server.finish().await;
            }
        });
    });
    let service = tokio::spawn(async move {
        let lifetime = Duration::from_millis(expires.saturating_sub(now_ms()));
        let _ = tokio::time::timeout(lifetime, serve_signaling(listener, config, hooks)).await;
    });
    Ok(Bridge {
        live,
        listener: service,
        expires,
        fragment,
    })
}

pub use participants::{resident, temporary};
