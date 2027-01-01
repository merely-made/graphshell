use super::*;

pub(super) type Choice<'a> = Option<(&'a str, Option<Location>)>;

pub(super) fn resolve(
    choice: Choice<'_>,
    app: &AppId,
    persona: PersonaId,
) -> Result<Location, ReservoirAttachmentError> {
    match choice {
        None => Ok(Location::personal(persona)),
        Some((key, selected)) => choices::workspace(app.as_str(), persona, key, selected)
            .map_err(ReservoirAttachmentError::Ensure),
    }
}

impl ReservoirAttachment {
    pub fn location(&self) -> Result<Location, String> {
        Ok(self.address)
    }

    pub fn remember_workspace(&self, workspace: &str) -> Result<(), String> {
        choices::book(self.app.as_str(), self.address.persona)
            .remember(Opening::Existing(workspace), self.address)
    }

    pub async fn reopen_workspace(
        &self,
        options: ApplicationReservoirOptions,
        workspace: &str,
        selected: Location,
    ) -> Result<Self, ReservoirAttachmentError> {
        if self.app != options.application
            || selected.persona != self.address.persona
            || options.persona.is_some_and(|p| p != selected.persona)
        {
            return Err(ReservoirAttachmentError::Ensure(
                "application or persona changed".into(),
            ));
        }
        let address = resolve(
            Some((workspace, Some(selected))),
            &self.app,
            self.address.persona,
        )?;
        let client = tokio::time::timeout(OPEN_MERE_TIMEOUT, async {
            let open = |route| {
                AppBrokerClient::open_declared_route_at(
                    &options.endpoint,
                    self.app.clone(),
                    route,
                    options.declaration.clone(),
                )
            };
            let mut c =
                open(AppRouteId::new(RESIDENT_RESERVOIR_ROUTE).expect("valid route")).await?;
            check_persona(&mut c, address.persona).await?;
            let route = ensure(&mut c, &options.domain, address, &options.declaration).await?;
            c.close().await?;
            open(route).await.map_err(ReservoirAttachmentError::from)
        })
        .await
        .map_err(|_| ReservoirAttachmentError::Timeout)??;
        Ok(Self {
            client: Some(client),
            address,
            app: self.app.clone(),
            embedded: self.embedded.clone(),
        })
    }
}

pub(super) async fn ensure(
    client: &mut AppBrokerClient,
    domain: &DomainId,
    location: Location,
    declaration: &AppDeclaration,
) -> Result<AppRouteId, ReservoirAttachmentError> {
    use crate::resident_reservoir::{EnsureInV1, RESERVOIR_ENSURE_IN_INTENT};
    let route = location
        .route(domain.as_str())
        .map_err(ReservoirAttachmentError::Ensure)?;
    if !declaration.declares_route(&route) {
        return Err(ReservoirAttachmentError::Ensure(
            "undeclared domain route".into(),
        ));
    }
    let (intent, payload) = if location.is_personal() {
        (
            RESERVOIR_ENSURE_MERE_INTENT,
            chirograph::wire::encode(&EnsureMereV1::new(domain.as_str())),
        )
    } else {
        (
            RESERVOIR_ENSURE_IN_INTENT,
            chirograph::wire::encode(&EnsureInV1::new(
                domain.as_str(),
                location.home.0.to_string(),
            )),
        )
    };
    let opened = client.open_session().await?;
    let request = opened
        .descriptor
        .projections
        .first()
        .ok_or_else(|| ReservoirAttachmentError::Ensure("no reservoir projection".into()))?
        .request
        .clone();
    let snapshot = client.snapshot(request).await?;
    let response = client
        .request_body(CarrierRequestBody::Intent(IntentInvocation {
            session: snapshot.session,
            target: InstanceId(0),
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: intent.into(),
            payload: payload.map_err(|e| ReservoirAttachmentError::Ensure(e.to_string()))?,
        }))
        .await?;
    match response {
        CarrierResponseBody::Intent(IntentResult::Accepted) => Ok(route),
        other => Err(ReservoirAttachmentError::Ensure(format!("{other:?}"))),
    }
}
