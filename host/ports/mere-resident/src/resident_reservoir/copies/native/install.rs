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
            if self.picked.is_empty()
                || prior.source != self.source
                || !prior.same(&a.app, plan, self.target.as_ref())
            {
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
            if !matches!(fresh.comparison(), Some((p, target)) if &p == plan && target == self.target)
            {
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
                .any(|entry| entry.same(&a.app, plan, self.target.as_ref()))
            {
                return Err(STALE.into());
            }
            self.check_links(routes, &store, &a).await?;
        }
        r.shared.gate.writable()?;
        let task = match &self.target {
            Some(t) => Task::InstallIn(plan.clone(), t.clone()),
            None => Task::Install(plan.clone()),
        };
        let answer = a.ask(r, routes, readers, task).await?;
        let (confirmed, session) = match (&self.target, answer) {
            (None, Answer::Installed(copy)) => (copy, None),
            (Some(t), Answer::InstalledIn(copy, id))
                if !id.as_uuid().is_nil() && t.existing.is_none_or(|expected| expected == id) =>
            {
                (copy, Some(id))
            },
            _ => {
                return Err(
                    "Missing or mismatched installation receipt. Check the destination.".into(),
                );
            },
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
                .await
                .filter(|endpoint| session.is_none_or(|id| id == endpoint.session));
            let receipt = Receipt {
                owner: a.app.clone(),
                item: plan.item.key.clone(),
                version: plan.version.clone(),
                selected: content(plan, self.target.as_ref()).cloned().collect(),
                session,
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

// Selectors remain in the exact owner comparison. Exclude only the
// declared selector from repeat matching, after binding the actual session.
fn content<'a>(
    plan: &'a Plan,
    target: Option<&'a SessionTarget>,
) -> impl Iterator<Item = &'a String> {
    let selector = target.and_then(|t| t.selector.as_ref());
    plan.selected
        .iter()
        .filter(move |key| Some(*key) != selector)
}

impl Receipt {
    pub(super) fn same(&self, owner: &str, plan: &Plan, target: Option<&SessionTarget>) -> bool {
        self.owner == owner
            && self.item == plan.item.key
            && self.version == plan.version
            && match target {
                None => self.session.is_none(),
                Some(t) => self.session.is_some() && self.session == t.existing,
            }
            && self.selected.iter().eq(content(plan, target))
    }
}

#[test]
fn private_receipts_match_the_session_that_was_written_not_the_picker() {
    let mut plan = Plan {
        item: Item {
            key: "source".into(),
            title: "Title".into(),
        },
        version: "v1".into(),
        destination: "current head".into(),
        selected: vec!["note".into()],
        required: vec![],
        optional: vec![],
        source_node: None,
    };
    // Pre-session receipts have no session field. A scoped request must
    // not adopt one by guessing which destination was used.
    let mut receipt: Receipt = serde_json::from_value(serde_json::json!({
        "owner":"app", "version":"v1", "item":"source", "selected":["note"],
        "confirmed":{"key":"new","node":null},"source":null,"destination":null,
    }))
    .unwrap();
    let a = SessionId::new();
    let mut target = SessionTarget {
        existing: Some(a),
        selector: None,
    };
    assert!(receipt.same("app", &plan, None));
    assert!(!receipt.same("app", &plan, Some(&target)));
    receipt.session = Some(a);
    let bytes = serde_json::to_vec(&receipt).unwrap();
    let saved: Receipt = serde_json::from_slice(&bytes).unwrap();
    assert!(saved.same("app", &plan, Some(&target)));
    assert!(!saved.same("app", &plan, None));
    target.selector = Some("where".into());
    plan.selected.push("where".into());
    plan.destination = "later head".into();
    assert!(saved.same("app", &plan, Some(&target)));
    assert!(!saved.same("other", &plan, Some(&target)));
    plan.version = "v2".into();
    assert!(!saved.same("app", &plan, Some(&target)));
    plan.version = "v1".into();
    plan.selected.remove(0);
    assert!(!saved.same("app", &plan, Some(&target)));
    plan.selected.insert(0, "note".into());
    target.existing = Some(SessionId::new());
    assert!(!saved.same("app", &plan, Some(&target)));
    target.existing = None;
    assert!(!saved.same("app", &plan, Some(&target)));
}
