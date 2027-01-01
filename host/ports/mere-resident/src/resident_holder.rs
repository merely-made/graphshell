use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dramatis_resident::custody_host::{PersonaIndex, resolve_persona};
use murm_holder::{Agreement, Retention};
use murm_resolve::Hint;
use murm_sync::overlay::HostPolicy;
use personae::{DeviceKeyProvider, DeviceKeypair, PersonaId};
use release_gateway::HttpListenerPolicyV1;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot, watch};
use transport::{PeerAddr, decode_peer_ticket};

use crate::settings::parse_hex32;
use crate::sync::personal_sync_host::PersonalSyncHost;

mod i2p;
mod i2p_holder;
mod i2p_keys;
mod i2p_refresh;
mod iroh_logs;
mod lane;
mod onion;
mod own_devices;
mod waits;

pub use i2p::{
    HolderI2pStatusHandle, HolderI2pStatusV1, I2pEndpointStatusV1, I2pRouter, I2pRouterStateV1,
    I2pSettings, I2pTimes, MISSING_FEATURE as MISSING_I2P_FEATURE,
};
#[cfg(feature = "i2p")]
pub(crate) use i2p::TransientWarmer;
use lane::{Lane, Opened};
pub use own_devices::{HeldHere, OwnDeviceSettings, PairedShelf, leave_with};
pub(crate) use waits::{HolderWaits, Turn, until_a_turn};

pub const HOLDER_LABEL: &[u8] = b"release-holder";
pub(super) const MAX_READERS: usize = 16;
pub(super) const ACCEPT_RETRY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HeldLogSettings {
    pub log: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    #[serde(default = "default_max_editions")]
    pub max_editions: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_until_ms: Option<u64>,
    #[serde(default = "default_max_content_bytes")]
    pub max_content_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WebSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listener: Option<HttpListenerPolicyV1>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub onion: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub i2p: bool,
    pub logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<String>,
}

const fn default_iroh() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct HolderLaneSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona: Option<PersonaId>,
    pub max_logs: usize,
    pub refresh_minutes: u32,
    #[serde(default = "default_iroh", skip_serializing_if = "is_true")]
    pub iroh: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub i2p: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub peer_tickets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub logs: Vec<HeldLogSettings>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub relay_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<WebSettings>,
    pub own_devices: OwnDeviceSettings,
}

pub(super) fn default_max_editions() -> usize {
    256
}

pub(super) fn default_max_content_bytes() -> u64 {
    64 * 1024 * 1024
}

pub(super) struct Web {
    pub listener: Option<HttpListenerPolicyV1>,
    pub onion: bool,
    pub i2p: bool,
    pub logs: Vec<[u8; 32]>,
    pub front: Option<[u8; 32]>,
}

impl Default for HolderLaneSettings {
    fn default() -> Self {
        Self {
            persona: None,
            max_logs: 64,
            refresh_minutes: 60,
            iroh: true,
            i2p: false,
            peer_tickets: Vec::new(),
            logs: Vec::new(),
            relay_only: false,
            web: None,
            own_devices: OwnDeviceSettings::default(),
        }
    }
}

pub(crate) fn redact_indexed_refusal(reason: &str) -> &str {
    if (reason.starts_with("peer_tickets[")
        || reason.starts_with("logs[")
        || reason.starts_with("holders["))
        && let Some((prefix, _)) = reason.split_once(": ")
    {
        return prefix;
    }
    reason
}

impl HolderLaneSettings {
    fn validate_carriers(&self) -> Result<(), String> {
        if !self.iroh && !self.i2p {
            return Err("the release holder needs at least one carrier (`iroh`, `i2p`, or both)".into());
        }
        if !self.iroh && !self.peer_tickets.is_empty() {
            return Err("`peer_tickets` require `iroh` enabled on the release holder".into());
        }
        #[cfg(not(feature = "i2p"))]
        if self.i2p || self.web.as_ref().is_some_and(|web| web.i2p) {
            return Err(i2p::MISSING_FEATURE.into());
        }
        Ok(())
    }

    pub fn agreements(&self) -> Result<Vec<Agreement>, String> {
        self.logs
            .iter()
            .enumerate()
            .map(|(log_index, held)| {
                let hints = held
                    .hints
                    .iter()
                    .enumerate()
                    .map(|(hint_index, hint)| {
                        Hint::parse(hint).map_err(|_| {
                            format!("logs[{log_index}].hints[{hint_index}] is not a valid hint: {hint}")
                        })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Agreement {
                    log: parse_hex32(&held.log).map_err(|error| error.to_string())?,
                    retention: Retention {
                        max_editions: held.max_editions,
                        max_content_bytes: held.max_content_bytes,
                        hold_until_ms: held.hold_until_ms.unwrap_or(u64::MAX),
                    },
                    hints,
                })
            })
            .collect()
    }

    fn validate_address_hiding(&self) -> Result<(), String> {
        if self.web.is_some() {
            for (index, ticket) in self.peer_tickets.iter().enumerate() {
                let (_, addrs) = decode_peer_ticket(ticket).map_err(|_| {
                    format!("peer_tickets[{index}] is not a valid peer ticket: {ticket}")
                })?;
                if addrs.iter().any(|addr| matches!(addr, PeerAddr::Direct(_))) {
                    return Err(format!(
                        "peer_tickets[{index}] gives a direct address; ask for one that hides addresses: {ticket}"
                    ));
                }
            }
        }
        if !self.iroh || self.web.is_some() {
            for (log_index, entry) in self.logs.iter().enumerate() {
                for (hint_index, raw_hint) in entry.hints.iter().enumerate() {
                    if matches!(Hint::parse(raw_hint), Ok(Hint::NoiseTcp { .. })) {
                        return Err(format!(
                            "logs[{log_index}].hints[{hint_index}] is a direct address: {raw_hint}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn web(&self, held: &[Agreement]) -> Result<Option<Web>, String> {
        let Some(web) = &self.web else {
            return Ok(None);
        };
        match &web.listener {
            Some(listener) => listener.check().map_err(|error| error.to_string())?,
            None if !web.onion && !web.i2p => {
                return Err(
                    "web pages need a `listener`, `onion`, `i2p`, or more than one of them".into(),
                );
            },
            None => {},
        }
        if self.iroh && !self.relay_only {
            return Err(
                "web pages require every way in to hide addresses; turn on `relay_only` or turn off `iroh`"
                    .into(),
            );
        }
        let key = |text: &String| parse_hex32(text).map_err(|error| error.to_string());
        let logs = web.logs.iter().map(key).collect::<Result<Vec<_>, _>>()?;
        for log in &logs {
            let name = crate::settings::hex32(log);
            let Some(agreement) = held.iter().find(|agreement| agreement.log == *log) else {
                return Err(format!("web log {name} is not among the held logs"));
            };
            if agreement.retention.max_content_bytes == 0 {
                return Err(format!("web log {name} keeps no pages"));
            }
        }
        let front = web.front.as_ref().map(key).transpose()?;
        if front.is_some_and(|front| !logs.contains(&front)) {
            return Err("the front page is not among the web logs".into());
        }
        Ok(Some(Web {
            listener: web.listener.clone(),
            onion: web.onion,
            i2p: web.i2p,
            front: front.or_else(|| (logs.len() == 1).then(|| logs[0])),
            logs,
        }))
    }
}

pub enum HolderLane {
    Off,
    Unavailable(String),
    Open(ResidentHolder),
}

impl HolderLane {
    pub async fn open(
        data_root: &Path,
        settings: Option<&HolderLaneSettings>,
        policy: HostPolicy,
        personas: Arc<dyn PersonaIndex>,
        keys: &dyn DeviceKeyProvider,
    ) -> Self {
        Self::open_with_i2p(data_root, settings, policy, personas, keys, None).await
    }

    pub async fn open_with_i2p(
        data_root: &Path,
        settings: Option<&HolderLaneSettings>,
        policy: HostPolicy,
        personas: Arc<dyn PersonaIndex>,
        keys: &dyn DeviceKeyProvider,
        i2p: Option<I2pRouter>,
    ) -> Self {
        let Some(settings) = settings else {
            return Self::Off;
        };
        let opened = async {
            let persona = resolve_persona(personas, settings.persona).await?;
            let key = keys
                .device_carrier(persona, HOLDER_LABEL)
                .map_err(|error| error.to_string())?;
            let root = data_root
                .join("release-holder")
                .join(persona.as_uuid().to_string());
            ResidentHolder::open_with_i2p(root, key, settings, policy, i2p).await
        };
        match opened.await {
            Ok(holder) => Self::Open(holder),
            Err(reason) => Self::Unavailable(reason),
        }
    }

    pub async fn close(self) -> Result<(), String> {
        match self {
            Self::Open(holder) => holder.close().await,
            Self::Off | Self::Unavailable(_) => Ok(()),
        }
    }

    pub fn log_unavailable(&self) {
        if let Self::Unavailable(reason) = self {
            let reason = redact_indexed_refusal(reason);
            tracing::warn!(%reason, "release holder unavailable");
        }
    }
}

pub struct ResidentHolder {
    ticket: String,
    i2p_ticket: Option<String>,
    web: Option<SocketAddr>,
    onion: Option<String>,
    i2p_web: Option<String>,
    i2p_status: Option<HolderI2pStatusHandle>,
    status_notes: watch::Receiver<Option<String>>,
    iroh_binds: usize,
    own: Option<mpsc::Sender<own_devices::Arrival>>,
    stop: watch::Sender<bool>,
    worker: thread::JoinHandle<()>,
}

impl ResidentHolder {
    pub async fn open(
        root: PathBuf,
        key: DeviceKeypair,
        settings: &HolderLaneSettings,
        policy: HostPolicy,
    ) -> Result<Self, String> {
        Self::open_with_i2p(root, key, settings, policy, None).await
    }

    pub async fn open_with_i2p(
        root: PathBuf,
        key: DeviceKeypair,
        settings: &HolderLaneSettings,
        policy: HostPolicy,
        i2p: Option<I2pRouter>,
    ) -> Result<Self, String> {
        settings.validate_carriers()?;
        let agreements = settings.agreements()?;
        settings.validate_address_hiding()?;
        let web = settings.web(&agreements)?;
        let settings = settings.clone();
        let (stop, stopped) = watch::channel(false);
        let (ready, opened) = oneshot::channel();
        let (own, arrivals) = mpsc::channel(own_devices::AT_ONCE);
        let own = (settings.own_devices.max_logs > 0).then_some(own);
        let worker = thread::Builder::new()
            .name("release-holder".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    },
                };
                tokio::task::LocalSet::new().block_on(&runtime, async move {
                    let bound =
                        Lane::bind(&root, &key, &settings, agreements, web, policy, i2p, &stopped)
                            .await;
                    match bound {
                        Ok((lane, opened)) => {
                            let _ = ready.send(Ok(opened));
                            lane.run(stopped, arrivals).await;
                        },
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        },
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        let Opened {
            ticket,
            i2p_ticket,
            web,
            onion,
            i2p_web,
            i2p_status,
            status_notes,
            iroh_binds,
        } = opened
            .await
            .map_err(|_| "the release holder stopped while opening".to_string())??;
        Ok(Self {
            ticket,
            i2p_ticket,
            web,
            onion,
            i2p_web,
            i2p_status,
            status_notes,
            iroh_binds,
            own,
            stop,
            worker,
        })
    }

    pub fn ticket(&self) -> &str {
        &self.ticket
    }

    pub fn i2p_ticket(&self) -> Option<&str> {
        self.i2p_ticket.as_deref()
    }

    pub fn web_address(&self) -> Option<SocketAddr> {
        self.web
    }

    pub fn onion_address(&self) -> Option<&str> {
        self.onion.as_deref()
    }

    pub fn i2p_web_address(&self) -> Option<&str> {
        self.i2p_web.as_deref()
    }

    pub fn i2p_status(&self) -> Option<HolderI2pStatusV1> {
        self.i2p_status.as_ref().map(HolderI2pStatusHandle::current)
    }

    pub fn i2p_status_handle(&self) -> Option<HolderI2pStatusHandle> {
        self.i2p_status.clone()
    }

    #[must_use]
    pub fn status_note(&self) -> Option<String> {
        self.status_notes.borrow().clone()
    }

    /// Follows the status note, which may gain an entry while the holder is open.
    #[must_use]
    pub fn status_notes(&self) -> watch::Receiver<Option<String>> {
        self.status_notes.clone()
    }

    #[must_use]
    pub fn iroh_endpoints_opened(&self) -> usize {
        self.iroh_binds
    }

    /// Keeps logs that devices paired with `host` leave here. None when settings refuse it.
    pub fn receive_from(
        &self,
        host: Arc<PersonalSyncHost>,
    ) -> Option<impl Future<Output = ()> + Send + 'static> {
        Some(own_devices::receive(host, self.own.clone()?))
    }

    pub fn held_here(&self) -> Option<HeldHere> {
        self.own.clone().map(HeldHere)
    }

    pub async fn close(self) -> Result<(), String> {
        let _ = self.stop.send(true);
        tokio::task::spawn_blocking(move || self.worker.join())
            .await
            .map_err(|error| error.to_string())?
            .map_err(|_| "the release holder panicked".to_string())
    }
}
