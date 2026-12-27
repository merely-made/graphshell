use crate::domain_client::{ATTEMPTS, DomainClient, DomainDoor, MOVED, ensure_domain};
use catchment::MereBlobRef;
use graphshell_door::projection::AppBrokerClient;
use kernel::graph::Graph;
use mere_checkout::{Bodies, Captured, Checkout, OpenBuffer, Stamp};
use mere_projects::{PrivateDraft, ProjectReference, Projects, Record, Revision};
use ostiary::app_admission::AppId;
use ostiary::declaration::AppDeclaration;
use std::collections::{BTreeMap, BTreeSet};

const TITLE: &str = "Projects";

pub struct ProjectsClient<D> {
    client: DomainClient<D>,
}

impl ProjectsClient<AppBrokerClient> {
    pub async fn open(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
    ) -> Result<Self, String> {
        ensure_domain(endpoint, &app, &declaration, mere_projects::DOMAIN).await?;
        let client = DomainClient::open(endpoint, app, declaration, mere_projects::DOMAIN).await?;
        Ok(Self { client })
    }

    pub async fn close(self) -> Result<(), String> {
        self.client.close().await
    }
}

impl<D: DomainDoor> ProjectsClient<D> {
    pub fn over(client: DomainClient<D>) -> Self {
        Self { client }
    }

    pub async fn projects(&mut self) -> Result<Projects, String> {
        let mut held = Projects::default();
        for graph in self.client.heads().await?.values() {
            join(&mut held, mere_projects::read(graph)?);
        }
        Ok(held)
    }

    pub async fn save_reference(
        &mut self,
        reference: &ProjectReference,
    ) -> Result<Revision, String> {
        let revision = reference.revision()?;
        let mut added = Projects::default();
        added.references.insert(revision, reference.clone());
        self.save(added).await?;
        Ok(revision)
    }

    pub async fn save_draft(&mut self, draft: &PrivateDraft) -> Result<Revision, String> {
        let revision = draft.revision()?;
        let mut added = Projects::default();
        added.drafts.insert(revision, draft.clone());
        self.save(added).await?;
        Ok(revision)
    }

    async fn save(&mut self, added: Projects) -> Result<(), String> {
        for _ in 0..ATTEMPTS {
            let mut held = self.projects().await?;
            join(&mut held, added.clone());
            let write = |graph: &mut Graph| write_missing(graph, &held);
            let saved = if self.client.concurrent() {
                self.client.resolve(write).await
            } else {
                self.client.edit(TITLE, write).await
            };
            match saved {
                Err(reason) if reason == MOVED => {},
                saved => return saved,
            }
        }
        Err(MOVED.into())
    }

    pub async fn capture(
        &mut self,
        checkout: &Checkout,
        reference: Revision,
        stamp: Stamp,
        follows: BTreeSet<Revision>,
        buffers: Vec<OpenBuffer>,
    ) -> Result<(Revision, Captured), String> {
        let held = self.projects().await?;
        let reference = held
            .references
            .get(&reference)
            .ok_or("that project is not held here")?;
        let earlier: BTreeMap<Revision, PrivateDraft> = follows
            .into_iter()
            .map(|revision| {
                let draft = held
                    .drafts
                    .get(&revision)
                    .ok_or("an earlier draft is not held here")?;
                Ok((revision, draft.clone()))
            })
            .collect::<Result<_, &str>>()?;
        let captured = checkout.capture(reference, stamp, &earlier, buffers, &mut self.bodies())?;
        let revision = self.save_draft(&captured.draft).await?;
        Ok((revision, captured))
    }

    pub fn bodies(&mut self) -> impl Bodies + '_ {
        DomainBodies(&mut self.client)
    }
}

struct DomainBodies<'a, D>(&'a mut DomainClient<D>);

impl<D: DomainDoor> Bodies for DomainBodies<'_, D> {
    fn stage(&mut self, bytes: &[u8]) -> Result<MereBlobRef, String> {
        wait(self.0.store_body(bytes))
    }

    fn read(&mut self, body: &MereBlobRef) -> Result<Option<Vec<u8>>, String> {
        match wait(self.0.read_body(body)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(reason) => {
                tracing::debug!(%reason, "a project body is unavailable");
                Ok(None)
            },
        }
    }
}

fn wait<T>(work: impl Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(work))
}

fn join(held: &mut Projects, more: Projects) {
    held.references.extend(more.references);
    held.drafts.extend(more.drafts);
}

fn write_missing(graph: &mut Graph, wanted: &Projects) -> Result<(), String> {
    let asserter = graph.write_author().asserter_iri();
    let here = mere_projects::read(graph)?;
    let mut references: BTreeMap<_, _> = wanted.references.iter().collect();
    references.retain(|revision, _| !here.references.contains_key(revision));
    while !references.is_empty() {
        let ready = next(&references)?;
        if let Some(reference) = references.remove(&ready) {
            mere_projects::save_reference(graph, &asserter, reference)?;
        }
    }
    let mut drafts: BTreeMap<_, _> = wanted.drafts.iter().collect();
    drafts.retain(|revision, _| !here.drafts.contains_key(revision));
    while !drafts.is_empty() {
        let ready = next(&drafts)?;
        if let Some(draft) = drafts.remove(&ready) {
            mere_projects::save_draft(graph, &asserter, draft)?;
        }
    }
    Ok(())
}

fn next<R: Record>(waiting: &BTreeMap<&Revision, &R>) -> Result<Revision, String> {
    waiting
        .iter()
        .find(|(_, record)| {
            !record
                .follows()
                .iter()
                .any(|earlier| waiting.contains_key(earlier))
        })
        .map(|(revision, _)| **revision)
        .ok_or_else(|| "project records follow each other in a circle".into())
}
