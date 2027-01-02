//! Disclosure and installation are two distinct decisions. A comparison
//! borrows the exact connected owner that made it, even after app restarts.
use super::super::imports::{Answer, Confirmed, Item, Location, Pair, Plan, SessionTarget, Task};
use super::*;
mod builtin;
mod install;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub(in crate::resident_reservoir) struct Access {
    pub(in crate::resident_reservoir) app: String,
    pub(in crate::resident_reservoir) provider: Uuid,
    persona: PersonaId,
    domain: DomainId,
    source: Policy,
    destination: Policy,
    readers: Readers,
}

impl Access {
    pub(in crate::resident_reservoir) fn pair(&self) -> Pair {
        let at = |home: &Home| Location {
            persona: self.persona,
            home: home.id,
        };
        Pair {
            source: at(&self.source.home),
            destination: at(&self.destination.home),
            widening: self.source.wider(&self.destination),
        }
    }
    async fn check(
        &self,
        routes: &MereRoutes,
        store: &Store,
        readers: &Readers,
    ) -> Result<(), String> {
        for expected in [&self.source, &self.destination] {
            let record = store
                .records_in(expected.home.id)
                .and_then(|r| r.get(&self.domain))
                .ok_or(STALE)?;
            let owner_ok = if self.internal() {
                routes.import_owner(record)
            } else {
                store.allows_record(record.id, &self.app)
                    && routes.may_read(record, &AppId::new(self.app.as_str()))
            };
            if !owner_ok || Policy::read(readers, routes, store, record).await? != *expected {
                return Err(STALE.into());
            }
        }
        Ok(())
    }
    pub(in crate::resident_reservoir) async fn verify(
        &self,
        endpoint: &ReservoirEndpoint,
    ) -> Result<(), String> {
        let store = endpoint.shared.store().await?;
        let routes = endpoint.routes.as_ref().ok_or(STALE)?;
        for expected in [&self.source, &self.destination] {
            let record = store
                .records_in(expected.home.id)
                .and_then(|r| r.get(&self.domain))
                .ok_or(STALE)?;
            if !endpoint.declared(&record.route_key()) {
                return Err(STALE.into());
            }
        }
        self.check(routes, &store, &self.readers).await
    }
}

pub(super) fn apps(domain: &str) -> &'static [&'static str] {
    match domain {
        "music" => &["woodshed", "hocket"],
        "listening" => &["redshank"],
        "conversations" => &["signalman"],
        "worlds" => &["isocosm"],
        "divination" => &["cleromancy"],
        "notes" => &["knot-editor"],
        mere_projects::DOMAIN => &["Private projects"],
        personal_facts::DOMAIN => &["Personal facts"],
        _ => &[],
    }
}

#[derive(Default)]
pub(super) struct Native {
    paths: Vec<(String, Uuid, DomainId, HomeId, HomeId)>,
    active: Option<Access>,
    catalog: Vec<Item>,
    plan: Option<Plan>,
    target: Option<SessionTarget>,
    approved: bool,
    previous: Option<Receipt>,
    source: Option<Reference>,
    links: Vec<(Assertion, String, Option<Reference>)>,
    picked: BTreeSet<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Receipt {
    owner: String,
    version: String,
    item: String,
    selected: Vec<String>,
    confirmed: Confirmed,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<SessionId>,
    source: Option<Reference>,
    destination: Option<Reference>,
}

impl Native {
    pub(super) fn in_review(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn extend(
        &mut self,
        reservoir: &ResidentReservoir,
        store: &Store,
        text: &mut String,
        actions: &mut Vec<String>,
    ) {
        for home in store.homes() {
            let Some(records) = store.records_in(home.id) else {
                continue;
            };
            for domain in records.keys() {
                for &app in apps(domain.as_str()) {
                    let provider = if builtin::owns(domain) {
                        Some(Uuid::nil())
                    } else {
                        reservoir.shared.imports.provider(app)
                    };
                    let Some(provider) = provider else {
                        text.push_str(&format!(
                            "{} · {app}: open this owner to compare copies.\n",
                            home.name
                        ));
                        continue;
                    };
                    let mut found = false;
                    for dest in store.homes().filter(|d| d.id != home.id) {
                        if store
                            .records_in(dest.id)
                            .is_some_and(|r| r.contains_key(domain))
                        {
                            self.paths.push((
                                app.into(),
                                provider,
                                domain.clone(),
                                home.id,
                                dest.id,
                            ));
                            actions.push(format!(
                                "{} · {app} → {} · {}",
                                home.name, dest.name, dest.id.0
                            ));
                            found = true;
                        }
                    }
                    if !found {
                        text.push_str(&format!(
                            "{} · {app}: open another Mere in this owner first.\n",
                            home.name
                        ));
                    }
                }
            }
        }
    }
    pub(super) async fn respond(
        &mut self,
        r: &ResidentReservoir,
        routes: &MereRoutes,
        readers: &Readers,
        i: usize,
    ) -> Result<(String, Vec<String>), String> {
        let Some(access) = self.active.clone() else {
            let (app, provider, domain, from, to) = self.paths.get(i).cloned().ok_or(STALE)?;
            let store = r.shared.store().await?;
            let get = |id| {
                store
                    .records_in(id)
                    .and_then(|m| m.get(&domain))
                    .ok_or(STALE)
            };
            let source = Policy::read(readers, routes, &store, get(from)?).await?;
            let destination = Policy::read(readers, routes, &store, get(to)?).await?;
            let access = Access {
                app,
                provider,
                domain,
                persona: r.persona(),
                readers: readers.clone(),
                source,
                destination,
            };
            access.check(routes, &store, readers).await?;
            drop(store);
            let Answer::Catalog(items) = access.ask(r, routes, readers, Task::Catalog).await?
            else {
                return Err(STALE.into());
            };
            validate_items(&items)?;
            let text = format!(
                "{}\nChoose one saved item. {} available.",
                access.label(),
                items.len()
            );
            let mut counts = BTreeMap::new();
            for item in &items {
                *counts.entry(&item.title).or_insert(0usize) += 1;
            }
            let actions = items
                .iter()
                .map(|item| {
                    if counts[&item.title] == 1 {
                        item.title.clone()
                    } else {
                        let id = blake3::hash(item.key.as_bytes()).to_hex();
                        format!("{} · {}", item.title, &id[..12])
                    }
                })
                .collect();
            self.active = Some(access);
            self.catalog = items;
            return Ok((text, actions));
        };
        {
            let store = r.shared.store().await?;
            access.check(routes, &store, readers).await?;
        }
        if let Some(plan) = self.plan.as_ref() {
            let n = plan.optional.len();
            let end = n + self.links.len();
            if i < n {
                let key = plan.item.key.clone();
                let mut selected = plan.selected.clone();
                let option = plan.optional[i].key.clone();
                if selected.contains(&option) {
                    selected.retain(|k| k != &option)
                } else {
                    selected.push(option)
                }
                selected.sort();
                self.prepare(r, routes, readers, &access, key, selected)
                    .await?;
            } else if plan.destination.is_empty() {
                return Err(STALE.into());
            } else if i < end {
                if !self.picked.remove(&(i - n)) {
                    self.picked.insert(i - n);
                }
                self.approved = false;
            } else if i == end && (self.previous.is_none() || !self.picked.is_empty()) {
                self.approved = !self.approved;
            } else if i == end + 1 && self.approved {
                let review = std::mem::take(self);
                return review
                    .commit(r, routes, readers, access)
                    .await
                    .map(|s| (s, vec![]));
            } else {
                return Err(
                    "Approve the reviewed content and audience before making the copy.".into(),
                );
            }
        } else {
            let key = self.catalog.get(i).ok_or(STALE)?.key.clone();
            self.prepare(r, routes, readers, &access, key, vec![])
                .await?;
        }
        self.show(&access)
    }

    async fn prepare(
        &mut self,
        r: &ResidentReservoir,
        routes: &MereRoutes,
        readers: &Readers,
        a: &Access,
        key: String,
        selected: Vec<String>,
    ) -> Result<(), String> {
        let Some((plan, target)) = a
            .ask(
                r,
                routes,
                readers,
                Task::Plan(key.clone(), selected.clone()),
            )
            .await?
            .comparison()
        else {
            return Err(STALE.into());
        };
        if plan.item.key != key
            || target.as_ref().is_some_and(|t| {
                plan.destination.is_empty()
                    || t.existing.is_some_and(|id| id.as_uuid().is_nil())
                    || t.selector.as_ref().is_some_and(|s| !selected.contains(s))
            })
            || plan.selected != selected
            || plan.version.is_empty()
            || plan
                .required
                .iter()
                .any(|l| l.trim().is_empty() || l.chars().any(char::is_control))
            || (plan.destination.is_empty() && plan.optional.is_empty())
            || !self.catalog.contains(&plan.item)
            || selected
                .iter()
                .any(|k| !plan.optional.iter().any(|o| &o.key == k))
        {
            return Err(STALE.into());
        }
        validate_items(&plan.optional)?;
        let store = r.shared.store().await?;
        if plan.destination.is_empty() {
            self.target = None;
            self.previous = None;
            self.approved = false;
            self.source = None;
            self.picked.clear();
            self.links.clear();
            self.plan = Some(plan);
            return Ok(());
        }
        let receipts = a.receipts(r).await?;
        self.previous = receipts
            .iter()
            .find(|entry| entry.same(&a.app, &plan, target.as_ref()))
            .cloned();
        self.target = target;
        self.approved = false;
        self.picked.clear();
        self.links.clear();
        self.source = a
            .resolve(routes, &store, false, plan.source_node.as_deref())
            .await;
        if let Some(source) = self.source {
            let originals = ledger(&store, a.source.home.id).await?;
            for edge in originals.project(|_| true) {
                if let Edge::Visible(link) = edge
                    && link.source == source
                    && let Some(title) = label(routes, &store, link.target).await
                {
                    let mut targets = BTreeSet::new();
                    for entry in &receipts {
                        if entry.source == Some(link.target)
                            && let Some(target) = entry.destination
                            && label(routes, &store, target).await.is_some()
                        {
                            targets.insert(target);
                        }
                    }
                    for target in targets {
                        let copy = label(routes, &store, target).await.ok_or(STALE)?;
                        self.links.push((link.clone(), copy, Some(target)))
                    }
                    self.links.push((link, title, None))
                }
            }
        }
        self.plan = Some(plan);
        Ok(())
    }

    fn show(&self, a: &Access) -> Result<(String, Vec<String>), String> {
        let plan = self.plan.as_ref().ok_or(STALE)?;
        let mut text = format!(
            "{}\n{} · new history at this saved version.\nRequired:\n{}",
            a.label(),
            plan.item.title,
            plan.required.join("\n")
        );
        let mut actions = vec![];
        for extra in &plan.optional {
            let mark = if plan.selected.contains(&extra.key) {
                "Included"
            } else {
                "Include"
            };
            actions.push(format!("{mark} · {}", extra.title));
        }
        if plan.destination.is_empty() {
            return Ok((text, actions));
        }
        if let Some(prior) = self.previous.as_ref() {
            text.push_str("\nAlready copied. The earlier copy is unchanged.");
            if prior.destination.is_none() || prior.source != self.source || self.links.is_empty() {
                return Ok((text, actions));
            }
            text.push_str(" Review links for the earlier copy separately.");
        }
        for (i, (edge, name, target)) in self.links.iter().enumerate() {
            let mark = if self.picked.contains(&i) {
                "Included"
            } else {
                "Include"
            };
            let kind = if target.is_some() {
                "confirmed copy"
            } else {
                "cross-Mere original"
            };
            actions.push(format!("{mark} · {} → {name} · {kind}", edge.predicate));
        }
        if self.previous.is_some() {
            if !self.picked.is_empty() {
                actions.push(if self.approved {
                    "Withdraw approval".into()
                } else {
                    "Approve links and destination audience".into()
                });
                if self.approved {
                    actions.push("Save links only".into());
                }
            }
            return Ok((text, actions));
        }
        let audience = if a.pair().widening {
            "including possible wider access or replication"
        } else {
            "with this destination audience"
        };
        actions.push(if self.approved {
            "Withdraw approval".into()
        } else {
            format!("Approve selected content {audience}")
        });
        if self.approved {
            actions.push("Make independent copy".into());
        }
        Ok((text, actions))
    }
}

impl Access {
    fn label(&self) -> String {
        format!(
            "{} · {}\nSource: {}\nDestination: {}\nOriginals and prior copies remain unchanged.",
            self.app,
            self.domain,
            self.source.label(),
            self.destination.label()
        )
    }
}

fn validate_items(items: &[Item]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    for i in items {
        if i.key.is_empty()
            || i.title.trim().is_empty()
            || !keys.insert(&i.key)
            || i.title.chars().any(char::is_control)
        {
            return Err("The owner returned ambiguous choices.".into());
        }
    }
    Ok(())
}
