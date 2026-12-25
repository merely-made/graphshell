//! Reads Gemini pages for people the owner has given a permission file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use dramatis_resident::custody_host::ResidentCustody;
use friend_reads::{Asking, Permission};
use graphshell_host::coop::{Signer, hex, now_ms};
use graphshell_host::invitation::InvitationParty;
use insigne::delegation::{DelegationCertificate, DelegationParent};
use mere_overmap::owner_window::FriendReadingStatus;
use page_load::wire::ReadRequest;
use serde::{Deserialize, Serialize};
use smolweb_gateway::admission::{Admission, Limits};
use tokio::sync::Mutex;
use transport::{Alpn, IrohTransport, RelayUrl};

use crate::door::page_reads::PageReads;
use crate::resident_mere_coop_identity::{OwnerIdentity, ResidentParty, wallet_root};

mod network;

pub(crate) const LABEL: &str = "friend-reading";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_FRIENDS: usize = 64;
const NO_RELAY: &str = "Browsers reach this computer through a relay. Add one to coop_relay_urls in Djinn's settings, then restart Djinn.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FriendReadingSettings {
    pub pages_per_minute: u32,
    pub at_once: usize,
    pub days: u32,
}

impl Default for FriendReadingSettings {
    fn default() -> Self {
        Self {
            pages_per_minute: 30,
            at_once: 4,
            days: 30,
        }
    }
}

impl FriendReadingSettings {
    const MOST_AT_ONCE: usize = 6;
    const MOST_DAYS: u32 = 365;

    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Leaves places free for the owner's own reads.
    fn limits(self) -> Limits {
        let at_once = self.at_once.clamp(1, Self::MOST_AT_ONCE);
        Limits {
            total: at_once,
            per_origin: at_once,
            per_client_per_minute: self.pages_per_minute,
            clients: MAX_FRIENDS * 2,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Issued {
    name: String,
    permission: Permission,
}

struct Listener {
    transport: Arc<IrohTransport>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct FriendReading {
    custody: Arc<dyn ResidentCustody>,
    wallet: PathBuf,
    named: [u8; 32],
    root: PathBuf,
    relays: Vec<RelayUrl>,
    settings: FriendReadingSettings,
    admission: Admission,
    reads: &'static PageReads,
    listener: Mutex<Option<Listener>>,
}

impl FriendReading {
    pub fn new(
        custody: Arc<dyn ResidentCustody>,
        root: &Path,
        relays: Vec<RelayUrl>,
        settings: FriendReadingSettings,
        reads: &'static PageReads,
    ) -> Arc<Self> {
        let named = custody.persona_public_key().to_bytes();
        Arc::new(Self {
            wallet: wallet_root(custody.as_ref(), root),
            custody,
            named,
            root: root.join("friend-reading").join(hex(&named)),
            relays,
            settings,
            admission: Admission::new(settings.limits()),
            reads,
            listener: Mutex::new(None),
        })
    }

    fn current(&self) -> Result<(), String> {
        if self.custody.is_locked() || self.custody.persona_public_key().to_bytes() != self.named {
            return Err("Your identity is locked or has changed.".into());
        }
        Ok(())
    }

    fn party(&self) -> ResidentParty {
        ResidentParty::new(Arc::clone(&self.custody), self.wallet.clone())
    }

    fn marker(&self) -> PathBuf {
        self.root.join("enabled")
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if id.len() != 2 * friend_reads::ID_BYTES || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("That is not a permission.".into());
        }
        Ok(self.root.join("issued").join(id))
    }

    /// Read from disk each time, so a withdrawn permission stops working at once.
    fn load(&self, id: &str) -> Result<Issued, String> {
        self.current()?;
        let bytes = std::fs::read(self.path(id)?)
            .map_err(|_| "your friend has withdrawn this permission")?;
        let issued: Issued =
            serde_json::from_slice(&bytes).map_err(|_| "this permission's record is damaged")?;
        issued.permission.check()?;
        let certificate = issued.permission.certificate();
        if hex(&issued.permission.id()) != id
            || certificate.issuer != self.custody.master_public_key().to_bytes()
        {
            return Err("this permission belongs to someone else".into());
        }
        Ok(issued)
    }

    fn issued(&self) -> Vec<(String, Issued)> {
        let Ok(files) = std::fs::read_dir(self.root.join("issued")) else {
            return Vec::new();
        };
        files
            .flatten()
            .filter_map(|file| {
                let id = file.file_name().to_str()?.to_owned();
                let issued = self.load(&id).ok()?;
                Some((id, issued))
            })
            .collect()
    }

    pub async fn status(&self) -> FriendReadingStatus {
        if self.current().is_err() {
            return FriendReadingStatus::default();
        }
        let now = now_ms();
        let mut issued: Vec<_> = (self.issued().into_iter())
            .map(|(id, issued)| {
                let left = issued.permission.ends_at_ms().saturating_sub(now);
                let until = match left.div_ceil(DAY_MS) {
                    0 => "ended".into(),
                    1 => "1 day left".into(),
                    days => format!("{days} days left"),
                };
                (id, format!("{} · {until}", issued.name))
            })
            .collect();
        issued.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        FriendReadingStatus {
            available: true,
            enabled: self.listener.lock().await.is_some(),
            issued,
        }
    }

    pub async fn resume(self: &Arc<Self>) -> Result<(), String> {
        if self.marker().is_file() {
            self.enable(true).await?;
        }
        Ok(())
    }

    pub async fn enable(self: &Arc<Self>, on: bool) -> Result<(), String> {
        self.current()?;
        let mut listener = self.listener.lock().await;
        if !on {
            match std::fs::remove_file(self.marker()) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(error.to_string());
                },
                _ => {},
            }
            if let Some(stopped) = listener.take() {
                stopped.task.abort();
                stopped
                    .transport
                    .close()
                    .await
                    .map_err(|error| error.to_string())?;
            }
        } else if listener.is_none() {
            let transport = Arc::new(self.bind().await?);
            std::fs::create_dir_all(&self.root)
                .and_then(|()| std::fs::write(self.marker(), b"1"))
                .map_err(|error| error.to_string())?;
            let task = tokio::spawn(network::listen(Arc::downgrade(self), transport.clone()));
            *listener = Some(Listener { transport, task });
        }
        Ok(())
    }

    async fn bind(&self) -> Result<IrohTransport, String> {
        if self.relays.is_empty() {
            return Err(NO_RELAY.into());
        }
        let key = self.party().carrier(LABEL)?;
        let builder = IrohTransport::builder_for(&key)
            .relay_only()
            .network_id(friend_reads::network())
            .alpns(vec![Alpn::new(friend_reads::ALPN)]);
        (self.relays.iter().cloned())
            .fold(builder, |builder, relay| builder.relay_url(relay))
            .bind()
            .await
            .map_err(|error| error.to_string())
    }

    /// Answers a friend's request file with a permission file.
    pub async fn issue(&self, asking: &[u8]) -> Result<Vec<u8>, String> {
        let asking = Asking::open(asking)?;
        if self.listener.lock().await.is_none() {
            return Err("Turn on reading for friends first.".into());
        }
        if self.issued().len() >= MAX_FRIENDS {
            return Err(format!(
                "At most {MAX_FRIENDS} permissions can be kept. Withdraw one first."
            ));
        }
        let computer = self.party().carrier(LABEL)?.public_key().to_bytes();
        let identity =
            OwnerIdentity::for_reading(Arc::clone(&self.custody), self.wallet.clone(), &computer)?;
        let owner = self.custody.master_public_key().to_bytes();
        let now = now_ms();
        let days = self
            .settings
            .days
            .clamp(1, FriendReadingSettings::MOST_DAYS);
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).map_err(|error| error.to_string())?;
        let started = now.saturating_sub(30_000);
        let grant = identity.certificate(DelegationCertificate::new(
            DelegationParent::Root(owner),
            owner,
            asking.key,
            friend_reads::scope(&owner, &computer),
            started,
            started,
            Some(now + u64::from(days) * DAY_MS),
            0,
            nonce,
        ))?;
        let permission = Permission {
            reading_permission: friend_reads::VERSION,
            from: self.name(),
            computer,
            relays: self.relays.iter().map(ToString::to_string).collect(),
            grant,
        };
        permission.check()?;
        let file = serde_json::to_vec_pretty(&permission).map_err(|error| error.to_string())?;
        let record = Issued {
            name: asking.name,
            permission,
        };
        self.put(&record)?;
        Ok(file)
    }

    fn name(&self) -> String {
        self.custody
            .device_label()
            .map(|label| {
                label
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>()
            })
            .map(|label| {
                label
                    .chars()
                    .take(friend_reads::MAX_NAME_CHARS)
                    .collect::<String>()
            })
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| format!("Friend {}", &hex(&self.named)[..8]))
    }

    fn put(&self, record: &Issued) -> Result<(), String> {
        let path = self.path(&hex(&record.permission.id()))?;
        let folder = path.parent().ok_or("no folder for permissions")?;
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        let mut staged =
            tempfile::NamedTempFile::new_in(folder).map_err(|error| error.to_string())?;
        serde_json::to_writer(&mut staged, record).map_err(|error| error.to_string())?;
        staged
            .persist_noclobber(&path)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn withdraw(&self, id: &str) -> Result<(), String> {
        self.current()?;
        std::fs::remove_file(self.path(id)?).map_err(|error| error.to_string())
    }

    async fn read(&self, reader: [u8; 32], asked: &[u8]) -> Result<Vec<u8>, String> {
        let (id, request) = friend_reads::asked(asked)?;
        let id = hex(&id);
        let issued = self.load(&id)?;
        issued.permission.held_by(&reader, now_ms())?;
        let request = ReadRequest::decode(request).map_err(|error| error.to_string())?;
        let only_gemini = || "this permission is for Gemini pages only".to_string();
        let url = url::Url::parse(&request.url).map_err(|_| only_gemini())?;
        let certificate = issued.permission.certificate();
        if !certificate.covers(
            &format!("/{}", url.scheme()),
            friend_reads::ACTION,
            now_ms(),
        ) {
            return Err(only_gemini());
        }
        if !self.admission.client(&id, Instant::now()) {
            return Err("you have reached the number of pages a minute your friend allows".into());
        }
        let _place = self
            .admission
            .read(url.host_str().unwrap_or_default())
            .ok_or("your friend's computer is busy with other pages")?;
        let page = self.reads.read(&request).await?;
        self.load(&id)?;
        Ok(page)
    }
}

const EXCHANGE: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests;
