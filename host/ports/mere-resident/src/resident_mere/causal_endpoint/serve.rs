use super::*;

impl MereRoutes {
    pub async fn close_domains(&self) -> Result<(), String> {
        let mut errors = Vec::new();
        if let Some(mesh) = self.inner.mesh.get()
            && let Err(reason) = mesh.close().await
        {
            errors.push(format!("personal homes: {reason}"));
        }
        let graphs = std::mem::take(&mut *self.inner.causal_served.lock().await);
        self.inner.logs.lock().await.clear();
        if let Some(review) = self.inner.review.get()
            && let Err(reason) = review.close().await
        {
            errors.push(format!("document review: {reason}"));
        }
        if let Some(history) = self.inner.history.get()
            && let Err(reason) = history.close().await
        {
            errors.push(format!("document history: {reason}"));
        }
        for (domain, graph) in graphs {
            if let Err(reason) = graph.shutdown().await {
                errors.push(format!("{domain}: {reason}"));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(", "))
        }
    }

    pub(crate) fn configures_causal_domains(&self, opening: &str) -> bool {
        !self.inner.causal_domains.is_empty()
            || self.inner.registered.iter().any(|(domain, installed)| {
                let built_in = installed
                    .owner
                    .as_ref()
                    .is_some_and(|o| o.as_str() == "mere");
                installed.causal_history && (domain == opening || !built_in)
            })
    }

    pub(crate) fn uses_causal_store(&self, mere: &MereRecord) -> Result<bool, String> {
        Ok(self
            .inner
            .registered
            .get(mere.domain.as_str())
            .is_some_and(|r| r.causal_history)
            || self.inner.causal_domains.contains(mere.domain.as_str())
            || self.has_causal_store(mere)?)
    }

    pub(super) fn has_causal_store(&self, mere: &MereRecord) -> Result<bool, String> {
        let dir = catchment::mere_dir(&self.inner.shared_root, self.persona(), mere.id);
        let file = dir.join("causal.redb");
        file.try_exists().map_err(|e| e.to_string())
    }

    pub(in crate::resident_mere) async fn serve_causal(
        &self,
        record: &MereRecord,
        keys: &ReservoirCustody,
        carried: Option<Vec<Carried>>,
    ) -> Result<ResidentEndpointRoute, String> {
        let domain = record.domain.as_str();
        let route_key = record.route_key();
        let route = ResidentEndpointRoute::new(mere_route_id(&route_key), MERE_NOTICE_POLL)
            .map_err(|e| e.to_string())?;
        let mut served = self.inner.causal_served.lock().await;
        if served.contains_key(&route_key) {
            return Ok(route);
        }
        let (sync, signer) = self
            .inner
            .domain_transport
            .as_ref()
            .ok_or("this domain requires its configured personal sync host")?;
        let catalog = self
            .inner
            .catalog
            .upgrade()
            .ok_or("the application catalog is closed")?;
        if carried.is_some() {
            self.begin_carrying(record)?;
        }
        let graph = Arc::new(
            self.attach_domain(record, keys, sync.clone(), signer.clone())
                .await?,
        );
        if let Some(sessions) = carried
            && let Err(reason) = self.carry(record, &graph, sessions).await
        {
            graph.shutdown().await?;
            return Err(reason);
        }
        let home_access = self.homes()?.guard(record)?;
        let register =
            |catalog: &mut graphshell_host::endpoint_catalog::ResidentEndpointCatalog| {
                let graph = graph.clone();
                let door = route.id().to_string();
                let grants = self.inner.grants.clone();
                let mere = record.clone();
                let access = home_access.clone();
                let blobs = self.inner.domain_blobs.clone();
                catalog.register_resumable_notifying(
                    route.id(),
                    format!("Mere: {domain}"),
                    move |context| {
                        let app = context
                            .application()
                            .ok_or("domain route requires an admitted application")?;
                        let request = AppRequest::new(
                            AppId::new(app),
                            AppRouteId::new(&door).map_err(|e| e.to_string())?,
                        );
                        let mut endpoint = CausalEndpoint {
                            home_access: Some(access.clone()),
                            graph: graph.clone(),
                            grants: Some(grants.clone()),
                            request,
                            mere: mere.clone(),
                            media: media::MediaSession::new(blobs.clone()),
                            polled: None,
                            attached: None,
                            seen: BTreeMap::new(),
                            disclosed: BTreeMap::new(),
                            held: HeldHeads::new(),
                            resources: Default::default(),
                        };
                        let mut view = endpoint.view()?;
                        if view.accepted.is_empty()
                            && view.pending.is_empty()
                            && view.rejected.is_empty()
                        {
                            let line = SessionId(uuid::Uuid::new_v5(
                                &endpoint.mere.id.0,
                                b"initial-session",
                            ));
                            let mint = GraphRecord {
                                line,
                                bases: Vec::new(),
                                event: GraphLineEvent::Mint,
                            };
                            if let Err(reason) = run(endpoint.graph.author(mint)) {
                                view = endpoint.view()?;
                                if !view.heads.contains_key(&line) {
                                    return Err(reason);
                                }
                            } else {
                                view = endpoint.view()?;
                            }
                        }
                        endpoint.attached = lines(&view)
                            .into_iter()
                            .find(|(_, (_, head))| !view.revisions[head].state.trashed)
                            .map(|(id, _)| id);
                        Ok(endpoint)
                    },
                )
            };
        catalog.update(register).await.map_err(|e| e.to_string())?;
        if let Some(remote) = &self.inner.remote {
            let mut catalog = remote.lock().map_err(|_| "remote catalog poisoned")?;
            register(&mut catalog).map_err(|e| e.to_string())?;
        }
        self.inner.grants.grant_default(route.clone());
        for ((id, app), decision) in self.inner.access.lock().await.iter() {
            if *id == record.id {
                self.publish_access(&route_key, app, decision);
            }
        }
        served.insert(route_key, graph);
        Ok(route)
    }
}
