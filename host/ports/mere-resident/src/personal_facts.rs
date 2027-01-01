use crate::domain_client::{DomainClient, ensure_domain};
use dramatis::{birth::BirthFacts, resources::SubjectResourceAssociation, subject::SubjectRef};
use graphshell_door::projection::AppBrokerClient;
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::AppDeclaration;
use personal_facts::{BirthResource, ContactResource};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectSummary {
    pub subject: SubjectRef,
    pub label: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalFactsCatalog {
    pub persona: String,
    pub subjects: Vec<SubjectSummary>,
    pub births: Vec<BirthResource>,
    pub associations: Vec<SubjectResourceAssociation>,
}

pub struct PersonalFactsClient {
    client: DomainClient<AppBrokerClient>,
    persona: String,
    profiles: Vec<SubjectSummary>,
}
impl PersonalFactsClient {
    pub async fn open(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
    ) -> Result<Self, String> {
        let persona = ensure_domain(endpoint, &app, &declaration, personal_facts::DOMAIN).await?;
        let client = DomainClient::open(endpoint, app.clone(), declaration.clone(), personal_facts::DOMAIN).await?;
        Self::from_open(endpoint,app,declaration,client,persona).await
    }
    pub async fn open_in(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
        location: crate::resident_reservoir::choices::Location,
    ) -> Result<Self,String> {
        let client=DomainClient::open_in(endpoint,app.clone(),declaration.clone(),
            personal_facts::DOMAIN,location.persona,location.home).await?;
        Self::from_open(endpoint,app,declaration,client,location.persona.as_uuid().to_string()).await
    }
    async fn from_open(
        endpoint:&str,
        app:AppId,
        declaration: AppDeclaration,
        client: DomainClient<AppBrokerClient>,
        persona:String,
    ) -> Result<Self,String> {
        let profiles = match AppBrokerClient::open_declared_route_at(
            endpoint,
            app.clone(),
            AppRouteId::identity(),
            declaration.clone(),
        )
        .await
        {
            Ok(mut identity) => {
                let cards = identity.read_cards().await.map_err(err)?;
                let result = cards
                    .into_iter()
                    .filter(|c| {
                        c.card
                            .badges
                            .iter()
                            .any(|b| b == "profile" || b == "selected profile")
                    })
                    .filter_map(|c| {
                        let id = c
                            .card
                            .values
                            .iter()
                            .find(|v| v.label == "Profile")?
                            .value
                            .clone();
                        Some(SubjectSummary {
                            subject: SubjectRef::Profile {
                                id: personae::ProfileId(id),
                            },
                            label: c.card.title,
                        })
                    })
                    .collect();
                identity.close().await.map_err(err)?;
                result
            },
            Err(_) => Vec::new(),
        };
        let mut this = Self {
            client,
            persona,
            profiles,
        };
        this.refresh().await?;
        Ok(this)
    }
    pub async fn refresh(&mut self) -> Result<(), String> {
        self.client.refresh().await?;
        personal_facts::validate_for_persona(&self.client.graph()?, &self.persona)
    }
    pub async fn catalog(&mut self) -> Result<PersonalFactsCatalog, String> {
        self.refresh().await?;
        let graph = self.client.graph()?;
        let mut subjects = self.profiles.clone();
        for ContactResource { subject, contact } in personal_facts::contacts(&graph)? {
            // Contact resources are immutable revisions. One subject may have a
            // revision for each machine a friend has introduced.
            if subjects.iter().any(|known| known.subject == subject) {
                continue;
            }
            subjects.push(SubjectSummary {
                subject,
                label: contact.petname,
            });
        }
        Ok(PersonalFactsCatalog {
            persona: self.persona.clone(),
            subjects,
            births: personal_facts::births(&graph)?,
            associations: personal_facts::associations(&graph)?,
        })
    }
    async fn edit<T>(
        &mut self,
        f: impl FnOnce(&mut kernel::graph::Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        self.refresh().await?;
        let value = self
            .client
            .edit("Personal facts", |graph| {
                let value = f(graph)?;
                personal_facts::validate(graph)?;
                Ok(value)
            })
            .await?;
        self.refresh().await?;
        Ok(value)
    }
    /// Only the write-only bridge calls this. Do not return contact data on that channel.
    pub(crate) async fn write_friend(
        &mut self,
        persona: [u8; 32],
        friend: crate::door::friend_writes::VerifiedFriend,
        still_approved: impl Fn() -> bool,
    ) -> Result<(), String> {
        let scope = personae::PersonaId::for_master(&persona).as_uuid().to_string();
        if self.persona != scope || !still_approved() {
            return Err("friend write not approved for this persona".into());
        }
        self.edit(|graph| {
            let versions = personal_facts::contacts(graph)?.into_iter()
                .map(|r| r.contact).filter(|c| c.anchor() == friend.anchor()).collect();
            let updated = friend.merge_revisions(versions)?;
            if !still_approved() {
                return Err("friend write no longer approved".into());
            }
            let who = graph.write_author().asserter_iri();
            personal_facts::save_contact(graph, &who, &scope, updated).map(drop)
        }).await
    }

    pub async fn create_contact(&mut self, label: &str) -> Result<SubjectRef, String> {
        let scope = self.persona.clone();
        let id = gaz::LocalId::from_random(*uuid::Uuid::new_v4().as_bytes());
        self.edit(|graph| {
            let asserter = graph.write_author().asserter_iri();
            personal_facts::create_contact(graph, &asserter, &scope, id, label)
        })
        .await
    }
    pub async fn save_birth(&mut self, facts: &BirthFacts) -> Result<BirthResource, String> {
        let catalog = self.catalog().await?;
        if !catalog.subjects.iter().any(|s| s.subject == facts.subject) {
            return Err("choose an existing authorized subject before saving birth facts".into());
        }
        self.edit(|graph| {
            let asserter = graph.write_author().asserter_iri();
            personal_facts::save_birth(graph, &asserter, facts)
        })
        .await
    }
    pub async fn associate(&mut self, value: &SubjectResourceAssociation) -> Result<(), String> {
        self.edit(|graph| {
            let asserter = graph.write_author().asserter_iri();
            personal_facts::save_association(graph, &asserter, value)
        })
        .await
    }
    pub async fn close(self) -> Result<(), String> {
        self.client.close().await.map_err(err)
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
