use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use murm_holder::{Dial, DialError, Errand, HolderTarget, Reach, RoundError, push, push_content};
use murm_resolve::{
    Ask, Carrier, Local, LogAddress, Pull, PullError, Resolver, Route, release_alpn,
};
use murm_sync::StreamSyncOutcome;
use murm_sync::sync_lane::SyncLane;
use site_model::address::KnotAddress;
use site_model::clip::MAX_CLIP_BYTES;
use stickleback::edition::{EditionChain, EditionId};
use tokio::runtime::Handle;
use transport::content::HeldContent;
use transport::security::SetupLimits;
use transport::{IrohTransport, PeerID};

use super::{AT_ONCE, HeldHere, Release};
use crate::door::clip_keeping::ClipShelf;
use crate::settings::{OwnerSettings, parse_hex32};
use crate::sync::personal_sync_host::PersonalSyncHost;

const PER_DEVICE: Duration = Duration::from_secs(25);
const ALONE: &str = "no other computer is paired with this one";

/// Clips on the owner's paired devices, and on this one when it holds releases.
pub struct PairedShelf {
    host: Arc<PersonalSyncHost>,
    settings_file: PathBuf,
    here: OnceLock<HeldHere>,
    runtime: Handle,
}

impl PairedShelf {
    pub fn new(host: Arc<PersonalSyncHost>, settings_file: PathBuf) -> Self {
        Self {
            host,
            settings_file,
            here: OnceLock::new(),
            runtime: Handle::current(),
        }
    }

    fn devices(&self) -> Result<Vec<([u8; 32], String)>, String> {
        let settings = OwnerSettings::load(&self.settings_file).map_err(|e| e.to_string())?;
        let paired = settings.sync.map(|sync| sync.paired_devices);
        let named = paired.into_iter().flatten().filter_map(|device| {
            let node = parse_hex32(&device.node_id).ok()?;
            Some((node, device.label))
        });
        Ok(named.collect())
    }
}

impl ClipShelf for PairedShelf {
    fn keep(&self, chain: EditionChain, content: Vec<u8>) -> Result<Vec<String>, String> {
        let content = Arc::new(HeldContent::new(content));
        let left = leave_with_each(&self.host, self.devices()?, &chain, content);
        self.runtime.block_on(left)
    }

    fn read(&self, address: &KnotAddress) -> Result<Release, String> {
        let log = *address
            .log_key()
            .ok_or("only a clip's own link opens here")?;
        let devices = self.devices()?.into_iter().map(|(device, _)| device);
        let here = self.here.get();
        self.runtime.block_on(read_from(
            &self.host,
            here,
            devices.collect(),
            log,
            address.pin,
        ))
    }

    fn also_here(&self, here: HeldHere) {
        let _ = self.here.set(here);
    }
}

struct PairedHolders {
    host: Arc<PersonalSyncHost>,
    devices: Vec<PeerID>,
}

impl Carrier for PairedHolders {
    fn name(&self) -> &'static str {
        "paired device"
    }

    fn routes<'a>(&'a self, _ask: &'a Ask<'a>) -> Local<'a, Vec<Route>> {
        let routes = self.devices.iter().map(|peer| Route {
            label: "a paired device".into(),
            peer: Some(*peer),
            expected: None,
            addr: None,
        });
        let routes = routes.collect();
        Box::pin(async move { routes })
    }

    fn pull<'a>(
        &'a self,
        route: &'a Route,
        _ask: &'a Ask<'a>,
        session: Pull,
    ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
        Box::pin(async move {
            let peer = route.peer.ok_or(PullError::Unusable)?;
            let lane = SyncLane::new(release_alpn(), AT_ONCE, SetupLimits::default());
            Ok(lane
                .dial_native(self.host.stage_transport(), peer, session)
                .await?)
        })
    }
}

/// Reads one log and the chosen edition's content from whichever own computer has it.
pub(super) async fn read_from(
    host: &Arc<PersonalSyncHost>,
    here: Option<&HeldHere>,
    devices: Vec<[u8; 32]>,
    log: [u8; 32],
    edition: Option<[u8; 32]>,
) -> Result<Release, String> {
    if let Some(here) = here
        && let Some(release) = here.read(log, edition.map(EditionId)).await
    {
        return Ok(release);
    }
    let devices: Vec<_> = devices
        .iter()
        .filter(|device| host.is_own_device(device))
        .filter_map(|device| PeerID::from_bytes(device).ok())
        .collect();
    if devices.is_empty() {
        return Err(ALONE.into());
    }
    let asked = devices.into_iter().map(async |device| {
        let resolver = Resolver::new().with(PairedHolders {
            host: host.clone(),
            devices: vec![device],
        });
        let mut address = LogAddress::new(log, "");
        address.pin = edition;
        let read = async {
            let found = resolver.resolve(&address, &[]).await.ok()?;
            let digest = found.selected.body.content.digest();
            let content = resolver.content(log, digest, &[], MAX_CLIP_BYTES as u64);
            Some((found.chain, content.await.ok()?))
        };
        tokio::time::timeout(PER_DEVICE, read).await.ok()?
    });
    let mut asked: futures_util::stream::FuturesUnordered<_> = asked.collect();
    while let Some(answer) = futures_util::StreamExt::next(&mut asked).await {
        if let Some(release) = answer {
            return Ok(release);
        }
    }
    Err("none of your other computers that answered has it".into())
}

struct Paired<'c> {
    carrier: &'c IrohTransport,
    unreached: RefCell<Option<String>>,
}

impl Dial for Paired<'_> {
    fn name(&self) -> &'static str {
        "paired device"
    }

    fn handles(&self, reach: &Reach) -> bool {
        matches!(reach, Reach::Peer(_))
    }

    fn run<'a>(
        &'a self,
        target: &'a HolderTarget,
        _key: [u8; 32],
        errand: Errand,
    ) -> Local<'a, Result<(), DialError>> {
        Box::pin(async move {
            let Reach::Peer(peer) = target.reach else {
                return Err(DialError::NoCarrier);
            };
            SyncLane::new(release_alpn(), AT_ONCE, SetupLimits::default())
                .dial_native(self.carrier, peer, errand)
                .await
                .inspect_err(|error| {
                    self.unreached.replace(Some(error.to_string()));
                })?;
            Ok(())
        })
    }
}

pub(super) async fn leave_with_each(
    host: &PersonalSyncHost,
    mut devices: Vec<([u8; 32], String)>,
    chain: &EditionChain,
    content: Arc<HeldContent>,
) -> Result<Vec<String>, String> {
    devices.retain(|(device, _)| host.is_own_device(device));
    if devices.is_empty() {
        return Err(ALONE.into());
    }
    let asked = devices.into_iter().map(async |(device, label)| {
        let left = leave_with(host, device, chain, content.clone());
        let left = tokio::time::timeout(PER_DEVICE, left)
            .await
            .unwrap_or_else(|_| Err("that computer did not answer in time".into()));
        let label = match label.trim() {
            "" => "another computer".to_owned(),
            named => named.to_owned(),
        };
        left.map(|()| label.clone())
            .map_err(|problem| format!("{label}: {problem}"))
    });
    let mut kept = Vec::new();
    let mut problems = Vec::new();
    for answer in futures_util::future::join_all(asked).await {
        match answer {
            Ok(label) => kept.push(label),
            Err(problem) => problems.push(problem),
        }
    }
    if kept.is_empty() {
        return Err(problems.join("; "));
    }
    Ok(kept)
}

/// Leaves one log and its current content with a paired device that holds releases.
pub async fn leave_with(
    host: &PersonalSyncHost,
    device: [u8; 32],
    chain: &EditionChain,
    content: Arc<HeldContent>,
) -> Result<(), String> {
    if !host.is_own_device(&device) {
        return Err("that computer is not paired with this one".into());
    }
    let peer = PeerID::from_bytes(&device).map_err(|error| error.to_string())?;
    let target = [HolderTarget {
        holder: peer,
        reach: Reach::Peer(peer),
    }];
    let dialer = Paired {
        carrier: host.stage_transport(),
        unreached: RefCell::default(),
    };
    let log = *chain.key();
    let done = |rounds: Vec<murm_holder::Round>| {
        rounds
            .into_iter()
            .next()
            .map_or(Err("nothing was sent".to_owned()), |round| {
                round.result.map_err(|error| in_words(&error, &dialer))
            })
    };
    done(push(chain, log, &target, &[&dialer]).await)?;
    done(push_content(&content, log, &target, &[&dialer]).await)
}

fn in_words(error: &RoundError, dialer: &Paired<'_>) -> String {
    match dialer.unreached.take() {
        Some(reason) => {
            tracing::info!(%reason, "a paired device did not take a log");
            "that computer did not answer, or it does not keep clips".into()
        },
        None => {
            tracing::info!(%error, "a paired device refused a log");
            "that computer has no room for this, or it is too large for it".into()
        },
    }
}
