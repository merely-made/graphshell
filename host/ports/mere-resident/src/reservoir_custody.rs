use std::path::{Path, PathBuf};
use std::sync::Arc;

use catchment::{Custodied, MereId, SealedValues};
use dramatis_resident::custody_host::ResidentCustody;
use personae::PersonaId;

use crate::retained_custody::RetainedSealing;

pub type Protected<B> = Custodied<SealedValues<B>>;

#[derive(Clone)]
pub struct ReservoirCustody {
    pub(crate) persona: PersonaId,
    authority: Option<[u8; 32]>,
    vault_id: Option<uuid::Uuid>,
    pub(crate) for_lane: Lanes,
    pub(crate) for_wire: Lanes,
}

type Lanes = Arc<dyn Fn(String) -> RetainedSealing + Send + Sync>;

impl ReservoirCustody {
    pub fn new(host: Arc<dyn ResidentCustody>, wallet_root: PathBuf, persona: PersonaId) -> Self {
        let profile = host.current_profile_id();
        let master = host.master_public_key().to_bytes();
        let namespace = uuid::Uuid::from_u128(0x6d657265_646f_6d61_696e_7661756c7401);
        let mut binding = persona.as_uuid().as_bytes().to_vec();
        // The local profile distinguishes vaults; recovery can replace its signing root.
        // Keep the signing key for the live unlock guard, not as the persistent vault name.
        binding.extend_from_slice(&host.persona_public_key().to_bytes());
        binding.extend_from_slice(profile.0.as_bytes());
        let lanes = |travels| -> Lanes {
            let (host, wallet_root, profile) = (host.clone(), wallet_root.clone(), profile.clone());
            Arc::new(move |lane| {
                RetainedSealing::in_lane(
                    host.clone(),
                    wallet_root.clone(),
                    persona,
                    profile.clone(),
                    lane,
                    Some(master),
                    travels,
                )
            })
        };
        Self {
            persona,
            authority: Some(master),
            vault_id: Some(uuid::Uuid::new_v5(&namespace, &binding)),
            for_lane: lanes(false),
            for_wire: lanes(true),
        }
    }

    pub fn vault_id(&self) -> Option<uuid::Uuid> {
        self.vault_id
    }

    pub(crate) fn with_domain_vault(&self, id: uuid::Uuid, vault: &Self) -> Result<Self, String> {
        if vault.vault_id.is_some_and(|actual| actual != id) {
            return Err(
                "the supplied custody identity does not match the enrolled domain vault".into(),
            );
        }
        if self.persona != vault.persona
            || self.authority.is_some() && self.authority == vault.authority
        {
            return Err("a domain vault requires independent custody for this persona".into());
        }
        let both = |persona: &Lanes, domain: &Lanes| -> Lanes {
            let (persona, domain) = (persona.clone(), domain.clone());
            Arc::new(move |lane| {
                let inside = domain(format!("mere.domain-vault/{id}/{lane}"));
                persona(lane).require_vault(id, inside)
            })
        };
        Ok(Self {
            persona: self.persona,
            authority: self.authority,
            vault_id: self.vault_id,
            for_lane: both(&self.for_lane, &vault.for_lane),
            for_wire: both(&self.for_wire, &vault.for_wire),
        })
    }

    pub async fn open_index(
        &self,
        root: &Path,
    ) -> Result<Protected<muniment::RedbBackend>, String> {
        crate::reservoir_open::open(root, self).await
    }

    pub fn open_sessions(
        &self,
        root: &Path,
        mere: MereId,
    ) -> Result<Protected<muniment::DirectoryBackend>, String> {
        let seal = self.sessions(mere);
        seal.gate.writable()?;
        let raw =
            catchment::open_mere_backend(root, self.persona, mere).map_err(|e| e.to_string())?;
        Ok(seal.protect(raw))
    }

    pub(crate) fn open_archive(
        &self,
        root: &Path,
        mere: MereId,
    ) -> Result<Protected<muniment::RedbBackend>, String> {
        let seal = self.archive(mere);
        seal.gate.writable()?;
        let raw = catchment::open_mere_archive_backend(root, self.persona, mere)
            .map_err(|e| e.to_string())?;
        Ok(seal.protect(raw))
    }

    pub(crate) fn index(&self) -> RetainedSealing {
        (self.for_lane)("mere.reservoir/index/v1".into())
    }

    pub(crate) fn sessions(&self, mere: MereId) -> RetainedSealing {
        (self.for_lane)(format!("mere.reservoir/{}/sessions/v1", mere.0))
    }

    pub(crate) fn archive(&self, mere: MereId) -> RetainedSealing {
        (self.for_lane)(format!("mere.reservoir/{}/archive/v1", mere.0))
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub fn fixture(persona: PersonaId) -> Self {
        let lanes: Lanes = Arc::new(move |lane| {
            RetainedSealing::with(
                Arc::new(
                    sporran::WalletEpochSealer::from_epoch(
                        persona,
                        sporran::wallet_store::KeyEpochId(uuid::Uuid::nil()),
                        b"public resident test fixture",
                    )
                    .with_scope(lane.into_bytes()),
                ),
                Arc::new(catchment::PlainCustody),
            )
        });
        Self {
            persona,
            authority: None,
            vault_id: None,
            for_lane: lanes.clone(),
            for_wire: lanes,
        }
    }
}

struct BothGates(
    Arc<dyn catchment::StoreCustody>,
    Arc<dyn catchment::StoreCustody>,
);

impl catchment::StoreCustody for BothGates {
    fn writable(&self) -> Result<(), String> {
        self.0.writable()?;
        self.1.writable()
    }
}

impl RetainedSealing {
    pub(crate) fn require_vault(mut self, id: uuid::Uuid, inside: Self) -> Self {
        self.vault = Some((id, inside.sealer));
        self.gate = Arc::new(BothGates(self.gate, inside.gate));
        self
    }

    pub(crate) fn values<B>(&self, raw: B) -> SealedValues<B> {
        let values = SealedValues::new(raw, self.sealer.clone());
        match &self.vault {
            Some((id, vault)) => values.with_domain_vault(*id, vault.clone()),
            None => values,
        }
    }

    pub(crate) fn protect<B>(&self, backend: B) -> Protected<B> {
        Custodied::new(self.values(backend).with_chunking(), self.gate.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::personal_sync_host::domain_media::WireCustody;
    use crate::test_custody::{in_memory, in_memory_holding, seat_under, start_wallet};
    use castellan::custody::ProfileMaster;
    use personae::Ed25519Keypair;

    #[test]
    fn a_joined_machine_opens_what_travels_for_a_persona_with_words() {
        const SEED: [u8; 32] = [0x5f; 32];
        let dir = tempfile::tempdir().unwrap();
        let persona = start_wallet(dir.path(), SEED, "desk").unwrap();
        let (named, root) = (Ed25519Keypair::from_seed(SEED), Ed25519Keypair::from_seed([0x60; 32]));
        let joined = ProfileMaster::Elsewhere(named.public_key());
        let main = seat_under(dir.path(), &named, root).unwrap();
        let [desk, laptop] = [main, joined].map(|master| {
            let custody = in_memory_holding("person", "Person", master);
            ReservoirCustody::new(custody, dir.path().into(), persona)
        });
        assert_eq!(desk.vault_id(), laptop.vault_id(), "the signing root is not the vault name");
        let wire = |custody: &ReservoirCustody| {
            WireCustody((custody.for_wire)("notes/replication/v1".into()).sealer)
        };
        for (from, to) in [(&desk, &laptop), (&laptop, &desk)] {
            let sent = wire(from).seal("operation", b"edit").unwrap();
            assert_eq!(wire(to).unseal("operation", &sent).unwrap(), b"edit");
        }
    }

    #[test]
    fn what_travels_opens_under_another_profile_name() {
        const SEED: [u8; 32] = [0x5e; 32];
        let dir = tempfile::tempdir().unwrap();
        let persona = start_wallet(dir.path(), SEED, "desk").unwrap();
        let named = |profile: &str| {
            let custody = in_memory(profile, "Person", SEED);
            ReservoirCustody::new(custody, dir.path().into(), persona)
        };
        let (desk, laptop) = (named("desk"), named("laptop"));
        let wire = |lanes: &Lanes| WireCustody(lanes("notes/replication/v1".into()).sealer);

        let sent = wire(&desk.for_wire).seal("operation", b"edit").unwrap();
        let opened = wire(&laptop.for_wire).unseal("operation", &sent);
        assert_eq!(opened.unwrap(), b"edit");

        let earlier = wire(&desk.for_lane).seal("operation", b"before").unwrap();
        let opened = wire(&desk.for_wire).unseal("operation", &earlier);
        assert_eq!(opened.unwrap(), b"before");
        let elsewhere = wire(&laptop.for_wire).unseal("operation", &earlier);
        assert!(elsewhere.is_err());

        let resting = wire(&desk.for_lane).seal("operation", b"own").unwrap();
        let elsewhere = wire(&laptop.for_lane).unseal("operation", &resting);
        assert!(elsewhere.is_err());
    }
}
