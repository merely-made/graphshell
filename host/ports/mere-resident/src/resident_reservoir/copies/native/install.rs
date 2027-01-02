use super::*;
impl Access {
    fn slot(&self) -> String {
        format!(
            "mere/imports/v1/{}/{}",
            self.source.home.id.0, self.destination.home.id.0
        )
    }
    pub(super) async fn receipts(&self, r: &ResidentReservoir) -> Result<Vec<Receipt>, String> {
        r.shared
            .receipts
            .load(&self.slot())
            .await
            .map_err(|e| e.to_string())
            .map(Option::unwrap_or_default)
    }
    pub(super) async fn resolve(
        &self,
        routes: &MereRoutes,
        store: &Store,
        to: bool,
        raw: Option<&str>,
    ) -> Option<Reference> {
        use pandect::common_graph::Kind;
        let key = raw?;
        let home = if to {
            self.destination.home.id
        } else {
            self.source.home.id
        };
        let record = store.records_in(home)?.get(&self.domain)?;
        let mut reading = routes.owner_graph(record, None).await.ok()?;
        let mut found = None;
        for (session, _) in std::mem::take(&mut reading.sessions) {
            if reading.selected != Some(session) {
                reading = routes.owner_graph(record, Some(session)).await.ok()?;
            }
            let graph = reading.graph.as_ref()?;
            let mk = |node, kind| Reference {
                store: record.id,
                session,
                node,
                kind,
            };
            for n in graph.resource_nodes() {
                if (n.id().to_string() == key || n.canonical_iri() == key)
                    && found.replace(mk(n.id(), Kind::Resource)).is_some()
                {
                    return None;
                }
            }
            for (_, n) in graph.nodes() {
                if (n.id.to_string() == key || n.url().to_string() == key)
                    && found.replace(mk(n.id, Kind::Surface)).is_some()
                {
                    return None;
                }
            }
        }
        found
    }
}

impl Native {
    pub(super) async fn commit(
        self,
        r: &ResidentReservoir,
        routes: &MereRoutes,
        readers: &Readers,
        a: Access,
    ) -> Result<String, String> {
        let plan = self.plan.as_ref().ok_or(STALE)?;
        if let Some(prior) = self.previous.as_ref() {
            if self.picked.is_empty() || prior.source != self.source || !prior.same(&a, plan) {
                return Err(STALE.into());
            }
            let fresh = a
                .ask(
                    r,
                    routes,
                    readers,
                    Task::Plan(plan.item.key.clone(), plan.selected.clone()),
                )
                .await?;
            if !matches!(fresh,Answer::Plan(p) if &p==plan) {
                return Err(STALE.into());
            }
            let mut store = r.shared.store().await?;
            a.check(routes, &store, readers).await?;
            if !a.receipts(r).await?.contains(prior) {
                return Err(STALE.into());
            }
            self.check_links(routes, &store, &a).await?;
            self.write_links(r, routes, &mut store, &a, prior.destination.ok_or(STALE)?)
                .await?;
            return Ok("Links saved. The earlier copy was not imported again.".into());
        }
        {
            let store = r.shared.store().await?;
            a.check(routes, &store, readers).await?;
            if a.receipts(r)
                .await?
                .iter()
                .any(|entry| entry.same(&a, plan))
            {
                return Err(STALE.into());
            }
            self.check_links(routes, &store, &a).await?;
        }
        r.shared.gate.writable()?;
        let Answer::Installed(confirmed) = a
            .ask(r, routes, readers, Task::Install(plan.clone()))
            .await?
        else {
            return Err("Missing installation receipt. Check the destination.".into());
        };
        if confirmed.key.is_empty() || confirmed.key == plan.item.key {
            return Err(
                "The owner did not confirm a fresh identity. Inspect the destination.".into(),
            );
        }
        let report = format!(
            "{} confirmed a new copy of {} in {}.",
            a.app, plan.item.title, a.destination.home.name
        );
        let result = async {
            let mut store = r.shared.store().await?;
            let destination = a
                .resolve(routes, &store, true, confirmed.node.as_deref())
                .await;
            let receipt = Receipt {
                owner: a.app.clone(),
                item: plan.item.key.clone(),
                version: plan.version.clone(),
                selected: plan.selected.clone(),
                source: self.source,
                destination,
                confirmed,
            };
            let mut receipts = a.receipts(r).await?;
            receipts.push(receipt.clone());
            r.shared
                .receipts
                .save(&a.slot(), &receipts)
                .await
                .map_err(|e| e.to_string())?;
            if !a.receipts(r).await?.contains(&receipt) {
                return Err("receipt not confirmed".to_string());
            }
            if self.picked.is_empty() {
                return Ok("Private receipt saved.".into());
            }
            a.check(routes, &store, readers).await?;
            self.check_links(routes, &store, &a).await?;
            let source = destination.ok_or("New link endpoint unavailable")?;
            self.write_links(r, routes, &mut store, &a, source).await?;
            Ok(format!(
                "Private receipt saved. Confirmed {} links.",
                self.picked.len()
            ))
        }
        .await;
        Ok(match result {
            Ok(note) => format!("{report} {note}"),
            Err(e) => format!(
                "{report} Receipt or links not confirmed: {e}. Check the destination before copying again."
            ),
        })
    }

    async fn write_links(
        &self,
        r: &ResidentReservoir,
        routes: &MereRoutes,
        store: &mut Store,
        a: &Access,
        source: Reference,
    ) -> Result<(), String> {
        label(routes, store, source).await.ok_or(STALE)?;
        let mut graph = ledger(store, a.destination.home.id).await?;
        for i in &self.picked {
            let (edge, _, target) = &self.links[*i];
            let target = target.unwrap_or(edge.target);
            if graph.project(|_| true).iter().any(|e| {
                let Edge::Visible(other) = e else {
                    return false;
                };
                other.source == source
                    && other.target == target
                    && other.predicate == edge.predicate
            }) {
                continue;
            }
            graph.assert(Assertion {
                id: Uuid::new_v4(),
                source,
                target,
                via: "mere-panel".into(),
                predicate: edge.predicate,
                created_at_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|_| STALE)?
                    .as_millis() as u64,
            })?;
        }
        r.shared.gate.writable()?;
        store
            .save_links(a.destination.home.id, &graph)
            .await
            .map_err(|e| e.to_string())?;
        r.shared.revision.fetch_add(1, Ordering::SeqCst);
        r.shared.changed.notify_one();
        Ok(())
    }

    async fn check_links(
        &self,
        routes: &MereRoutes,
        store: &Store,
        a: &Access,
    ) -> Result<(), String> {
        if self.picked.is_empty() {
            return Ok(());
        }
        let graph = ledger(store, a.source.home.id).await?;
        for i in &self.picked {
            let (edge, title, target) = self.links.get(*i).ok_or(STALE)?;
            if graph.held(edge.id) != Some(edge)
                || label(routes, store, target.unwrap_or(edge.target))
                    .await
                    .as_ref()
                    != Some(title)
            {
                return Err(STALE.into());
            }
        }
        Ok(())
    }
}

impl Receipt {
    pub(super) fn same(&self, a: &Access, plan: &Plan) -> bool {
        self.owner == a.app
            && self.item == plan.item.key
            && self.version == plan.version
            && self.selected == plan.selected
    }
}
