#![allow(dead_code)]

use std::sync::Arc;

use dramatis_resident::custodian::InstalledCustodian;
use dramatis_resident::custody_host::remote::RemoteHost;
use djinn_custodian::fixture::{Fixture, Spec};
use serde_json::{Value, json};

pub struct TestCustodian {
    pub dir: tempfile::TempDir,
    pub fixture: Fixture,
    pub passphrase: String,
}

impl std::ops::Deref for TestCustodian {
    type Target = Fixture;

    fn deref(&self) -> &Fixture {
        &self.fixture
    }
}

impl TestCustodian {
    pub fn start(passphrase: &str, profiles: &[(&str, [u8; 32])], grants: Value) -> Self {
        Self::start_with(passphrase, profiles, grants, "deny", None)
    }

    pub fn start_with(
        passphrase: &str,
        profiles: &[(&str, [u8; 32])],
        grants: Value,
        consent: &str,
        mechanism: Option<Arc<dyn djinn_custodian::consent::Mechanism>>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let profiles: Vec<_> = profiles.iter().map(|(id, seed)| (*id, *id, *seed)).collect();
        let fixture = djinn_custodian::fixture::start(
            dir.path(),
            Spec {
                passphrase,
                profiles: &profiles,
                grants,
                consent,
                mechanism,
            },
        )
        .unwrap();
        Self {
            dir,
            fixture,
            passphrase: passphrase.into(),
        }
    }

    pub fn installed(&self) -> InstalledCustodian {
        InstalledCustodian::from_path(&self.client_file).unwrap()
    }

    pub fn remote(&self) -> Arc<RemoteHost> {
        RemoteHost::connect(self.installed()).unwrap()
    }

    pub fn direct(&self, profile: &str) -> castellan::custody::IdentityVault<Box<dyn castellan::custody::IdentityStorage>> {
        self.fixture.direct(&self.passphrase, profile).unwrap()
    }
}

pub fn manage_grants() -> Value {
    json!([
        {"operation": "status"}, {"operation": "lock"}, {"operation": "unlock"}, {"operation": "snapshot"},
        {"operation": "manage", "consent": "none"},
        {"operation": "wallet", "consent": "none"},
        {"operation": "payload", "consent": "none"}
    ])
}

pub fn grants_with(salts: Value) -> Value {
    let mut grants = manage_grants();
    let list = grants.as_array_mut().unwrap();
    list.push(json!({"operation": "release", "profile": "any", "salts": salts, "consent": "none"}));
    list.push(json!({"operation": "release", "profile": "current", "source": "wallet", "salts": salts, "consent": "none"}));
    list.push(json!({"operation": "sign", "profile": "current", "purpose": {"purpose": "derived", "salts": salts}, "consent": "none"}));
    list.push(json!({"operation": "sign", "profile": "current", "purpose": {"purpose": "delegation", "audience": "mere.graphshell"}, "consent": "none"}));
    grants
}
