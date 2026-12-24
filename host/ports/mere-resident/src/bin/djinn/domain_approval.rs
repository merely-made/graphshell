use std::path::{Path, PathBuf};
use std::sync::Arc;

use dramatis_resident::custody_host::{CustodyPersonas, resolve_persona};
use mere_resident::authority_guest::{AuthorityReview, GuestStore, MAX_PACK_BYTES, Pin};
use mere_resident::settings::{OwnerSettings, default_app_dir, settings_path};
use ostiary::app_admission::AppId;

use super::{Args, cli_custody};

const RESTART: &str = "restart Djinn for this to take effect";

#[derive(Default)]
pub(super) struct DomainRequest {
    approve: Option<PathBuf>,
    address: Option<String>,
    component: Option<PathBuf>,
    owner: Option<String>,
    new_author: bool,
    revoke: Option<String>,
    list: bool,
}

impl DomainRequest {
    pub(super) fn take(
        &mut self,
        flag: &str,
        argv: &mut impl Iterator<Item = String>,
    ) -> Result<bool, String> {
        let mut value = || argv.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag {
            "--approve-domain" => self.approve = Some(value()?.into()),
            "--pack-address" => self.address = Some(value()?),
            "--domain-component" => self.component = Some(value()?.into()),
            "--domain-owner" => self.owner = Some(value()?),
            "--new-domain-author" => self.new_author = true,
            "--revoke-domain" => self.revoke = Some(value()?),
            "--approved-domains" => self.list = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn checked(self) -> Result<Option<Self>, String> {
        let asked = [self.approve.is_some(), self.revoke.is_some(), self.list];
        let details = self.address.is_some() || self.component.is_some() || self.owner.is_some();
        match asked.into_iter().filter(|asked| *asked).count() {
            0 if details || self.new_author => {
                Err("name the signed pack with --approve-domain".into())
            },
            0 => Ok(None),
            1 => Ok(Some(self)),
            _ => Err("approve, revoke or list domains, one at a time".into()),
        }
    }

    pub(super) async fn run(&self, args: &Args) -> Result<String, String> {
        let custody = cli_custody(args)?;
        let settings = settings_path(&default_app_dir(), &custody.host.current_profile_id());
        let owner = OwnerSettings::load(&settings).map_err(|error| error.to_string())?;
        let root = pandect::shared_root::shared_root();
        let personas = CustodyPersonas {
            wallet_root: custody.host.wallet_dir().unwrap_or_else(|| root.clone()),
            custody: Arc::clone(&custody.host),
        };
        let persona = resolve_persona(Arc::new(personas), owner.reservoir.persona).await?;
        self.apply(&GuestStore::at(&root, persona))
    }

    fn apply(&self, store: &GuestStore) -> Result<String, String> {
        if self.list {
            let lines = store.pins().into_iter().map(|pin| {
                let state = if pin.revoked { "revoked" } else { "approved" };
                let Pin {
                    domain,
                    version,
                    owner,
                    author,
                    ..
                } = pin;
                format!("{domain} {version} {state}, for {owner}, signed by {author}")
            });
            return Ok(lines.collect::<Vec<_>>().join("\n"));
        }
        if let Some(domain) = &self.revoke {
            store.revoke(domain).map_err(|error| error.to_string())?;
            return Ok(format!("{domain} is revoked; {RESTART}"));
        }
        let need = |name: &str| format!("--approve-domain also needs {name}");
        let pack = self
            .approve
            .as_deref()
            .ok_or_else(|| need("a signed pack"))?;
        let address = self
            .address
            .as_deref()
            .ok_or_else(|| need("--pack-address"))?;
        let component = self
            .component
            .as_deref()
            .ok_or_else(|| need("--domain-component"))?;
        let owner = self
            .owner
            .as_deref()
            .ok_or_else(|| need("--domain-owner"))?;
        let pack = read(pack, MAX_PACK_BYTES)?;
        let component = read(component, authority_host::MAX_COMPONENT_BYTES)?;
        let review = AuthorityReview::prepare(&pack, address, &component)
            .map_err(|error| error.to_string())?;
        let pin = review
            .approve(store, AppId::new(owner), self.new_author)
            .map_err(|error| error.to_string())?;
        let synced = if pin.causal_history {
            "it syncs between your devices"
        } else {
            "it stays on this device"
        };
        Ok(format!(
            "{} {} is approved for {}, signed by {}; {synced}; {RESTART}",
            pin.domain, pin.version, pin.owner, pin.author
        ))
    }
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let named = |reason: String| format!("{}: {reason}", path.display());
    let size = std::fs::metadata(path)
        .map_err(|error| named(error.to_string()))?
        .len();
    if size > limit as u64 {
        return Err(named(format!("larger than {limit} bytes")));
    }
    std::fs::read(path).map_err(|error| named(error.to_string()))
}

#[cfg(test)]
#[path = "domain_approval_tests.rs"]
mod tests;
