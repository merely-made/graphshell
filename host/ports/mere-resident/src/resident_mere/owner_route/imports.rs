//! Private, in-process owner path for the two resident-owned domains.
//! OwnerRoute::answer never exposes this door. Use the normal candidate,
//! validator, media, custody and revision checks, including on read-back.
use super::*;
use crate::domain_client::{DomainClient, DomainDoor};

pub(crate) struct ImportDoor {
    reader: Reader,
    gate: Gate,
}

impl DomainDoor for ImportDoor {
    async fn projections(&mut self) -> Result<Vec<ProjectionRequest>, String> {
        self.gate.check()?;
        let descriptor = match &self.reader {
            Reader::Local(endpoint) => endpoint.describe(),
            Reader::Replica(endpoint) => endpoint.describe(),
        };
        Ok(descriptor
            .projections
            .into_iter()
            .map(|o| o.request)
            .collect())
    }
    async fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        read!(self, endpoint => endpoint.snapshot(request))
    }
    async fn resource(&mut self, request: ResourceRequest) -> Result<Vec<u8>, String> {
        let response = read!(self, endpoint => endpoint.resource(request))?;
        Ok(response.bytes)
    }
    async fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        read!(self, endpoint => endpoint.invoke(intent))
    }
}

impl MereRoutes {
    /// Only the trusted selector receives these labels. Resolve against the
    /// same unlocked authority which admits new personal-facts subjects.
    pub(crate) fn import_profiles(&self) -> Vec<(personae::ProfileId, String)> {
        let (Some(host), Some(check)) = (&self.inner.profile_subjects, &self.inner.profile_lookup)
        else {
            return Vec::new();
        };
        if host.is_locked() {
            return Vec::new();
        }
        let Ok(snap) = host.snapshot() else {
            return Vec::new();
        };
        snap.profiles
            .into_iter()
            .filter_map(|p| {
                let id = personae::ProfileId(p.id);
                check(&id)
                    .is_ok_and(|ok| ok)
                    .then_some((id, p.display_name))
            })
            .collect()
    }

    pub(crate) fn import_owner(&self, record: &MereRecord) -> bool {
        matches!(
            record.domain.as_str(),
            mere_projects::DOMAIN | personal_facts::DOMAIN
        ) && record.persona == self.persona()
            && self.homes().and_then(|h| h.home(record)).is_ok()
            && self
                .registered_domains()
                .iter()
                .any(|d| d.domain == record.domain.as_str() && d.owner.as_deref() == Some("mere"))
    }

    // An empty local history has no endpoint. Comparing it must not mint.
    pub(crate) async fn import_client(
        &self,
        record: &MereRecord,
        write: bool,
    ) -> Result<Option<DomainClient<ImportDoor>>, String> {
        if !self.import_owner(record) {
            return Err("This is not a resident-owned history.".into());
        }
        let domain = record.domain.as_str();
        let key = record.route_key();
        let local = self.inner.served.lock().await.get(&key).cloned();
        let (reader, gate) = if let Some(shared) = local {
            if shared.mere != record.id
                || shared.persona != record.persona
                || !shared.domain_bound()
            {
                return Err("The selected domain changed.".into());
            }
            shared.custody.writable()?;
            let attached = match shared
                .sessions()
                .latest_live()
                .await
                .map_err(|e| e.to_string())?
            {
                Some(live) => live.session_id,
                None if write => shared.latest(OWNER_APPLICATION).await?,
                None => return Ok(None),
            };
            let endpoint = MereEndpoint::owner(shared.clone(), attached).await?;
            (Reader::Local(Box::new(endpoint)), Gate::Local(shared))
        } else {
            let graph = self
                .inner
                .causal_served
                .lock()
                .await
                .get(&key)
                .cloned()
                .ok_or("This history is unavailable.")?;
            graph.check_access()?;
            let view = graph.view().await?;
            if !view.pending.is_empty() || !view.rejected.is_empty() {
                return Err("Resolve this incomplete project history before copying.".into());
            }
            if view.accepted.is_empty() {
                if !write {
                    return Ok(None);
                }
                graph
                    .author(causal_endpoint::initial_session(record))
                    .await?;
            }
            let blobs = self.inner.domain_blobs.clone();
            let endpoint = tokio::task::block_in_place(|| {
                CausalEndpoint::owner(graph.clone(), record.clone(), blobs, None)
            })?;
            (Reader::Replica(Box::new(endpoint)), Gate::Replica(graph))
        };
        let client = DomainClient::over(
            ImportDoor { reader, gate },
            domain,
            OWNER_APPLICATION.into(),
        );
        Ok(Some(client))
    }
}
