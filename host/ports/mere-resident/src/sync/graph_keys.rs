use std::path::{Path, PathBuf};
use std::sync::Arc;

use personae::{DeviceAgreement, IdentityProvider, SealedRecordStorage};
use stickleback::{
    DataKeyring, GroupPrekeyBundle, GroupRecipientId, GroupSession, GroupSessionDispatch,
    GroupSessionError, GroupSessionId, Writer,
};

use incipit_session::personal_sync::{
    GraphWriters, KeyAgreementEvent, KeyAgreementStep, PersonalGraphEvent, SyncRoster,
};

const SESSION_STORAGE_CONTEXT: &str = "graphshell.personal-graph.group-session.storage.v1";

const SESSION_IDENTITY_CONTEXT: &[u8] = b"graphshell.personal-graph.group-session/v1/";

#[derive(Debug, thiserror::Error)]
pub enum GraphKeyError {
    #[error(transparent)]
    Identity(#[from] personae::IdentityError),
    #[error("group session failed: {0}")]
    Session(String),
    #[error("this device is not yet a member of the graph's key group")]
    NotAMember,
    #[error("the graph's key group already exists on this device")]
    AlreadyCreated,
}

impl From<stickleback::GroupSessionError> for GraphKeyError {
    fn from(error: stickleback::GroupSessionError) -> Self {
        Self::Session(error.to_string())
    }
}

fn session_record(graph: [u8; 32]) -> PathBuf {
    PathBuf::from("graphshell/group-sessions").join(format!("{}.session", hex(&graph)))
}

pub struct OpenedKeyGroup {
    pub group: GraphKeyGroup,
    pub publish: Option<GroupPrekeyBundle>,
}

pub struct GraphKeyGroup {
    session: GroupSession,
    storage: SealedRecordStorage,
    record: PathBuf,
    bundle: Vec<u8>,
}

impl GraphKeyGroup {
    #[cfg(test)]
    pub fn open<P: IdentityProvider + ?Sized>(
        identity: &P,
        graph: [u8; 32],
        root: &Path,
    ) -> Result<OpenedKeyGroup, GraphKeyError> {
        let storage = SealedRecordStorage::open_with_key(root, storage_key(identity, graph)?);
        Self::open_with(storage, graph, || {
            GroupSession::new(GroupSessionId(graph), &BorrowedProvider(identity))
        })
    }

    pub fn open_existing<P: IdentityProvider + ?Sized>(
        identity: &P,
        graph: [u8; 32],
        root: &Path,
    ) -> Result<Option<Self>, GraphKeyError> {
        if !root.exists() {
            return Ok(None);
        }
        let storage = SealedRecordStorage::open_with_key(root, storage_key(identity, graph)?);
        Ok(Self::load(storage, graph)?.ok())
    }

    pub fn open_listed(
        writer: &Writer,
        agreement: &DeviceAgreement,
        graph: [u8; 32],
        root: &Path,
    ) -> Result<OpenedKeyGroup, GraphKeyError> {
        let key = blake3::derive_key(SESSION_STORAGE_CONTEXT, &*agreement.secret());
        let storage = SealedRecordStorage::open_with_key(root, key);
        Self::open_with(storage, graph, || {
            GroupSession::new_listed(GroupSessionId(graph), writer)
        })
    }

    fn load(
        storage: SealedRecordStorage,
        graph: [u8; 32],
    ) -> Result<Result<Self, SealedRecordStorage>, GraphKeyError> {
        let record = session_record(graph);
        let Some(bytes) = storage.load_record::<Vec<u8>>(&record)? else {
            return Ok(Err(storage));
        };
        let bundle = storage
            .load_record::<Vec<u8>>(&record.with_extension("prekey"))?
            .unwrap_or_default();
        Ok(Ok(Self {
            session: GroupSession::from_bytes(&bytes)?,
            storage,
            record,
            bundle,
        }))
    }

    fn open_with(
        storage: SealedRecordStorage,
        graph: [u8; 32],
        create: impl FnOnce() -> Result<(GroupSession, GroupPrekeyBundle), GroupSessionError>,
    ) -> Result<OpenedKeyGroup, GraphKeyError> {
        let storage = match Self::load(storage, graph)? {
            Ok(group) => {
                return Ok(OpenedKeyGroup {
                    group,
                    publish: None,
                });
            },
            Err(storage) => storage,
        };
        let record = session_record(graph);
        let bundle_record = record.with_extension("prekey");
        let (session, bundle) = create()?;
        let bundle_bytes = bundle.to_bytes()?;
        let group = Self {
            session,
            storage,
            record,
            bundle: bundle_bytes.clone(),
        };
        group.persist()?;
        group.storage.save_record(&bundle_record, &bundle_bytes)?;
        Ok(OpenedKeyGroup {
            group,
            publish: Some(bundle),
        })
    }

    pub fn published_bundle(&self) -> &[u8] {
        &self.bundle
    }

    pub fn member(&self) -> GroupRecipientId {
        self.session.member()
    }

    pub(crate) fn has_member(&self, member: GroupRecipientId) -> Result<bool, GraphKeyError> {
        Ok(self.session.members()?.contains(&member))
    }

    pub(crate) fn checkpoint(&self) -> Result<Vec<u8>, GraphKeyError> {
        Ok(self.session.to_bytes()?)
    }

    pub(crate) fn restore(&mut self, checkpoint: &[u8]) -> Result<(), GraphKeyError> {
        self.session = GroupSession::from_bytes(checkpoint)?;
        self.persist()
    }

    pub fn members(&self) -> Result<Vec<GroupRecipientId>, GraphKeyError> {
        Ok(self.session.members()?.into_iter().collect())
    }

    pub fn is_keyed(&self) -> bool {
        self.session.current_epoch().is_some()
    }

    pub fn keyring(&self) -> Result<Option<Arc<DataKeyring>>, GraphKeyError> {
        if !self.is_keyed() {
            return Ok(None);
        }
        let state = self.session.data_keyring_state()?;
        Ok(Some(Arc::new(DataKeyring::from_bytes(&state).map_err(
            |error| GraphKeyError::Session(error.to_string()),
        )?)))
    }

    pub fn create(&mut self) -> Result<PersonalGraphEvent, GraphKeyError> {
        if !self.session.members()?.is_empty() {
            return Err(GraphKeyError::AlreadyCreated);
        }
        let dispatch = self.session.create(&[self.session.member()])?;
        self.persist()?;
        dispatch_event(&dispatch)
    }

    pub fn add(&mut self, member: GroupRecipientId) -> Result<PersonalGraphEvent, GraphKeyError> {
        if !self.is_keyed() {
            return Err(GraphKeyError::NotAMember);
        }
        let dispatch = self.session.add(member)?;
        self.persist()?;
        dispatch_event(&dispatch)
    }

    pub fn remove_and_rotate(
        &mut self,
        member: GroupRecipientId,
    ) -> Result<Vec<PersonalGraphEvent>, GraphKeyError> {
        if !self.is_keyed() {
            return Err(GraphKeyError::NotAMember);
        }
        let removed = self.session.remove(member)?;
        let rotated = self.session.update()?;
        self.persist()?;
        Ok(vec![dispatch_event(&removed)?, dispatch_event(&rotated)?])
    }

    pub fn absorb(&mut self, steps: &[KeyAgreementStep]) -> Result<AbsorbReport, GraphKeyError> {
        self.absorb_where(steps, &GraphWriters::default(), |_| true)
    }

    pub fn absorb_admitted(
        &mut self,
        steps: &[KeyAgreementStep],
        roster: &SyncRoster,
        writers: &GraphWriters,
    ) -> Result<AbsorbReport, GraphKeyError> {
        self.absorb_where(steps, writers, |root| roster.admits(root))
    }

    fn absorb_where(
        &mut self,
        steps: &[KeyAgreementStep],
        writers: &GraphWriters,
        admits: impl Fn(&[u8; 32]) -> bool,
    ) -> Result<AbsorbReport, GraphKeyError> {
        let mut report = AbsorbReport::default();
        for step in steps {
            match &step.step {
                KeyAgreementEvent::Prekey(bundle) => {
                    let Ok(bundle) = GroupPrekeyBundle::from_bytes(bundle) else {
                        report.unreadable += 1;
                        continue;
                    };
                    let listed = match bundle.listed_seat() {
                        Ok(listed) => listed.is_some(),
                        Err(_) => {
                            report.unreadable += 1;
                            continue;
                        },
                    };
                    let Some(root) = super::graph_seats::seat_root(&bundle, writers) else {
                        if listed {
                            report.ineligible += 1;
                        } else {
                            report.unreadable += 1;
                        }
                        continue;
                    };
                    if !admits(&root) {
                        report.ineligible += 1;
                        continue;
                    }
                    if bundle.recipient == self.session.member() {
                        continue;
                    }
                    let registered = if listed {
                        self.session.register_listed_prekey(&bundle, root)
                    } else {
                        self.session.register_prekey(&bundle)
                    };
                    match registered {
                        Ok(()) => report.registered.push(bundle.recipient),
                        Err(_) => report.unreadable += 1,
                    }
                },
                KeyAgreementEvent::Dispatch(bytes) => {
                    let Ok(dispatch) = decode_dispatch(bytes) else {
                        report.unreadable += 1;
                        continue;
                    };
                    let direct = dispatch.direct_for(self.session.member());
                    match self
                        .session
                        .process(step.author_root, &dispatch.control, direct)
                    {
                        Ok(processed) => report.installed += processed.installed_epochs.len(),
                        Err(_) => report.skipped += 1,
                    }
                },
            }
        }
        self.persist()?;
        Ok(report)
    }

    fn persist(&self) -> Result<(), GraphKeyError> {
        let bytes = self.session.to_bytes()?;
        self.storage.save_record(&self.record, &bytes)?;
        Ok(())
    }
}

pub fn recipient_for_root(steps: &[KeyAgreementStep], root: [u8; 32]) -> Option<GroupRecipientId> {
    steps.iter().rev().find_map(|step| {
        let KeyAgreementEvent::Prekey(bundle) = &step.step else {
            return None;
        };
        let bundle = GroupPrekeyBundle::from_bytes(bundle).ok()?;
        (bundle.personae_root().ok()? == root).then_some(bundle.recipient)
    })
}

pub fn root_for_recipient(
    steps: &[KeyAgreementStep],
    recipient: GroupRecipientId,
) -> Option<[u8; 32]> {
    steps.iter().rev().find_map(|step| {
        let KeyAgreementEvent::Prekey(bundle) = &step.step else {
            return None;
        };
        let bundle = GroupPrekeyBundle::from_bytes(bundle).ok()?;
        (bundle.recipient == recipient).then(|| bundle.personae_root().ok())?
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbsorbReport {
    pub registered: Vec<GroupRecipientId>,
    pub installed: usize,
    pub skipped: usize,
    pub unreadable: usize,
    pub ineligible: usize,
}

fn dispatch_event(dispatch: &GroupSessionDispatch) -> Result<PersonalGraphEvent, GraphKeyError> {
    let bytes = p2panda_core::cbor::encode_cbor(dispatch)
        .map_err(|error| GraphKeyError::Session(error.to_string()))?;
    Ok(PersonalGraphEvent::GroupDispatch { dispatch: bytes })
}

fn decode_dispatch(bytes: &[u8]) -> Result<GroupSessionDispatch, GraphKeyError> {
    p2panda_core::cbor::decode_cbor_strict(bytes)
        .map_err(|error| GraphKeyError::Session(error.to_string()))
}

#[cfg(test)]
struct BorrowedProvider<'a, P: ?Sized>(&'a P);

#[cfg(test)]
impl<P: IdentityProvider + ?Sized> IdentityProvider for BorrowedProvider<'_, P> {
    fn master_public_key(&self) -> personae::Ed25519PublicKey {
        self.0.master_public_key()
    }

    fn derive_keypair(
        &self,
        salt: &[u8],
    ) -> Result<personae::Ed25519Keypair, personae::IdentityError> {
        self.0.derive_keypair(salt)
    }

    fn attest_derived_key(
        &self,
        salt: &[u8],
    ) -> Result<insigne::DerivedKeyAttestation, personae::IdentityError> {
        self.0.attest_derived_key(salt)
    }
}

fn storage_key<P: IdentityProvider + ?Sized>(
    identity: &P,
    graph: [u8; 32],
) -> Result<[u8; 32], GraphKeyError> {
    let mut salt = Vec::with_capacity(SESSION_IDENTITY_CONTEXT.len() + 32);
    salt.extend_from_slice(SESSION_IDENTITY_CONTEXT);
    salt.extend_from_slice(&graph);
    let secret = identity.derive_secret(&salt)?;
    Ok(blake3::derive_key(SESSION_STORAGE_CONTEXT, &*secret))
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use personae::{IdentityProvider, InMemoryProvider};

    const GRAPH: [u8; 32] = [0x9c; 32];

    fn open_device(seed: u8, dir: &Path) -> (InMemoryProvider, OpenedKeyGroup) {
        let identity = InMemoryProvider::from_seed([seed; 32]);
        let opened = GraphKeyGroup::open(&identity, GRAPH, dir).unwrap();
        (identity, opened)
    }

    #[test]
    fn a_second_device_becomes_readable_through_lane_events_alone() {
        let owner_dir = tempfile::tempdir().unwrap();
        let sibling_dir = tempfile::tempdir().unwrap();
        let (_owner_identity, owner_opened) = open_device(0x9d, owner_dir.path());
        let (_sibling_identity, sibling_opened) = open_device(0x9e, sibling_dir.path());
        let mut owner = owner_opened.group;
        let mut sibling = sibling_opened.group;

        assert!(!owner.is_keyed());
        assert!(!sibling.is_keyed());
        assert!(owner.keyring().unwrap().is_none());

        let sibling_prekey = sibling_opened
            .publish
            .expect("a new session must publish a pre-key or it can never be added");
        let owner_prekey = owner_opened
            .publish
            .expect("the creator publishes too: a member cannot process control frames from a                      device whose pre-key it has never registered");

        let created = owner.create().unwrap();
        assert!(
            owner.is_keyed(),
            "the creator can read from the moment it creates"
        );
        assert!(owner.keyring().unwrap().is_some());

        let published = PersonalGraphEvent::PublishPrekey {
            bundle: sibling_prekey.to_bytes().unwrap(),
        };
        let report = owner
            .absorb(&[step(&_sibling_identity, &published)])
            .unwrap();
        assert_eq!(report.registered, vec![sibling.member()]);

        let added = owner.add(sibling.member()).unwrap();

        let owner_published = PersonalGraphEvent::PublishPrekey {
            bundle: owner_prekey.to_bytes().unwrap(),
        };
        let learned = sibling
            .absorb(&[
                step(&_owner_identity, &owner_published),
                step(&_owner_identity, &created),
                step(&_owner_identity, &added),
            ])
            .unwrap();
        assert!(learned.installed > 0, "the sibling learned an epoch");
        assert!(sibling.is_keyed(), "and can now read sealed operations");
        assert!(sibling.keyring().unwrap().is_some());
    }

    #[test]
    fn removing_a_device_also_turns_the_epoch() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let (_owner_identity, owner_opened) = open_device(0x9f, dir.path());
        let (_sibling_identity, sibling_opened) = open_device(0xa0, other.path());
        let mut owner = owner_opened.group;
        let sibling = sibling_opened.group;

        owner.create().unwrap();
        let published = PersonalGraphEvent::PublishPrekey {
            bundle: sibling_opened.publish.unwrap().to_bytes().unwrap(),
        };
        owner
            .absorb(&[step(&_sibling_identity, &published)])
            .unwrap();
        owner.add(sibling.member()).unwrap();
        let before = owner.session.current_epoch();

        let events = owner.remove_and_rotate(sibling.member()).unwrap();
        assert_eq!(
            events.len(),
            2,
            "a removal and a rotation, not just a removal"
        );
        assert_ne!(
            owner.session.current_epoch(),
            before,
            "the epoch must turn, or the departed device still reads new writes"
        );
    }

    #[test]
    fn session_state_reopens_and_is_not_stored_in_the_clear() {
        let dir = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0xa1; 32]);
        let opened = GraphKeyGroup::open(&identity, GRAPH, dir.path()).unwrap();
        let mut owner = opened.group;
        assert!(opened.publish.is_some());
        owner.create().unwrap();
        let member = owner.member();

        let reopened = GraphKeyGroup::open(&identity, GRAPH, dir.path()).unwrap();
        assert!(
            reopened.publish.is_none(),
            "reopening must not mint a second session, which would orphan the first"
        );
        assert_eq!(reopened.group.member(), member);
        assert!(reopened.group.is_keyed(), "membership survived the restart");

        let stranger = InMemoryProvider::from_seed([0xa2; 32]);
        assert!(
            GraphKeyGroup::open(&stranger, GRAPH, dir.path())
                .map(|opened| opened.publish.is_some())
                .unwrap_or(true),
            "a different identity must not read this device's session state"
        );
    }

    #[test]
    fn an_unkeyed_device_cannot_change_membership() {
        let dir = tempfile::tempdir().unwrap();
        let (_identity, opened) = open_device(0xa3, dir.path());
        let mut group = opened.group;
        let stranger = GroupRecipientId([0x11; 32]);
        assert!(matches!(
            group.add(stranger),
            Err(GraphKeyError::NotAMember)
        ));
        assert!(matches!(
            group.remove_and_rotate(stranger),
            Err(GraphKeyError::NotAMember)
        ));
    }

    #[test]
    fn a_frame_that_will_not_decode_is_counted_rather_than_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let (identity, opened) = open_device(0xa4, dir.path());
        let mut group = opened.group;
        let junk = PersonalGraphEvent::GroupDispatch {
            dispatch: b"not a dispatch".to_vec(),
        };
        let report = group.absorb(&[step(&identity, &junk)]).unwrap();
        assert_eq!(report.unreadable, 1);
        assert_eq!(report.installed, 0);
    }

    #[test]
    fn only_live_roster_roots_are_registered_for_a_future_add() {
        let owner_dir = tempfile::tempdir().unwrap();
        let current_dir = tempfile::tempdir().unwrap();
        let departed_dir = tempfile::tempdir().unwrap();
        let (owner_identity, owner_opened) = open_device(0xb1, owner_dir.path());
        let (current_identity, current_opened) = open_device(0xb2, current_dir.path());
        let (departed_identity, departed_opened) = open_device(0xb3, departed_dir.path());
        let current_member = current_opened.group.member();
        let mut owner = owner_opened.group;
        let roster = SyncRoster::new([
            owner_identity.master_public_key().to_bytes(),
            current_identity.master_public_key().to_bytes(),
        ]);
        let steps = [
            (&current_identity, current_opened.publish.unwrap()),
            (&departed_identity, departed_opened.publish.unwrap()),
        ]
        .into_iter()
        .map(|(identity, bundle)| {
            step(
                identity,
                &PersonalGraphEvent::PublishPrekey {
                    bundle: bundle.to_bytes().unwrap(),
                },
            )
        })
        .collect::<Vec<_>>();

        let report = owner
            .absorb_admitted(&steps, &roster, &GraphWriters::default())
            .unwrap();
        assert_eq!(report.registered, vec![current_member]);
        assert_eq!(report.ineligible, 1);
    }

    #[test]
    fn a_failed_lane_change_can_restore_its_durable_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let (identity, opened) = open_device(0xb4, dir.path());
        let mut group = opened.group;
        let checkpoint = group.checkpoint().unwrap();

        group.create().unwrap();
        assert!(group.is_keyed());
        group.restore(&checkpoint).unwrap();
        assert!(!group.is_keyed());

        let reopened = GraphKeyGroup::open(&identity, GRAPH, dir.path()).unwrap();
        assert!(
            !reopened.group.is_keyed(),
            "rollback must reach sealed storage, not only the live value"
        );
    }

    fn step(identity: &InMemoryProvider, event: &PersonalGraphEvent) -> KeyAgreementStep {
        use personae::IdentityProvider;
        let inner = match event {
            PersonalGraphEvent::PublishPrekey { bundle } => {
                KeyAgreementEvent::Prekey(bundle.clone())
            },
            PersonalGraphEvent::GroupDispatch { dispatch } => {
                KeyAgreementEvent::Dispatch(dispatch.clone())
            },
            _ => panic!("only key agreement travels this way"),
        };
        KeyAgreementStep {
            operation: [0; 32],
            author_root: identity.master_public_key().to_bytes(),
            step: inner,
        }
    }

    #[test]
    fn a_root_resolves_to_the_recipient_that_published_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let (owner_identity, owner) = open_device(0xa5, dir.path());
        let (sibling_identity, sibling) = open_device(0xa6, other.path());

        let published: Vec<KeyAgreementStep> = [
            (&owner_identity, owner.publish.unwrap()),
            (&sibling_identity, sibling.publish.unwrap()),
        ]
        .into_iter()
        .map(|(identity, bundle)| {
            step(
                identity,
                &PersonalGraphEvent::PublishPrekey {
                    bundle: bundle.to_bytes().unwrap(),
                },
            )
        })
        .collect();

        assert_eq!(
            recipient_for_root(&published, sibling_identity.master_public_key().to_bytes()),
            Some(sibling.group.member())
        );
        assert_eq!(
            recipient_for_root(&published, owner_identity.master_public_key().to_bytes()),
            Some(owner.group.member())
        );
        assert_eq!(recipient_for_root(&published, [0xff; 32]), None);
    }

    #[test]
    fn a_relayed_bundle_still_authenticates_its_own_subject() {
        let owner_dir = tempfile::tempdir().unwrap();
        let quiet_dir = tempfile::tempdir().unwrap();
        let (_owner_identity, owner_opened) = open_device(0xb1, owner_dir.path());
        let (quiet_identity, quiet_opened) = open_device(0xb2, quiet_dir.path());
        let mut owner = owner_opened.group;
        let quiet = quiet_opened.group;

        let disclosed = quiet.published_bundle().to_vec();
        assert!(
            !disclosed.is_empty(),
            "a session must keep a bundle to disclose"
        );
        assert_eq!(
            disclosed,
            quiet_opened.publish.unwrap().to_bytes().unwrap(),
            "the persisted bundle is the one the session minted, not another"
        );

        let relayed = PersonalGraphEvent::PublishPrekey {
            bundle: disclosed.clone(),
        };
        owner.create().unwrap();
        let report = owner
            .absorb_admitted(
                &[step(&_owner_identity, &relayed)],
                &SyncRoster::new([quiet_identity.master_public_key().to_bytes()]),
                &GraphWriters::default(),
            )
            .unwrap();
        assert_eq!(
            report.registered,
            vec![quiet.member()],
            "the relayed bundle registers its subject, not its carrier"
        );

        let steps = [step(&_owner_identity, &relayed)];
        use personae::IdentityProvider;
        assert_eq!(
            recipient_for_root(&steps, quiet_identity.master_public_key().to_bytes()),
            Some(quiet.member())
        );
        assert_eq!(
            root_for_recipient(&steps, quiet.member()),
            Some(quiet_identity.master_public_key().to_bytes()),
            "a relayed bundle resolves to its subject in both directions"
        );
    }

    #[test]
    fn the_disclosed_bundle_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let identity = personae::InMemoryProvider::from_seed([0xb3; 32]);
        let first = GraphKeyGroup::open(&identity, GRAPH, dir.path()).unwrap();
        let disclosed = first.group.published_bundle().to_vec();
        drop(first);

        let reopened = GraphKeyGroup::open(&identity, GRAPH, dir.path()).unwrap();
        assert!(reopened.publish.is_none(), "reopening mints nothing");
        assert_eq!(
            reopened.group.published_bundle(),
            disclosed.as_slice(),
            "the same bundle, so pairing facts read the same twice"
        );
    }
}

#[cfg(test)]
mod retention_probe {
    use super::*;
    use stickleback::{
        EpochProposalBlocker, EpochRetentionFacts, GroupEncryptionProfile, propose_epoch_pruning,
    };

    #[test]
    fn epoch_growth_is_small_and_pruning_is_blocked_for_a_reason() {
        let mut keyring = DataKeyring::new();
        keyring.rotate_random().unwrap();
        let one = keyring.to_bytes().unwrap().len();
        for _ in 0..49 {
            keyring.rotate_random().unwrap();
        }
        let fifty = keyring.to_bytes().unwrap().len();
        assert_eq!(keyring.epoch_count(), 50);

        let per_epoch = (fifty - one) / 49;
        assert!(
            per_epoch < 512,
            "an epoch costs {per_epoch} bytes; if that were large, retention would be urgent"
        );

        let proposal = propose_epoch_pruning(
            GroupEncryptionProfile::durable_data(4),
            &keyring,
            &EpochRetentionFacts::default(),
        );
        assert!(!proposal.is_executable());
        assert!(proposal.forget.is_empty(), "nothing may be forgotten");
        assert!(
            proposal
                .blockers
                .contains(&EpochProposalBlocker::MissingCheckpoint),
            "the blocker is the missing checkpoint, not something incidental: {:?}",
            proposal.blockers.len()
        );
    }
}
