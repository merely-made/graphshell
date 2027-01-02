//! Import reviewed personal resources through the graph owner. A person's
//! name is a display label, never evidence for joining two subjects.
use super::*;
use dramatis::subject::SubjectRef;
use personal_facts::{BirthResource, ContactResource};

struct Held {
    contacts: Vec<ContactResource>,
    births: Vec<BirthResource>,
    digest: String,
}

fn contact_id(c: &ContactResource) -> Result<String, String> {
    Ok(format!(
        "{}{}",
        personal_facts::CONTACT_PREFIX,
        personal_facts::digest(c)?
    ))
}

impl Held {
    fn load(graph: &Graph, scope: &str) -> Result<Self, String> {
        personal_facts::validate_for_persona(graph, scope)?;
        let contacts = personal_facts::contacts(graph)?;
        let births = personal_facts::births(graph)?;
        let mut ids = contacts
            .iter()
            .map(contact_id)
            .collect::<Result<Vec<_>, _>>()?;
        ids.extend(births.iter().map(|b| b.resource.id.clone()));
        ids.sort();
        Ok(Self {
            contacts,
            births,
            digest: fingerprint(&ids)?,
        })
    }
    fn label(&self, subject: &SubjectRef) -> Result<String, String> {
        match subject {
            SubjectRef::Profile { id } => Ok(format!("Profile {}", title(&id.0))),
            SubjectRef::Contact { .. } => {
                let names: BTreeSet<_> = self
                    .contacts
                    .iter()
                    .filter(|c| &c.subject == subject)
                    .map(|c| title(&c.contact.petname))
                    .collect();
                if names.len() != 1 {
                    return Err(
                        "Contact has conflicting names. Choose a contact revision instead.".into(),
                    );
                }
                Ok(names.into_iter().next().ok_or(STALE)?)
            },
            _ => Err("Unrecognized personal subject.".into()),
        }
    }
    fn items(&self) -> Result<Vec<Item>, String> {
        let mut out = Vec::new();
        for c in &self.contacts {
            let key = contact_id(c)?;
            out.push(Item {
                title: format!(
                    "Contact label · {} · {}",
                    title(&c.contact.petname),
                    &key[key.len() - 12..]
                ),
                key,
            })
        }
        for b in &self.births {
            let date = &b.facts.date;
            out.push(Item {
                key: b.resource.id.clone(),
                title: format!(
                    "Birth · {} · {:04}-{:02}-{:02} · {}",
                    self.label(&b.facts.subject)
                        .unwrap_or_else(|_| "Check subject".into()),
                    date.year,
                    date.month,
                    date.day,
                    &b.resource.revision[..12]
                ),
            })
        }
        out.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(out)
    }
    fn subjects(&self) -> Result<BTreeMap<String, (SubjectRef, String)>, String> {
        let mut choices = BTreeMap::new();
        for c in &self.contacts {
            let id = fingerprint(&c.subject)?;
            // An unresolved contact must not prevent a separate, fresh copy.
            if let Ok(label) = self.label(&c.subject) {
                choices.insert(id, (c.subject.clone(), label));
            }
        }
        Ok(choices)
    }
}

pub(super) async fn answer(
    h: &mut Histories<'_>,
    task: Task,
    check: impl Fn() -> Result<(), String>,
) -> Result<Answer, String> {
    let scope = h.to.persona.as_uuid().to_string();
    let from = Held::load(&one(&mut h.source).await?, &scope)?;
    let items = from.items()?;
    if matches!(task, Task::Catalog) {
        return Ok(Answer::Catalog(items));
    }
    let to = Held::load(&one(&mut h.dest).await?, &scope)?;
    let (key, selected) = request(&task);
    let item = items.into_iter().find(|it| it.key == key).ok_or(STALE)?;
    let mut required =
        vec!["Keep proofs, other associations and access decisions in the original.".to_string()];
    let mut optional = Vec::new();
    let birth = from.births.iter().find(|b| b.resource.id == key);
    let (label, target) = if let Some(b) = birth {
        let facts = &b.facts;
        let name = from.label(&facts.subject)?;
        use dramatis::birth::BirthTime;
        let time = match &facts.time {
            BirthTime::Unknown => "unknown".into(),
            BirthTime::Known {
                hour,
                minute,
                second,
            } => format!("{hour:02}:{minute:02}:{second:02}"),
            BirthTime::Approximate {
                hour,
                minute,
                second,
                uncertainty_seconds,
            } => format!("{hour:02}:{minute:02}:{second:02} ± {uncertainty_seconds} s"),
        };
        required.push(format!(
            "Birth time: {time} · Zone: {}",
            facts.timezone.as_deref().unwrap_or("unknown")
        ));
        if let Some(place) = &facts.place {
            let coordinates = match (place.latitude_microdegrees, place.longitude_microdegrees) {
                (Some(lat), Some(lon)) => format!(
                    " · {:.6}, {:.6}",
                    f64::from(lat) / 1e6,
                    f64::from(lon) / 1e6
                ),
                _ => String::new(),
            };
            required.push(format!(
                "Place: {} ({}){coordinates}",
                title(&place.label),
                title(&place.precision)
            ));
        }
        required.push(format!(
            "Record source: {}{}",
            title(&facts.source.label),
            facts
                .source
                .reference
                .as_deref()
                .map_or_else(String::new, |r| format!(" · {}", title(r)))
        ));
        let mut targets = to.subjects()?;
        for (id, label) in h.routes.import_profiles() {
            let subject = SubjectRef::Profile { id };
            targets.insert(
                fingerprint(&subject)?,
                (subject, format!("Profile {}", title(&label))),
            );
        }
        for (id, (_, label)) in &targets {
            optional.push(Item {
                key: id.clone(),
                title: format!("Use destination subject: {label} · {}", &id[..12]),
            });
        }
        let target = match selected {
            [] => None,
            [choice] => {
                let (subject, who) = targets.get(choice).ok_or(STALE)?;
                let mut copy = b.facts.clone();
                copy.subject = subject.clone();
                let address = personal_facts::birth_resource(&copy)?.resource.id;
                if address == key || to.births.iter().any(|f| f.resource.id == address) {
                    return Err(
                        "This would reuse an existing fact identity. Choose a distinct subject."
                            .into(),
                    );
                }
                required.push(format!("Assign these facts to {who} · {}", &choice[..12]));
                Some(subject.clone())
            },
            _ => return Err("Choose just one subject.".into()),
        };
        (name, target)
    } else {
        if !selected.is_empty() {
            return Err(STALE.into());
        }
        let name = from
            .contacts
            .iter()
            .find(|c| contact_id(c).as_deref() == Ok(key))
            .ok_or(STALE)?
            .contact
            .petname
            .clone();
        (name, None)
    };
    if target.is_none() {
        required.push(format!("New local contact · {}", title(&label)))
    }
    let plan = Plan {
        item,
        version: fingerprint(&(key, &label, selected))?,
        destination: to.digest.clone(),
        required,
        optional,
        selected: selected.to_vec(),
        source_node: Some(key.into()),
    };
    let Task::Install(ref approved) = task else {
        return Ok(Answer::Plan(plan));
    };
    if *approved != plan {
        return Err(STALE.into());
    }
    check()?;
    let id = gaz::LocalId::from_random(*Uuid::new_v4().as_bytes());
    let subject = h
        .writer()
        .await?
        .edit("Personal facts", |graph| {
            check()?;
            if Held::load(graph, &scope)?.digest != plan.destination {
                return Err(STALE.into());
            }
            let who = graph.write_author().asserter_iri();
            let subject = match target {
                Some(s) => s,
                None => personal_facts::create_contact(graph, &who, &scope, id, &label)?,
            };
            if let Some(b) = birth {
                let mut facts = b.facts.clone();
                facts.subject = subject.clone();
                personal_facts::save_birth(graph, &who, &facts)?;
            }
            personal_facts::validate_for_persona(graph, &scope)?;
            Ok(subject)
        })
        .await?;
    let installed = Held::load(&one(&mut h.dest).await?, &scope)?;
    let address = if let Some(b) = birth {
        let mut copy = b.facts.clone();
        copy.subject = subject;
        let saved = personal_facts::birth_resource(&copy)?;
        if !installed.births.contains(&saved) {
            return Err("Birth copy not confirmed. Check the destination.".into());
        }
        saved.resource.id
    } else {
        let saved = installed
            .contacts
            .iter()
            .find(|c| c.subject == subject && c.contact.petname == label.trim())
            .ok_or("Contact copy not confirmed. Check the destination.")?;
        contact_id(saved)?
    };
    Ok(Answer::Installed(Confirmed {
        key: address.clone(),
        node: Some(address),
    }))
}
