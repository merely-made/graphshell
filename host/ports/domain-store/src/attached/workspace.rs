//! The location is resolved before opening either worker. Existing leases
//! stay alive during a switch, including when admission of the new model fails.
use super::*;
use crate::choices::{self, Location, Opening};

impl Attached {
    pub fn location(&self) -> Result<Location, String> {
        let persona = PersonaId::from_uuid(self.persona().parse().map_err(err)?);
        Ok(Location {
            persona,
            home: self.home.unwrap_or_else(|| HomeId::personal(persona)),
        })
    }

    pub fn remember_workspace(&self, workspace: &str) -> Result<(), String> {
        let here = self.location()?;
        choices::book(self.app, here.persona).remember(Opening::Existing(workspace), here)
    }

    pub fn join_workspace<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        resident: &Resident,
        profile: Option<&ProfileId>,
        workspace: &str,
        selected: Option<Location>,
    ) -> Result<Self, String> {
        let lease = Embedded::start_workspace(used, resident, profile, workspace, selected)?;
        Self::open_workspace(
            used,
            resident.endpoint.clone(),
            selected.map(|l| l.persona),
            Some(lease),
            workspace,
            selected,
        )
    }

    pub fn open_workspace<R: Merging + Clone + Send + Sync + 'static>(
        used: &DomainUse<R>,
        endpoint: String,
        expected: Option<PersonaId>,
        embedded: Option<Embedded>,
        workspace: &str,
        selected: Option<Location>,
    ) -> Result<Self, String> {
        if workspace.is_empty() {
            return Err("Missing workspace identity".into());
        }
        let app = AppId::new(used.app);
        let declaration = used.declaration.clone();
        let dial = endpoint.clone();
        let choices = std::thread::Builder::new()
            .name("mere-choice".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(err)?;
                rt.block_on(async move {
                    tokio::time::timeout(FETCH, async {
                        let mut c = crate::client::Client::connect(&dial, app, declaration).await?;
                        let choices = c.locations().await;
                        let _ = c.close().await;
                        choices
                    })
                    .await
                    .map_err(err)?
                })
            })
            .map_err(err)?
            .join()
            .map_err(|_| "Mere selection stopped")??;
        if expected.is_some_and(|p| p != choices.persona) {
            return Err("The resident persona changed".into());
        }
        let here = choices.confirm(choices::workspace(
            used.app,
            choices.persona,
            workspace,
            selected,
        )?)?;
        Self::open_in(used, endpoint, here.persona, here.home, embedded)
    }

    pub fn reopen_workspace<R: Merging + Clone + Send + Sync + 'static>(
        &self,
        used: &DomainUse<R>,
        endpoint: String,
        workspace: &str,
        selected: Location,
    ) -> Result<Self, String> {
        if self.app != used.app || self.endpoint != endpoint || self.domain != used.domain {
            return Err("The application, endpoint or domain changed".into());
        }
        let mut next = Self::open_workspace(
            used,
            endpoint,
            Some(self.location()?.persona),
            None,
            workspace,
            Some(selected),
        )?;
        Arc::get_mut(&mut next.workers)
            .expect("unshared new workers")
            ._embedded = self.workers._embedded.clone();
        Ok(next)
    }
}

impl Embedded {
    pub fn start_workspace<R>(
        used: &DomainUse<R>,
        resident: &Resident,
        profile: Option<&ProfileId>,
        workspace: &str,
        selected: Option<Location>,
    ) -> Result<Self, String> {
        let options = ApplicationReservoirOptions {
            endpoint: resident.endpoint.clone(),
            application: AppId::new(used.app),
            declaration: used.declaration.clone(),
            domain: catchment::DomainId::new(used.domain).map_err(err)?,
            shared_root: resident.shared_root.clone(),
            vault_dir: resident.vault_dir.clone(),
            profile: profile.cloned(),
            persona: selected.map(|s| s.persona),
            session_duration: SESSION,
        };
        let key = workspace.to_owned();
        Self::hold(used.app, async move || {
            let mut prompt = dramatis_resident::startup_vault::NativeOrTerminal {
                native: mere_resident::identity_ui::SystemNativeIdentityUi::default(),
            };
            ReservoirAttachment::open_application_workspace(
                options,
                &mut prompt,
                |routes| async { routes.with_resident_defaults().map_err(err) },
                &key,
                selected,
            )
            .await
            .map_err(err)
        })
    }
}

#[test]
fn selected_attachment_does_not_widen_the_application_declaration() {
    #[derive(Clone)]
    struct Rules;
    impl Merging for Rules {
        fn validate(&self, _: &Records) -> Result<(), String> {
            panic!("undeclared route reached the validator")
        }
    }
    let used = DomainUse {
        app: "reader",
        declaration: AppDeclaration::default(),
        domain: "notes",
        title: "Notes",
        vocabulary: Vocabulary {
            prefix: "urn:notes:",
            class: "urn:notes:entry",
            body: "urn:notes:body",
        },
        rules: Rules,
    };
    let home = HomeId(*PersonaId::new().as_uuid());
    let result = Attached::open_in(&used, String::new(), PersonaId::new(), home, None);
    assert!(result.err().unwrap().contains("not declared"));
}
