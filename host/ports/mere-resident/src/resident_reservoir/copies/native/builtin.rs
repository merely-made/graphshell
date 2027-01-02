//! Private projects and personal facts are installed resident owners. Their
//! work stays local, not in the app mailbox. Only this desk can invoke them.
use super::*;
use crate::domain_client::DomainClient;
use crate::resident_mere::owner_route::imports::ImportDoor;
use kernel::graph::Graph;
mod facts;
mod projects;
#[cfg(test)]
mod tests;

type Client = DomainClient<ImportDoor>;
pub(super) fn owns(domain: &DomainId) -> bool {
    matches!(
        domain.as_str(),
        mere_projects::DOMAIN | personal_facts::DOMAIN
    )
}

impl Access {
    pub(super) fn internal(&self) -> bool {
        self.provider.is_nil() && owns(&self.domain)
    }
    pub(super) async fn ask(
        &self,
        r: &ResidentReservoir,
        routes: &MereRoutes,
        readers: &Readers,
        task: Task,
    ) -> Result<Answer, String> {
        if !self.internal() {
            let answer = r.shared.imports.ask(self, task).await?;
            if !matches!(&answer, Answer::Installed(_) | Answer::InstalledIn(..)) {
                let store = r.shared.store().await?;
                self.check(routes, &store, readers).await?;
            }
            return Ok(answer);
        }
        if matches!(task, Task::InstallIn(..)) {
            return Err(STALE.into());
        }
        // No external call while holding the policy guard. Excludes home
        // policy and replication changes until the domain write finishes.
        let store = r.shared.store().await?;
        self.check(routes, &store, readers).await?;
        let record = |home: &Home| {
            store
                .records_in(home.id)
                .and_then(|m| m.get(&self.domain))
                .ok_or(STALE)
        };
        let from = record(&self.source.home)?;
        let to = record(&self.destination.home)?;
        let mut pair = Histories {
            from,
            to,
            routes,
            source: routes.import_client(from, false).await?,
            dest: routes.import_client(to, false).await?,
        };
        let check = || r.shared.gate.writable();
        let answer = match self.domain.as_str() {
            mere_projects::DOMAIN => Box::pin(projects::answer(&mut pair, task, check)).await?,
            personal_facts::DOMAIN => Box::pin(facts::answer(&mut pair, task, check)).await?,
            _ => return Err(STALE.into()),
        };
        if !matches!(&answer, Answer::Installed(_) | Answer::InstalledIn(..)) {
            self.check(routes, &store, readers).await?;
        }
        Ok(answer)
    }
}

struct Histories<'a> {
    from: &'a MereRecord,
    to: &'a MereRecord,
    routes: &'a MereRoutes,
    source: Option<Client>,
    dest: Option<Client>,
}
impl Histories<'_> {
    async fn writer(&mut self) -> Result<&mut Client, String> {
        if self.dest.is_none() {
            self.dest = self.routes.import_client(self.to, true).await?;
        }
        self.dest.as_mut().ok_or_else(|| STALE.into())
    }
}

async fn one(client: &mut Option<Client>) -> Result<Graph, String> {
    let Some(client) = client else {
        return Ok(Graph::default());
    };
    client.refresh().await?;
    if client.concurrent() {
        return Err("Resolve competing owner histories before copying.".into());
    }
    client.graph()
}

fn fingerprint(data: &impl Serialize) -> Result<String, String> {
    serde_json::to_vec(data)
        .map(|b| blake3::hash(&b).to_hex().to_string())
        .map_err(|e| e.to_string())
}

fn title(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn request(task: &Task) -> (&str, &[String]) {
    match task {
        Task::Catalog | Task::InstallIn(..) => unreachable!(),
        Task::Plan(key, options) => (key, options),
        Task::Install(plan) => (&plan.item.key, &plan.selected),
    }
}
