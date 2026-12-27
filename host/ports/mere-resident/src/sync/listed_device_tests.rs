use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, Profile, SealedProfileStorage};
use dramatis::view::VaultProtectionView;
use personae::{Ed25519Keypair, Ed25519PublicKey, Ed25519Signature, InMemoryProvider, ProfileId};

use super::*;

const GRAPH: [u8; 32] = [0xa1; 32];

pub(crate) fn custody(root: &Path) -> (Arc<dyn ResidentCustody>, PathBuf) {
    custody_over(root, |_| None)
}

/// Custody that names its own wallet folder, as an installed resident's does.
pub(crate) fn rooted_custody(root: &Path) -> (Arc<dyn ResidentCustody>, PathBuf) {
    custody_over(root, |wallet| Some(wallet.to_path_buf()))
}

fn custody_over(
    root: &Path,
    data_root: impl FnOnce(&Path) -> Option<PathBuf>,
) -> (Arc<dyn ResidentCustody>, PathBuf) {
    let master = Ed25519Keypair::from_seed([0xa2; 32]);
    let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
    let wallet = root.join("wallet");
    castellan::custody::os_kek::install_memory_os_kek(&wallet);
    castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "listed test").unwrap();
    let profile = Profile::new(ProfileId("listed".into()), "Listed", master);
    let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0xa4; 32]);
    storage.enroll_passphrase(PASSPHRASE).unwrap();
    storage.save_profile(&profile).unwrap();
    let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        data_root(&wallet),
        VaultProtectionView::OsProtected,
    ));
    mint_device(&host, &wallet);
    (host, wallet)
}

pub(crate) fn mint_device(host: &Arc<dyn ResidentCustody>, wallet: &Path) {
    let persona = PersonaId::for_master(&host.persona_public_key().to_bytes());
    host.device_carrier_key(wallet, persona, Some("test device"), b"mint")
        .unwrap();
}

pub(crate) const PASSPHRASE: &[u8] = b"listed test passphrase";

pub(crate) fn custody_for(
    root: &Path,
    identity: &InMemoryProvider,
) -> (Arc<dyn ResidentCustody>, PathBuf) {
    held_custody(root, identity, false)
}

/// As `custody_for`, with a vault that can lock. Call it before anything else opens `root`.
pub(crate) fn lockable_custody_for(
    root: &Path,
    identity: &InMemoryProvider,
) -> Arc<dyn ResidentCustody> {
    held_custody(root, identity, true).0
}

fn held_custody(
    root: &Path,
    identity: &InMemoryProvider,
    lockable: bool,
) -> (Arc<dyn ResidentCustody>, PathBuf) {
    type Held = Mutex<HashMap<PathBuf, (Arc<dyn ResidentCustody>, PathBuf)>>;
    static HELD: OnceLock<Held> = OnceLock::new();
    let mut held = HELD.get_or_init(Held::default).lock().unwrap();
    let made = held.entry(root.to_path_buf()).or_insert_with(|| {
        let master = Ed25519Keypair::from_seed(identity.master_keypair().to_seed());
        let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
        let wallet = root.join("wallet");
        castellan::custody::os_kek::install_memory_os_kek(&wallet);
        castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "listed test").unwrap();
        let profile = Profile::new(ProfileId("listed".into()), "Listed", master);
        let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0xa4; 32]);
        if lockable {
            storage.enroll_passphrase(PASSPHRASE).unwrap();
        }
        storage.save_profile(&profile).unwrap();
        let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
            IdentityVault::with_profile(storage, profile),
            None,
            VaultProtectionView::OsProtected,
        ));
        mint_device(&host, &wallet);
        (host, wallet)
    });
    made.clone()
}

pub(crate) fn listed_for(
    identity: &InMemoryProvider,
    store_path: &Path,
    graph: [u8; 32],
) -> (Arc<dyn ResidentCustody>, ListedDevice) {
    let (custody, wallet) = custody_for(&store_path.with_extension("custody"), identity);
    let device = ListedDevice::open(Arc::clone(&custody), wallet, graph).unwrap();
    (custody, device)
}

pub(crate) fn publish_elsewhere(host: &Arc<dyn ResidentCustody>, wallet: &Path) {
    let master = host.master_public_key().to_bytes();
    let entry = DeviceEntry {
        label: "mesh".into(),
        author: true,
        carrier: true,
        agree: false,
        services: Vec::new(),
    };
    host.publish_device_entries(
        wallet,
        PersonaId::for_master(&master),
        Some("test device"),
        &[entry],
    )
    .unwrap();
}

#[test]
fn a_graph_opens_listed_and_publishes_its_entries_when_none_are_held() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    let held = |host: &Arc<dyn ResidentCustody>| {
        let master = host.master_public_key().to_bytes();
        host.documents(&wallet, Some(PersonaId::for_master(&master)))
            .unwrap()
            .persona
    };
    assert!(held(&host).is_none(), "nothing published yet");
    let device = ListedDevice::open(host.clone(), wallet.clone(), GRAPH).unwrap();
    assert!(held(&host).is_some(), "opening published the persona's document");
    assert_eq!(device.master(), host.master_public_key().to_bytes());

    let presented = device.documents().unwrap();
    let persona = PersonaDocument::parse_signed(&presented.persona).unwrap();
    let listed = DeviceDocument::parse_signed(persona.document(), &presented.device).unwrap();
    let key = |role| *listed.document().keys(role).get(device.label()).unwrap();
    let carrier = device.carrier().unwrap().public_key().to_bytes();
    assert_eq!(key(Role::Carrier), carrier);
    let writer = device.writer().unwrap();
    assert_eq!(writer.public_key(), key(Role::Author));
    assert_eq!(writer.persona(), Some(device.master()));
    let signature = writer.sign(b"op").unwrap();
    let author = Ed25519PublicKey::from_bytes(&key(Role::Author)).unwrap();
    assert!(author.verify(b"op", &Ed25519Signature::from_bytes(&signature)));
    assert_ne!(carrier, key(Role::Author));

    assert_eq!(device.documents().unwrap(), presented);
}

#[test]
fn a_persona_made_with_words_is_named_by_them_and_acts_through_its_root() {
    use graphshell_host::invitation::Contact;
    use personae::recovery_phrase::RecoveryPhrase;
    let root = tempfile::tempdir().unwrap();
    let wallet = root.path().join("wallet");
    castellan::custody::os_kek::install_memory_os_kek(&wallet);
    let master = Ed25519Keypair::from_seed([0xa2; 32]);
    let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
    castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "listed test").unwrap();
    let profile = Profile::new(ProfileId("first".into()), "First", master);
    let storage = SealedProfileStorage::open_with_key(root.path().join("vault"), [0xa4; 32]);
    storage.save_profile(&profile).unwrap();
    let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        Some(wallet.clone()),
        VaultProtectionView::OsProtected,
    ));
    let words = "legal winner thank year wave sausage worth useful legal winner thank yellow";
    let phrase = RecoveryPhrase::parse(words).unwrap();
    let named = host.seat_persona(&ProfileId("words".into()), "Words", &phrase).unwrap();
    let acting = host.master_public_key().to_bytes();
    assert_eq!(named, phrase.keypair().public_key().to_bytes());
    assert_ne!(named, acting);

    mint_device(&host, &wallet);
    let device = ListedDevice::open(host.clone(), wallet.clone(), GRAPH).unwrap();
    assert_eq!(device.master(), named);
    assert_eq!(device.writer().unwrap().persona(), Some(named));

    let party = crate::resident_mere_coop_identity::ResidentParty::new(host, wallet);
    let contact = Contact::create(&party, &graphshell_host::coop::TERMS).unwrap();
    assert_eq!((contact.persona_key(), contact.root()), (named, acting));
    let sent = serde_json::to_string(&contact).unwrap();
    assert!(contact.same_party(&serde_json::from_str(&sent).unwrap()));
}

#[test]
fn a_listed_graph_stops_when_custody_refuses() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    publish_elsewhere(&host, &wallet);
    ListedDevice::open(host.clone(), wallet.clone(), GRAPH).unwrap();
    host.lock_vault().unwrap();
    let refused = ListedDevice::open(host, wallet, GRAPH);
    assert!(
        matches!(refused, Err(ListedError::Keys(IdentityError::Locked))),
        "{:?}",
        refused.err()
    );
}

#[test]
fn each_graph_has_its_own_label_and_keys() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    publish_elsewhere(&host, &wallet);
    let open = |graph: [u8; 32]| ListedDevice::open(host.clone(), wallet.clone(), graph).unwrap();
    let (first, second) = (open(GRAPH), open([0xa3; 32]));
    assert_ne!(first.label(), second.label());
    let carrier = |device: &ListedDevice| device.carrier().unwrap().public_key().to_bytes();
    assert_ne!(carrier(&first), carrier(&second));
    assert_ne!(
        first.writer().unwrap().public_key(),
        second.writer().unwrap().public_key()
    );
    assert_ne!(
        first.agreement().unwrap().public_key(),
        second.agreement().unwrap().public_key()
    );
}

impl crate::sync::personal_sync_host::PersonalSyncHost {
    pub(crate) async fn open_for(
        identity: &InMemoryProvider,
        config: crate::sync::personal_sync_host::PersonalSyncHostConfig,
    ) -> Result<Self, crate::sync::personal_sync_host::PersonalSyncHostError> {
        let (custody, device) = listed_for(identity, &config.store_path, config.graph);
        Self::open_listed(custody.as_ref(), &device, config).await
    }

    pub(crate) async fn open_for_with_blob_custody(
        identity: &InMemoryProvider,
        config: crate::sync::personal_sync_host::PersonalSyncHostConfig,
        blobs: Arc<transport::BlobStore>,
        authority: transport::BlobReadAuthorizer,
    ) -> Result<Self, crate::sync::personal_sync_host::PersonalSyncHostError> {
        let (custody, device) = listed_for(identity, &config.store_path, config.graph);
        Self::open_listed_with_blob_custody(custody.as_ref(), &device, config, blobs, authority)
            .await
    }
}
