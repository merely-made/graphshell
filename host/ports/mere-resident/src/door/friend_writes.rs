//! D24 and D40. An admitted native connection is not by itself permission to
//! write contacts. The writer is specific to a verified launch and persona.
//! A write returns a receipt, never the contact or a catalog.
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use friend_reads::Permission;

use super::browser_carrier::{BrowserHostMessage, BrowserLauncher};

/// The app-approval owner supplies the writer for an identified browser process.
/// Extension labels are for narrowing this authority, never sufficient to create it.
pub trait FriendWrites: Send + Sync {
    fn approved(&self, launcher: &BrowserLauncher, persona: [u8; 32]) -> bool;
    /// Recheck live authority at the point of commit. Repeated delivery is idempotent.
    fn write<'a>(
        &'a self,
        launcher: &'a BrowserLauncher,
        persona: [u8; 32],
        friend: VerifiedFriend,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
}

pub struct VerifiedFriend {
    proof: String,
    contact: gaz::Contact,
}

impl VerifiedFriend {
    pub fn anchor(&self) -> &gaz::Anchor {
        self.contact.anchor()
    }

    /// Historical revisions stay in the graph. Select a revision that contains
    /// the old roots, and preserve independently introduced machines. A fork
    /// in the root history must never be resolved by iteration order.
    pub(crate) fn merge_revisions(
        self,
        mut versions: Vec<gaz::Contact>,
    ) -> Result<gaz::Contact, String> {
        versions.sort_by_key(|held| (held.root_line().len(), held.attested().len()));
        let Some(mut current) = versions.pop() else {
            return self.merge(None);
        };
        for before in versions {
            if !before
                .root_line()
                .iter()
                .zip(current.root_line())
                .all(|(a, b)| a.key == b.key)
            {
                return Err("conflicting signing histories".into());
            }
            for key in before.root_line() {
                if let Some(proof) = key.proof.clone() {
                    current.prove(&key.key, proof).map_err(|e| e.to_string())?;
                }
            }
            for key in before.attested() {
                current
                    .attest(
                        key.key.clone(),
                        &key.scope,
                        key.root.clone(),
                        key.proof.clone(),
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        self.merge(Some(current))
    }

    pub fn merge(self, known: Option<gaz::Contact>) -> Result<gaz::Contact, String> {
        match known {
            None => Ok(self.contact),
            Some(previous) => Permission::receive_contact(self.proof.as_bytes(), Some(previous)),
        }
    }
}

pub(super) async fn answer(
    destination: Option<&Arc<dyn FriendWrites>>,
    launcher: &BrowserLauncher,
    persona: [u8; 32],
    id: u64,
    proof: String,
) -> BrowserHostMessage {
    let refused = BrowserHostMessage::FriendNotWritten { id };
    let Some(destination) = destination.filter(|out| out.approved(launcher, persona)) else {
        return refused;
    };
    let Ok(contact) = Permission::receive_contact(proof.as_bytes(), None) else {
        return refused;
    };
    if destination
        .write(launcher, persona, VerifiedFriend { proof, contact })
        .await
    {
        BrowserHostMessage::FriendWritten { id }
    } else {
        refused
    }
}

/// A client retained by the resident, not given to the browser. The authority
/// belongs to the launch owner and can be revoked while a request is in flight.
pub struct ApprovedFriendWrites {
    facts: tokio::sync::Mutex<crate::personal_facts::PersonalFactsClient>,
    allowed: Arc<dyn Fn(&BrowserLauncher, [u8; 32]) -> bool + Send + Sync>,
}

impl ApprovedFriendWrites {
    pub fn new(
        facts: crate::personal_facts::PersonalFactsClient,
        allowed: impl Fn(&BrowserLauncher, [u8; 32]) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            facts: tokio::sync::Mutex::new(facts),
            allowed: Arc::new(allowed),
        }
    }
}

impl FriendWrites for ApprovedFriendWrites {
    fn approved(&self, launcher: &BrowserLauncher, persona: [u8; 32]) -> bool {
        (self.allowed)(launcher, persona)
    }

    fn write<'a>(
        &'a self,
        launcher: &'a BrowserLauncher,
        persona: [u8; 32],
        friend: VerifiedFriend,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            self.facts
                .lock()
                .await
                .write_friend(persona, friend, || self.approved(launcher, persona))
                .await
                .is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::door::browser_carrier::{BrowserFamily, FIREFOX_EXTENSION_ID};
    use insigne::delegation::{
        DelegationCertificate, DelegationParent, SignedDelegationCertificate,
    };
    use personae::{IdentityProvider, InMemoryProvider, delegation::Issue};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct Sink {
        allow: AtomicBool,
        writes: AtomicUsize,
    }

    impl FriendWrites for Sink {
        fn approved(&self, launcher: &BrowserLauncher, persona: [u8; 32]) -> bool {
            launcher.family == BrowserFamily::Firefox
                && persona == [3; 32]
                && self.allow.load(Ordering::Acquire)
        }
        fn write<'a>(
            &'a self,
            launcher: &'a BrowserLauncher,
            persona: [u8; 32],
            friend: VerifiedFriend,
        ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
            Box::pin(async move {
                if !self.approved(launcher, persona) {
                    return false;
                }
                let mut prior = friend.contact.clone();
                prior.petname = "Name on this computer".into();
                let merged = friend.merge_revisions(vec![prior]).unwrap();
                assert_eq!(merged.petname, "Name on this computer");
                self.writes.fetch_add(1, Ordering::Relaxed);
                true
            })
        }
    }

    #[tokio::test]
    async fn only_verified_friends_go_to_the_currently_approved_writer() {
        let root = InMemoryProvider::from_seed([5; 32]);
        let named = root.master_public_key().to_bytes();
        let endpoint = InMemoryProvider::from_seed([6; 32])
            .master_public_key()
            .to_bytes();
        let reader = InMemoryProvider::from_seed([7; 32])
            .master_public_key()
            .to_bytes();
        let certificate = DelegationCertificate::new(
            DelegationParent::Root(named),
            named,
            reader,
            friend_reads::scope(&named, &endpoint),
            20,
            20,
            Some(100),
            0,
            [4; 32],
        );
        let issued = Permission {
            reading_permission: friend_reads::VERSION,
            from: "A friend".into(),
            computer: endpoint,
            relays: vec!["https://relay.test".into()],
            grant: SignedDelegationCertificate::issue(&root, certificate).unwrap(),
            machine: None,
            signed_root: None,
        };
        let proof = issued.contact_proof().unwrap();
        let launch = BrowserLauncher {
            family: BrowserFamily::Firefox,
            extension_id: FIREFOX_EXTENSION_ID.into(),
        };
        let sink = Arc::new(Sink {
            allow: AtomicBool::new(false),
            writes: AtomicUsize::new(0),
        });
        let out: Arc<dyn FriendWrites> = sink.clone();
        let send = |persona, proof| answer(Some(&out), &launch, persona, 9, proof);
        let refused = |reply| matches!(reply, BrowserHostMessage::FriendNotWritten { id: 9 });
        assert!(refused(
            answer(None, &launch, [3; 32], 9, proof.clone()).await
        ));
        assert!(refused(send([3; 32], proof.clone()).await));
        sink.allow.store(true, Ordering::Release);
        assert!(refused(send([4; 32], proof.clone()).await));
        assert!(refused(
            send([3; 32], serde_json::to_string(&issued).unwrap()).await
        ));
        let mut forged = issued;
        forged.relays.clear();
        forged.grant.certificate.expires_at_ms = Some(101);
        assert!(refused(
            send([3; 32], serde_json::to_string(&forged).unwrap()).await
        ));
        assert_eq!(sink.writes.load(Ordering::Relaxed), 0);
        assert!(matches!(
            send([3; 32], proof.clone()).await,
            BrowserHostMessage::FriendWritten { id: 9 }
        ));
        sink.allow.store(false, Ordering::Release);
        assert!(refused(send([3; 32], proof).await));
        assert_eq!(sink.writes.load(Ordering::Relaxed), 1);
    }
}
