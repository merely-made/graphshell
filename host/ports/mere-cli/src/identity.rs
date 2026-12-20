use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use graphshell_host::invitation::{InvitationTerms, Signer};
use ostiary::declaration::{
    AppDeclaration, CustodyOperation, CustodyUse, NamePattern, SaltPattern, SaltUse,
};

pub const APP: &str = "mere-cli";
pub const DOMAIN: &str = "mere.query";

pub const TERMS: InvitationTerms = InvitationTerms {
    domain: DOMAIN,
    label: "mere-cli",
    network_label: b"mere-cli/v1",
    path_root: "/services/projection/mere-query",
};

pub fn declaration() -> AppDeclaration {
    use CustodyOperation as Op;
    AppDeclaration {
        routes: vec![NamePattern::exact("custody"), NamePattern::exact("identity")],
        custody: CustodyUse {
            operations: [
                Op::Status,
                Op::Release,
                Op::Attest,
                Op::Sign,
                Op::DeviceCarrierKey,
                Op::Documents,
                Op::PublishDeviceEntries,
            ]
            .into(),
            device_labels: vec![NamePattern::exact("mere-cli")],
            acts: vec![
                SaltUse::persona(SaltPattern::Exact(
                    "mere.graphshell/webrtc-host-signing/v1".into(),
                )),
                SaltUse::persona(SaltPattern::DelegationScope(DOMAIN.into())),
            ],
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

pub type Identity = Arc<dyn Signer + Send + Sync>;

pub fn identity(seed: Option<&Path>, device_label: Option<&str>) -> Result<Identity> {
    if let Some(path) = seed {
        return seeded(path);
    }
    let identity = castellan_client::custody_identity::CustodyIdentity::connect_declared_timeout(
        APP,
        declaration(),
        Duration::from_secs(10),
    )
    .map_err(|error| anyhow::anyhow!("the custodian is not available: {error}"))?;
    Ok(Arc::new(identity.with_device_label(device_label.map(str::to_owned))))
}

#[cfg(feature = "test-identity")]
fn seeded(path: &Path) -> Result<Identity> {
    use anyhow::Context;
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let bytes: Vec<u8> = (0..text.trim().len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text.trim()[i..i + 2], 16))
        .collect::<Result<_, _>>()
        .context("the seed file holds 64 hex digits")?;
    let seed: [u8; 32] = bytes.try_into().map_err(|_| anyhow::anyhow!("the seed is 32 bytes"))?;
    Ok(Arc::new(personae::InMemoryProvider::from_seed(seed)))
}

#[cfg(not(feature = "test-identity"))]
fn seeded(_: &Path) -> Result<Identity> {
    anyhow::bail!("--identity-seed needs a test-identity build")
}
