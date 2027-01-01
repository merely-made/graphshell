use dramatis_resident::custody_host::ResidentCustody;
use graphshell_host::coop::{hex, now_ms};
use graphshell_host::invitation::{Card, Contact, Invitation, InvitationParty, InvitationTerms};
use mere_overmap::owner_window::{Focus, RemoteStatus, SavedGraph, SearchHit};
use pandect::{DomainId, MereId, MereRecord, SessionId};
use personae::PersonaId;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::sync::Mutex;
use transport::{IrohTransport, Transport};

use crate::{
    resident_mere::MereRoutes, resident_mere_coop_identity::OwnerIdentity,
    resident_reservoir::ResidentReservoir,
};
mod network;

pub(crate) const TERMS: InvitationTerms = InvitationTerms {
    domain: "mere.graphshell",
    label: "remote-search",
    network_label: b"djinn/mere-search/v1",
    path_root: "/services/projection/djinn/mere-search",
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Handoff {
    domain: DomainId,
    invitation: Invitation,
    card: Card,
}

impl Handoff {
    fn check(&self) -> Result<(), String> {
        self.card.check(&TERMS, &self.invitation)?;
        let i = &self.invitation;
        if i.write
            || i.query.is_some()
            || i.session != MereId::derive(PersonaId::for_master(&i.owner.persona_key()), &self.domain).0
        {
            return Err("This is not a read invitation for this mere.".into());
        }
        i.guest_access(i.guest.peer(), false, false, now_ms())?;
        Ok(())
    }
    fn key(&self) -> String {
        hex(&self.invitation.grant.certificate.id().0)
    }
    fn label(&self) -> String {
        format!(
            "{} · {}",
            self.domain,
            &hex(&self.invitation.owner.persona_key())[..10]
        )
    }
    fn focus(&self, graph: Option<SessionId>) -> Focus {
        Focus {
            domain: Some(self.domain.clone()),
            mere_id: Some(MereId(self.invitation.session)),
            graph,
        }
    }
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

pub struct RemoteSearch {
    routes: MereRoutes,
    reader: Arc<dyn Fn() -> Option<ResidentReservoir> + Send + Sync>,
    custody: Arc<dyn ResidentCustody>,
    wallet: PathBuf,
    named: [u8; 32],
    root: PathBuf,
    listener: Mutex<Option<Listener>>,
    bind: transport::BindIps,
}
impl RemoteSearch {
    pub fn new(
        routes: MereRoutes,
        reader: impl Fn() -> Option<ResidentReservoir> + Send + Sync + 'static,
        custody: Arc<dyn ResidentCustody>,
        root: &Path,
        bind: transport::BindIps,
    ) -> Arc<Self> {
        let named = custody.persona_public_key().to_bytes();
        Arc::new(Self {
            routes,
            reader: Arc::new(reader),
            wallet: crate::resident_mere_coop_identity::wallet_root(custody.as_ref(), root),
            custody,
            named,
            root: root.join("remote-search").join(hex(&named)),
            listener: Mutex::new(None),
            bind,
        })
    }
    fn party(&self) -> crate::resident_mere_coop_identity::ResidentParty {
        crate::resident_mere_coop_identity::ResidentParty::new(self.custody.clone(), self.wallet.clone())
    }
    fn current(&self) -> Result<(), String> {
        if self.custody.is_locked()
            || self.custody.persona_public_key().to_bytes() != self.named
            || self.routes.persona() != PersonaId::for_master(&self.named)
            || (self.reader)().is_none_or(|r| r.persona() != self.routes.persona())
        {
            return Err("The reservoir is locked or has changed.".into());
        }
        Ok(())
    }
    async fn record(&self, focus: &Focus) -> Result<MereRecord, String> {
        self.current()?;
        (self.reader)()
            .ok_or("Reservoir unavailable.")?
            .meres()
            .await?
            .into_iter()
            .find(|r| {
                r.persona == PersonaId::for_master(&self.named) && focus.matches(&r.domain, r.id)
            })
            .ok_or_else(|| "The invited mere is unavailable.".into())
    }
    fn path(&self, directory: &str, key: &str) -> Result<PathBuf, String> {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid invitation.".into());
        }
        Ok(self.root.join(directory).join(key))
    }
    /// The newest lists of machines held here: this person's own, and those that came with
    /// invitations. An invitation can bring word that a machine in another one is gone.
    fn lists(&self) -> BTreeSet<String> {
        let own = PersonaId::for_master(&self.named);
        let own = self.custody.documents(&self.wallet, Some(own)).ok().and_then(|held| held.persona);
        let brought = ["issued", "received"].into_iter().flat_map(|directory| {
            let files = std::fs::read_dir(self.root.join(directory)).into_iter().flatten().flatten();
            files.filter_map(|file| {
                let held: serde_json::Value = serde_json::from_slice(&read_bounded(&file.path()).ok()?).ok()?;
                let list = |party: &str| {
                    Some(held.pointer(&format!("/invitation/{party}/persona"))?.as_str()?.to_owned())
                };
                Some([list("owner"), list("guest")])
            })
        });
        own.into_iter().chain(brought.flatten().flatten()).collect()
    }
    fn load(&self, directory: &str, key: &str) -> Result<Handoff, String> {
        self.load_heard(directory, key, &self.lists())
    }
    fn load_heard(&self, directory: &str, key: &str, lists: &BTreeSet<String>) -> Result<Handoff, String> {
        self.current()?;
        let path = self.path(directory, key)?;
        let bytes = read_bounded(&path).map_err(|_| "Invitation unavailable or withdrawn.")?;
        let h: Handoff = decode(&bytes)?;
        h.check()?;
        h.invitation.heard(lists)?;
        let party = if directory == "issued" {
            h.invitation.owner.persona_key()
        } else {
            h.invitation.guest.persona_key()
        };
        if h.key() != key || party != self.named {
            return Err("Invitation belongs to another persona.".into());
        }
        Ok(h)
    }
    fn put(&self, directory: &str, h: &Handoff) -> Result<(), String> {
        self.current()?;
        let path = self.path(directory, &h.key())?;
        let update = path.exists();
        if update {
            let previous = self.load(directory, &h.key())?;
            // An already imported grant can bring word of another machine's removal.
            // Never replace that list with a replay, or revive a withdrawn local grant.
            if directory != "received" || !newer_owner(&previous, h)? {
                return Ok(());
            }
        }
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut staged =
            tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut staged, h).map_err(|e| e.to_string())?;
        if update {
            staged.persist(&path).map_err(|e| e.to_string())?;
        } else {
            staged.persist_noclobber(&path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn invitations(&self, directory: &str) -> Vec<(String, Handoff)> {
        let Ok(files) = std::fs::read_dir(self.root.join(directory)) else {
            return Vec::new();
        };
        let lists = self.lists();
        files
            .flatten()
            .filter_map(|file| {
                let key = file.file_name().to_str()?.to_owned();
                let handoff = self.load_heard(directory, &key, &lists).ok()?;
                Some((key, handoff))
            })
            .collect()
    }
    /// Count all outstanding files conservatively, including grants not
    /// usable while offline. An unreadable file is not proof of no readers.
    pub fn possible_readers(&self)->Result<std::collections::BTreeMap<uuid::Uuid, BTreeSet<String>>,String>{
        let mut readers=std::collections::BTreeMap::<_,BTreeSet<String>>::new();
        let dir=match std::fs::read_dir(self.root.join("issued")){
            Ok(files)=>files,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(readers),
            Err(_)=>return Err("Unable to check search invitations.".into()),
        };
        for file in dir{
            let path=file.map_err(|_|"Unable to check search invitations.")?.path();
            let bytes=read_bounded(&path).map_err(|_|"Cannot verify the audience of a search invitation.")?;
            let handoff:Handoff=decode(&bytes)?;
            readers.entry(handoff.invitation.session).or_default().insert(hex(&handoff.invitation.guest.persona_key()));
        }
        Ok(readers)
    }
    pub async fn status(&self) -> RemoteStatus {
        if self.current().is_err() {
            return RemoteStatus::default();
        }
        let mut sources = Vec::new();
        let mut addresses = std::collections::BTreeMap::new();
        let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
        for (key, h) in self.invitations("received") {
            groups
                .entry(hex(&h.invitation.owner.peer()))
                .or_default()
                .push(h.domain.to_string());
            addresses.insert(key.clone(), h.focus(None));
            sources.push((key, h.label()));
        }
        let mut issued = self
            .invitations("issued")
            .into_iter()
            .map(|(key, h)| {
                let label = format!("{} · {}", h.domain, &hex(&h.invitation.guest.persona_key())[..10]);
                (key, label)
            })
            .collect::<Vec<_>>();
        for rows in [&mut sources, &mut issued] {
            rows.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        }
        let reservoirs = groups
            .into_iter()
            .map(|(id, mut names)| {
                names.sort();
                names.dedup();
                let label = format!("{} · {}", names.join(", "), &id[..10]);
                (id, label)
            })
            .collect();
        RemoteStatus {
            available: true,
            enabled: self.listener.lock().await.is_some(),
            sources,
            addresses,
            reservoirs,
            issued,
        }
    }
    pub fn contact(&self) -> Result<Vec<u8>, String> {
        self.current()?;
        serde_json::to_vec_pretty(&Contact::create(&self.party(), &TERMS)?)
            .map_err(|e| e.to_string())
    }
    pub fn import(&self, bytes: &[u8]) -> Result<(), String> {
        let h: Handoff = decode(bytes)?;
        h.check()?;
        if h.invitation.guest.persona_key() != self.named {
            return Err("Invitation was issued to another persona.".into());
        }
        h.invitation.heard(&self.lists())?;
        self.put("received", &h)
    }
    pub async fn issue(&self, focus: &Focus, contact: &[u8]) -> Result<Vec<u8>, String> {
        let row = self.record(focus).await?;
        self.routes.owner_saved_graph(&row, focus.graph).await?;
        let guest: Contact = decode(contact)?;
        guest.check(&TERMS)?;
        let listener = self.listener.lock().await;
        let t = &listener
            .as_ref()
            .ok_or("Enable remote search before inviting a reader.")?
            .transport;
        let identity = OwnerIdentity::for_search(self.custody.clone(), self.wallet.clone(), row.id.0)?;
        guest.heard_all(self.lists().iter().map(String::as_str))?;
        // D28: the certificate binds a guest carrier, not every device of that person.
        // Reuse it unchanged. The transport ticket and the owner's list can be newer.
        let previous = self.invitations("issued").into_iter().map(|(_, h)| h.invitation)
            .filter(|i| i.session == row.id.0 && i.guest.same_party(&guest))
            .max_by_key(|i| i.grant.certificate.expires_at_ms);
        let reused = previous.is_some();
        let invitation = if let Some(mut held) = previous {
            let docs = self.custody.documents(&self.wallet, Some(self.routes.persona()))
                .map_err(|error| error.to_string())?;
            let (list, device) = graphshell_host::invitation::this_device(docs.persona, docs.devices, docs.tag)?;
            let owner = Contact::from_documents(TERMS.label, list, device)?;
            if !owner.same_party(&held.owner) {
                return Err("This invitation belongs to another machine.".into());
            }
            held.owner = owner;
            held
        } else {
            let now = now_ms();
            Invitation::issue(
                &identity, &TERMS, row.id.0, guest, false, now, now + 7 * 24 * 60 * 60 * 1000,
            )?
        };
        let card = Card {
            version: graphshell_host::invitation::VERSION,
            session: row.id.0,
            owner: invitation.owner.clone(),
            ticket: t.ticket().await.map_err(|e| e.to_string())?,
        };
        let h = Handoff {
            domain: row.domain,
            invitation,
            card,
        };
        h.check()?;
        h.invitation.heard(&self.lists())?;
        if !identity.current() {
            return Err("Custody changed while issuing the invitation.".into());
        }
        if reused {
            // A withdrawal racing the ticket refresh must never recreate a grant.
            self.load("issued", &h.key())?;
        } else {
            self.put("issued", &h)?;
        }
        serde_json::to_vec_pretty(&h).map_err(|e| e.to_string())
    }
    pub fn withdraw(&self, key: &str) -> Result<(), String> {
        self.current()?;
        std::fs::remove_file(self.path("issued", key)?).map_err(|e| e.to_string())
    }
    pub async fn resume(self: &Arc<Self>) -> Result<(), String> {
        if self.root.join("enabled").is_file() {
            self.enable(true).await?;
        }
        Ok(())
    }
    pub async fn enable(self: &Arc<Self>, enabled: bool) -> Result<(), String> {
        self.current()?;
        let mut listener = self.listener.lock().await;
        let marker = self.root.join("enabled");
        if !enabled {
            if marker.exists() {
                std::fs::remove_file(marker).map_err(|e| e.to_string())?;
            }
            if let Some(stopped) = listener.take() {
                stopped.task.abort();
                stopped.transport.close().await.map_err(|e| e.to_string())?;
            }
        } else if listener.is_none() {
            let t = Arc::new(network::bind(self, true).await?);
            let port = t
                .bound_sockets()
                .into_iter()
                .find(|s| s.is_ipv4())
                .ok_or("The listener has no IPv4 socket.")?
                .port();
            std::fs::create_dir_all(&self.root)
                .and_then(|()| std::fs::write(self.root.join("port"), port.to_string()))
                .and_then(|()| std::fs::write(marker, b"1"))
                .map_err(|e| e.to_string())?;
            let task = tokio::spawn(network::listen(Arc::downgrade(self), t.clone()));
            *listener = Some(Listener { transport: t, task });
        }
        Ok(())
    }
    pub async fn search(&self, key: &str, query: String) -> Result<Vec<SearchHit>, String> {
        if query.trim().is_empty() || query.len() > 4096 {
            return Err("Enter a query of at most 4096 bytes.".into());
        }
        let h = self.load("received", key)?;
        let response = network::ask(self, &h, network::Read::Search(query)).await?;
        self.load("received", key)?;
        match response {
            network::Reading::Matches(rows)
                if rows
                    .iter()
                    .all(|r| r.focus.graph.is_some() && r.focus == h.focus(r.focus.graph)) =>
            {
                Ok(rows)
            },
            _ => Err("Invalid response from the invited mere.".into()),
        }
    }
    pub async fn search_reservoir(
        &self,
        reservoir: &str,
        query: &str,
    ) -> Result<Vec<(String, SearchHit)>, String> {
        let mut hits = Vec::new();
        let mut read = std::collections::BTreeSet::new();
        let mut unavailable = None;
        for (key, h) in self.invitations("received") {
            if hex(&h.invitation.owner.peer()) != reservoir || read.contains(&h.invitation.session)
            {
                continue;
            }
            match self.search(&key, query.to_owned()).await {
                Ok(rows) => {
                    read.insert(h.invitation.session);
                    hits.extend(rows.into_iter().map(|r| (key.clone(), r)));
                },
                Err(e) => {
                    unavailable = Some(e);
                },
            }
        }
        if read.is_empty() {
            return Err(
                unavailable.unwrap_or_else(|| "No current invitation for this reservoir.".into())
            );
        }
        Ok(hits)
    }
    pub async fn verify(&self, key: &str) -> Result<(), String> {
        let h = self.load("received", key)?;
        match network::ask(self, &h, network::Read::Check).await? {
            network::Reading::Current => Ok(()),
            _ => Err("Invalid invitation response.".into()),
        }
    }
    pub async fn graph(&self, key: &str, focus: &Focus) -> Result<SavedGraph, String> {
        let h = self.load("received", key)?;
        if *focus != h.focus(focus.graph) {
            return Err("The invitation names another mere.".into());
        }
        let response = network::ask(self, &h, network::Read::Session(focus.graph)).await?;
        self.load("received", key)?;
        match response {
            network::Reading::Graph(g) if focus.graph.is_none() || focus.graph == g.selected => {
                Ok(g)
            },
            _ => Err("The invited session changed.".into()),
        }
    }
}
fn newer_owner(previous: &Handoff, received: &Handoff) -> Result<bool, String> {
    use insigne::document::persona::PersonaDocument;
    let before = &previous.invitation;
    let after = &received.invitation;
    if !before.owner.same_party(&after.owner) || !before.guest.same_party(&after.guest) {
        return Err("The invitation names a different machine.".into());
    }
    let list = |contact: &Contact| PersonaDocument::parse_signed(contact.documents().0)
        .map_err(|error| error.to_string());
    list(&after.owner)?.replaces(&list(&before.owner)?).map_err(|error| error.to_string())
}

fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(65537).read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > 65536 {
        return Err("Invitation or contact is too large.".into());
    }
    serde_json::from_slice(bytes).map_err(|e| format!("Invalid invitation or contact: {e}"))
}
