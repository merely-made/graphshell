//! Offline trusted owner controls, using the same custody and exclusive
//! catalog as the resident. No policy intent is exposed on the app door.
use super::{Args, cli_custody};
use catchment::{Home, HomeAccess, HomeId, Replication};
use dramatis_resident::custody_host::{CustodyPersonas, resolve_persona};
use mere_resident::reservoir_custody::ReservoirCustody;
use mere_resident::resident_reservoir::ResidentReservoir;
use mere_resident::settings::{OwnerSettings, default_app_dir, settings_path};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Default)]
pub(super) struct Request {
    list: bool,
    create: Option<String>,
    edit: Option<HomeId>,
    apps: Option<Option<BTreeSet<String>>>,
    replicate: bool,
    resolve: Option<uuid::Uuid>,
}
impl Request {
    pub(super) fn take(
        &mut self,
        flag: &str,
        argv: &mut impl Iterator<Item = String>,
    ) -> Result<bool, String> {
        let mut value = || argv.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag {
            "--meres" => self.list = true,
            "--create-mere" if self.create.is_none() => self.create = Some(value()?),
            "--set-mere" if self.edit.is_none() => {
                self.edit = Some(HomeId(
                    value()?.parse().map_err(|_| "expected a Mere UUID")?,
                ))
            },
            "--mere-apps" if self.apps.is_none() => {
                self.apps = Some(match value()?.as_str() {
                    "default" => None,
                    "owner" => Some(BTreeSet::new()),
                    names => Some(names.split(',').map(|s| s.trim().to_owned()).collect()),
                });
            },
            "--resolve-access" if self.resolve.is_none() => {
                self.resolve = Some(
                    value()?
                        .parse()
                        .map_err(|_| "expected the conflict ID shown by --meres")?,
                )
            },
            "--replicate-mere" => self.replicate = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn checked(self) -> Result<Option<Self>, String> {
        if self.resolve.is_some() && (self.apps.is_none() || self.edit.is_none()) {
            return Err("resolve the displayed conflict with --set-mere and --mere-apps".into());
        }
        let count = [self.list, self.create.is_some(), self.edit.is_some()]
            .into_iter()
            .filter(|x| *x)
            .count();
        match count {
            0 if self.apps.is_none() && !self.replicate => Ok(None),
            1 if self.edit.is_some() && (self.replicate || self.apps.is_some()) => Ok(Some(self)),
            1 if self.create.is_some() && !self.replicate => Ok(Some(self)),
            1 if self.list && self.apps.is_none() && !self.replicate => Ok(Some(self)),
            _ => Err("choose --meres, --create-mere NAME or --set-mere UUID with settings".into()),
        }
    }

    pub(super) async fn run(&self, args: &Args) -> Result<String, String> {
        let custody = cli_custody(args)?;
        let host = custody.host;
        let settings = settings_path(&default_app_dir(), &host.current_profile_id());
        let owner = OwnerSettings::load(&settings).map_err(|e| e.to_string())?;
        if !owner.reservoir.enabled {
            return Err("the reservoir is disabled".into());
        }
        let root = pandect::shared_root::shared_root();
        let wallet = host.wallet_dir().unwrap_or_else(|| root.clone());
        let persona = resolve_persona(
            Arc::new(CustodyPersonas {
                custody: host.clone(),
                wallet_root: wallet.clone(),
            }),
            owner.reservoir.persona,
        )
        .await?;
        let reservoir=ResidentReservoir::open(&root,ReservoirCustody::new(host,wallet,persona)).await
            .map_err(|e|format!("could not take the catalog for owner settings (close its active resident first): {e}"))?;
        let mut output = self.apply(&reservoir).await?;
        if let Some(sync) = owner.sync {
            output.push_str("\nPersonal mesh devices:");
            for peer in sync.paired_devices {
                output.push_str(&format!("\n{} {}", peer.node_id, peer.label));
            }
        } else {
            output
                .push_str("\nPersonal mesh is not configured. Changes remain local until paired.");
        }
        Ok(output)
    }

    async fn apply(&self, reservoir: &ResidentReservoir) -> Result<String, String> {
        let apps = |mut policy: HomeAccess| {
            if let Some(selected) = &self.apps {
                policy.named = selected.clone()
            }
            policy
        };
        if let Some(name) = &self.create {
            let home = reservoir
                .create_home(name.clone(), apps(HomeAccess::default()))
                .await?;
            return Ok(describe(&home));
        }
        let homes = reservoir.homes().await?;
        if let Some(id) = self.edit {
            let current = homes
                .iter()
                .find(|h| h.id == id)
                .ok_or("unknown Mere for this persona")?;
            if self.resolve != conflict(current) {
                return Err("review the current choices with --meres, then give --resolve-access and --mere-apps".into());
            }
            let replication = if self.replicate {
                Replication::Personal
            } else {
                current.replication
            };
            reservoir
                .configure_home(current, apps(current.access.clone()), replication)
                .await?;
            return Ok(describe(
                &reservoir
                    .homes()
                    .await?
                    .into_iter()
                    .find(|h| h.id == id)
                    .ok_or("Mere unavailable")?,
            ));
        }
        let mut output = format!("Persona {}", reservoir.persona().as_uuid());
        output.push_str("\nBefore enabling personal sync, review Trash. Supported histories include recoverable sessions and their referenced files. Unused files stay on this device.");
        for home in homes {
            output.push_str(&format!("\n{}", describe(&home)));
        }
        Ok(output)
    }
}

fn conflict(home: &Home) -> Option<uuid::Uuid> {
    home.conflicted()
        .then(|| uuid::Uuid::new_v5(&home.id.0, &serde_json::to_vec(home).expect("home data")))
}

fn describe(home: &Home) -> String {
    let access = match &home.access.named {
        Some(list) if list.is_empty() => "owner".to_owned(),
        Some(list) => list.iter().cloned().collect::<Vec<_>>().join(","),
        None => "default".to_owned(),
    };
    let location = match home.replication {
        Replication::Local => "this device",
        Replication::Personal => "personal mesh requested (owner support required)",
    };
    let warning = conflict(home).map_or_else(String::new, |review| {
        format!(
            " | CONFLICT: {:?}; review before --resolve-access {review}",
            home.access_choices().collect::<Vec<_>>()
        )
    });
    format!(
        "{} {} | {} | apps: {} | denied: {:?}{warning}",
        home.id.0, home.name, location, access, home.access.denied
    )
}

#[cfg(all(test, feature = "test-fixtures"))]
mod tests {
    use super::*;
    fn parse(words: &[&str]) -> Result<Request, String> {
        let mut request = Request::default();
        let mut words = words.iter().map(|x| x.to_string());
        while let Some(flag) = words.next() {
            assert!(request.take(&flag, &mut words)?)
        }
        request.checked()?.ok_or_else(|| "missing request".into())
    }
    #[tokio::test]
    async fn choose_and_edit_only_the_named_mere() {
        let root = tempfile::tempdir().unwrap();
        let persona = personae::PersonaId::from_uuid(uuid::Uuid::new_v4());
        let r = ResidentReservoir::open_fixture(root.path(), persona)
            .await
            .unwrap();
        assert!(parse(&["--create-mere", "Lab", "--replicate-mere"]).is_err());
        assert!(parse(&["--meres", "--mere-apps", "owner"]).is_err());
        parse(&["--create-mere", "Lab", "--mere-apps", "owner"])
            .unwrap()
            .apply(&r)
            .await
            .unwrap();
        let created = r.homes().await.unwrap().pop().unwrap();
        assert!(!created.access.allows("turnstone"));
        assert_eq!(created.replication, Replication::Local);
        let preview = parse(&["--meres"]).unwrap().apply(&r).await.unwrap();
        assert!(preview.contains("Trash") && preview.contains("referenced files"));
        parse(&[
            "--set-mere",
            &created.id.0.to_string(),
            "--mere-apps",
            "turnstone,knot-editor",
            "--replicate-mere",
        ])
        .unwrap()
        .apply(&r)
        .await
        .unwrap();
        let all = r.homes().await.unwrap();
        assert!(all[0].access.allows("woodshed"));
        assert!(!all[1].access.allows("woodshed"));
        assert!(all[1].access.allows("turnstone"));
        assert_eq!(all[1].replication, Replication::Personal);
    }
}
