//! A per-application view, recomputed from the live owners. A link is
//! never a capability. A denied source cannot even trigger target lookup.
use super::homes::Store;
use super::*;
use catchment::HomeId;
use pandect::common_graph::{Assertion, Edge, Kind, Ledger, Reference};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const LINK_INTENT: &str = "mere.reservoir.link";
pub const LINK_SCHEMA: &str = "mere.reservoir.link/v1";
const UNAVAILABLE: &str = "the selected material is unavailable";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Fact {
    pub reference: Reference,
    pub domain: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum History {
    Local,
    Personal,
    Unavailable,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OwnerCoverage {
    pub domain: String,
    pub history: History,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reading {
    pub home: HomeId,
    pub incomplete: bool,
    pub owners: Vec<OwnerCoverage>,
    pub facts: Vec<Fact>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Change {
    Assert {
        source: Reference,
        predicate: Uuid,
        target: Reference,
    },
    Withdraw {
        assertion: Uuid,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkV1 {
    pub schema: String,
    pub observed: ContentHash,
    pub change: Change,
}

impl Reading {
    pub fn stamp(&self) -> Result<ContentHash, String> {
        serde_json::to_vec(self)
            .map(|v| ContentHash::of(&v))
            .map_err(err)
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) async fn ledger(store: &Store, home: HomeId) -> Result<Ledger, String> {
    let mut ledger = Ledger::empty(home);
    if let Some(saved) = store.load_links::<Ledger>(home).await.map_err(err)? {
        let records = store.records_in(home).ok_or(UNAVAILABLE)?;
        ledger.merge(&saved, |id| records.values().any(|r| r.id == id))?;
    }
    Ok(ledger)
}

impl ReservoirEndpoint {
    fn visible(&self, store: &Store, r: &MereRecord) -> bool {
        let (Some(app), Some(routes)) = (&self.application, &self.routes) else {
            return false;
        };
        self.declared(&r.route_key())
            && store.allows_record(r.id, app.as_str())
            && routes.may_read(r, app)
    }

    /// Read only title facts disclosed on the direct graph route. Never
    /// mount a store, mint a session or traverse into another home's links.
    async fn disclose(
        &self,
        store: &Store,
        record: &MereRecord,
        selected: Option<Reference>,
    ) -> Result<Vec<Fact>, String> {
        if !self.visible(store, record) {
            return Err(UNAVAILABLE.into());
        }
        let routes = self.routes.as_ref().ok_or(UNAVAILABLE)?;
        let out = Self::titles(routes, record, selected).await?;
        if !self.visible(store, record) {
            return Err(UNAVAILABLE.into());
        }
        Ok(out)
    }

    pub(super) async fn titles(
        routes: &MereRoutes,
        record: &MereRecord,
        selected: Option<Reference>,
    ) -> Result<Vec<Fact>, String> {
        let mut reading = routes
            .owner_graph(record, selected.map(|r| r.session))
            .await?;
        let mut out = Vec::new();
        for (id, _) in std::mem::take(&mut reading.sessions) {
            if selected.is_some_and(|r| id != r.session) {
                continue;
            }
            if reading.selected != Some(id) {
                reading = routes.owner_graph(record, Some(id)).await?;
            }
            let graph = reading.graph.as_ref().ok_or(UNAVAILABLE)?;
            for (key, node) in graph.nodes() {
                let reference = Reference {
                    store: record.id,
                    session: id,
                    kind: Kind::Surface,
                    node: node.id,
                };
                if selected.is_none_or(|r| r == reference) {
                    out.push(Fact {
                        reference,
                        domain: record.domain.to_string(),
                        label: graph.node_display_label(key),
                    });
                }
            }
            // Domain records can exist without a visible surface. Use the
            // owner's stable resource ID. Never flatten arbitrary properties,
            // the private IRI or facet bodies into the common graph.
            for resource in graph.resource_nodes() {
                let node = resource.id();
                let reference = Reference {
                    store: record.id,
                    session: id,
                    kind: Kind::Resource,
                    node,
                };
                if selected.is_some_and(|r| r != reference) {
                    continue;
                }
                if !graph
                    .resource_facets()
                    .facets_of(&node)
                    .is_some_and(|f| f.iter().next().is_some())
                {
                    continue;
                }
                let label = graph
                    .resource_properties(node)
                    .into_iter()
                    .find(|p| {
                        matches!(
                            p.predicate.as_str(),
                            "http://www.w3.org/2000/01/rdf-schema#label"
                                | "http://purl.org/dc/terms/title"
                                | "https://schema.org/name"
                        )
                    })
                    .map_or_else(|| format!("{} record {}", record.domain, node), |p| p.value);
                out.push(Fact {
                    reference,
                    domain: record.domain.to_string(),
                    label,
                });
            }
        }
        Ok(out)
    }

    async fn resolve(&self, store: &Store, reference: Reference) -> Result<Fact, String> {
        let record = store
            .all_records()
            .find(|r| r.id == reference.store)
            .ok_or(UNAVAILABLE)?;
        self.disclose(store, record, Some(reference))
            .await
            .map_err(|_| UNAVAILABLE)?
            .pop()
            .ok_or_else(|| UNAVAILABLE.into())
    }

    pub(super) async fn reading(
        &self,
        store: &Store,
        home: HomeId,
        links: &Ledger,
    ) -> Result<Reading, String> {
        let app = self.application.as_ref().ok_or(UNAVAILABLE)?;
        if !store
            .home(home)
            .is_some_and(|h| h.access.allows(app.as_str()))
        {
            return Err(UNAVAILABLE.into());
        }
        let mut owners = Vec::new();
        let mut facts = BTreeMap::new();
        let mut incomplete = false;
        let records = store.records_in(home).ok_or(UNAVAILABLE)?;
        for record in records.values() {
            if let Some(routes) = &self.routes
                && self.declared(&record.route_key())
                && store.allows_record(record.id, app.as_str())
                && routes.may_list(record, app)
            {
                let (detail, missing) = routes.history_detail(record).await;
                incomplete |= missing;
                owners.push(OwnerCoverage {
                    domain: record.domain.to_string(),
                    history: routes.history_mode(record).await,
                    detail,
                });
            }
            match self.disclose(store, record, None).await {
                Ok(nodes) => facts.extend(nodes.into_iter().map(|n| (n.reference, n))),
                Err(_) => incomplete = true,
            }
        }
        // Only a link whose source was independently visible may request
        // one additional title from an independently accessible owner.
        let sources: BTreeSet<_> = facts.keys().copied().collect();
        for edge in
            links.project(|r| sources.contains(&r) || !records.values().any(|d| d.id == r.store))
        {
            if let Edge::Visible(a) = edge
                && !facts.contains_key(&a.target)
                && let Ok(fact) = self.resolve(store, a.target).await
            {
                facts.insert(a.target, fact);
            }
        }
        let mut allowed = BTreeSet::new();
        let stores: BTreeSet<_> = facts.keys().map(|r| r.store).collect();
        if let Some(routes) = &self.routes {
            for record in store.all_records().filter(|r| stores.contains(&r.id)) {
                if self.visible(store, record)
                    && routes.history_mode(record).await != History::Unavailable
                {
                    allowed.insert(record.id);
                } else {
                    incomplete = true
                }
            }
        }
        facts.retain(|r, _| allowed.contains(&r.store));
        let edges = links.project(|r| facts.contains_key(&r));
        let targets: BTreeSet<_> = edges
            .iter()
            .filter_map(|e| match e {
                Edge::Visible(a) => Some(a.target),
                Edge::Restricted { .. } => None,
            })
            .collect();
        facts.retain(|r, _| sources.contains(r) || targets.contains(r));
        incomplete |= edges.iter().any(|e| matches!(e, Edge::Restricted { .. }));
        self.shared.gate.writable()?;
        Ok(Reading {
            home,
            incomplete,
            owners,
            facts: facts.into_values().collect(),
            edges,
        })
    }

    pub(super) async fn read(&self, home: HomeId) -> Result<Reading, String> {
        let store = self.shared.store().await?;
        let ledger = ledger(&store, home).await.map_err(|_| UNAVAILABLE)?;
        self.reading(&store, home, &ledger).await
    }

    async fn change(&self, home: HomeId, request: LinkV1) -> Result<IntentResult, String> {
        if request.schema != LINK_SCHEMA {
            return Err("unknown link request".into());
        }
        let app = self.application.as_ref().ok_or(UNAVAILABLE)?;
        let mut store = self.shared.store().await?;
        let mut links = ledger(&store, home).await.map_err(|_| UNAVAILABLE)?;
        let reading = self.reading(&store, home, &links).await?;
        if reading.stamp()? != request.observed {
            return Ok(IntentResult::stale(EPOCH, self.revision()));
        }
        let (source, target) = match &request.change {
            Change::Assert { source, target, .. } => (*source, *target),
            Change::Withdraw { assertion } => {
                let a = links.held(*assertion).ok_or(UNAVAILABLE)?;
                (a.source, a.target)
            },
        };
        if store.home_of(source.store) != Some(home) {
            return Err(UNAVAILABLE.into());
        }
        self.resolve(&store, source).await?;
        self.resolve(&store, target).await?;
        match request.change {
            Change::Assert { predicate, .. } => {
                links.assert(Assertion {
                    id: Uuid::new_v4(),
                    source,
                    predicate,
                    target,
                    via: app.to_string(),
                    created_at_ms: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(err)?
                        .as_millis() as u64,
                })?;
            },
            Change::Withdraw { assertion } => {
                links.withdraw(assertion);
            },
        }
        self.shared.gate.writable()?;
        store.save_links(home, &links).await.map_err(err)?;
        self.shared.changed.notify_one();
        self.shared.revision.fetch_add(1, Ordering::SeqCst);
        Ok(IntentResult::Accepted)
    }

    pub(super) fn link(&self, intent: IntentInvocation) -> Result<IntentResult, String> {
        let Some(home) = Self::parse_home(&intent.session) else {
            return Ok(IntentResult::Rejected {
                reason: "expected a common graph".into(),
            });
        };
        if intent.target != RESERVOIR_INSTANCE
            || intent.observed_epoch != EPOCH
            || intent.observed_revision != self.revision()
        {
            return Ok(IntentResult::stale(EPOCH, self.revision()));
        }
        let request = chirograph::wire::decode(&intent.payload).map_err(err);
        Ok(request
            .and_then(|r| self.run(self.change(home, r)))
            .unwrap_or_else(|reason| IntentResult::Rejected { reason }))
    }
}
