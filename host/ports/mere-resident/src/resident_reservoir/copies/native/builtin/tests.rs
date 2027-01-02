use super::*;
use crate::resident_mere::fixture::{Fixture, fixture};
use catchment::HomeAccess;

async fn histories(domain: &str) -> (Fixture, MereRecord, MereRecord) {
    let f = fixture(0x98a7, domain).await;
    let r = &f.reservoir;
    let source = r
        .meres()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.domain.as_str() == domain)
        .unwrap();
    let extra = r
        .create_home("Library".into(), HomeAccess::default())
        .await
        .unwrap();
    let to = r
        .ensure_in(
            &f.routes,
            &AppId::new("turnstone"),
            extra.id,
            source.domain.clone(),
        )
        .await
        .unwrap();
    (f, source, to)
}

async fn copy(f: &Fixture, choice: &str, which: &str) {
    let mut desk = Desk::default();
    macro_rules! reply {
        ($action:expr) => {
            desk.respond(&f.reservoir, &f.routes, $action)
                .await
                .unwrap()
        };
    }
    macro_rules! click {
        ($m:expr,$t:expr) => {{
            let i = $m
                .actions
                .iter()
                .position(|name| name.contains($t))
                .unwrap_or_else(|| panic!("missing {} in {:?} ({})", $t, $m.actions, $m.text));
            reply!(Some(($m.token, i)))
        }};
    }
    for already in [false, true] {
        let homes = reply!(None);
        let items = click!(homes, &format!("{choice} → Library"));
        let review = click!(items, which);
        assert_eq!(review.text.contains("Already copied"), already);
        if !already {
            let approved = click!(review, "Approve selected");
            let result = click!(approved, "Make independent copy");
            assert!(
                result.text.contains("Private receipt saved"),
                "{}",
                result.text
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn native_imports_contact_label_does_not_merge_namesakes() {
    let (f, a, b) = histories(personal_facts::DOMAIN).await;
    let scope = a.persona.as_uuid().to_string();
    let mut original = vec![];
    for side in [&a, &b] {
        let mut client = f.routes.import_client(side, true).await.unwrap().unwrap();
        original.push(
            client
                .edit("Personal facts", |graph| {
                    let author = graph.write_author().asserter_iri();
                    personal_facts::create_contact(
                        graph,
                        &author,
                        &scope,
                        gaz::LocalId::from_random(*Uuid::new_v4().as_bytes()),
                        "Lee",
                    )
                })
                .await
                .unwrap(),
        );
    }
    copy(&f, "Personal facts", "Lee").await;
    let mut to = f.routes.import_client(&b, false).await.unwrap();
    let saved = one(&mut to).await.unwrap();
    let held = personal_facts::contacts(&saved).unwrap();
    assert_eq!(held.len(), 2);
    assert_eq!(
        held.iter()
            .filter(|c| !original.contains(&c.subject))
            .count(),
        1
    );
    assert!(held.iter().all(|c| c.subject != original[0]));
    assert!(personal_facts::births(&saved).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn native_imports_facts_require_an_explicit_subject_to_reuse_a_contact() {
    use dramatis::birth::{BirthFacts, BirthTime, CivilDate, FactSource};
    let (f, a, b) = histories(personal_facts::DOMAIN).await;
    let scope = a.persona.as_uuid().to_string();
    let mut subjects = Vec::new();
    for side in [&a, &b] {
        let mut client = f.routes.import_client(side, true).await.unwrap().unwrap();
        let subject = client
            .edit("Personal facts", |g| {
                let who = g.write_author().asserter_iri();
                let s = personal_facts::create_contact(
                    g,
                    &who,
                    &scope,
                    gaz::LocalId::from_random(*Uuid::new_v4().as_bytes()),
                    "Alex",
                )?;
                if side.id == a.id {
                    let facts = BirthFacts::new(
                        s.clone(),
                        CivilDate::new(2001, 3, 1).unwrap(),
                        BirthTime::Unknown,
                        None,
                        None,
                        FactSource::new("Fixture".into(), None).unwrap(),
                    )
                    .unwrap();
                    personal_facts::save_birth(g, &who, &facts)?;
                }
                Ok(s)
            })
            .await
            .unwrap();
        subjects.push(subject);
    }
    let mut histories = Histories {
        routes: &f.routes,
        from: &a,
        to: &b,
        source: f.routes.import_client(&a, false).await.unwrap(),
        dest: f.routes.import_client(&b, false).await.unwrap(),
    };
    let Answer::Catalog(items) = facts::answer(&mut histories, Task::Catalog, || Ok(()))
        .await
        .unwrap()
    else {
        panic!()
    };
    let key = items
        .iter()
        .find(|i| i.title.starts_with("Birth"))
        .unwrap()
        .key
        .clone();
    let opt = fingerprint(&subjects[1]).unwrap();
    let plan = |sel| Task::Plan(key.clone(), sel);
    let Answer::Plan(first) = facts::answer(&mut histories, plan(vec![]), || Ok(()))
        .await
        .unwrap()
    else {
        panic!()
    };
    assert!(
        first
            .required
            .iter()
            .any(|r| r.contains("New local contact"))
    );
    assert!(first.optional.iter().any(|o| o.key == opt));
    assert!(
        facts::answer(&mut histories, plan(vec!["unknown".into()]), || Ok(()))
            .await
            .is_err()
    );
    assert!(
        facts::answer(&mut histories, Task::Install(first.clone()), || Err(
            "revoked".into()
        ))
        .await
        .is_err()
    );
    let Answer::Plan(earlier) = facts::answer(&mut histories, plan(vec![opt.clone()]), || Ok(()))
        .await
        .unwrap()
    else {
        panic!()
    };
    facts::answer(&mut histories, Task::Install(first), || Ok(()))
        .await
        .unwrap();
    assert!(
        facts::answer(&mut histories, Task::Install(earlier), || Ok(()))
            .await
            .is_err()
    );
    let current = one(&mut histories.dest).await.unwrap();
    let fresh = personal_facts::births(&current).unwrap();
    assert_eq!(fresh.len(), 1);
    assert!(!subjects.contains(&fresh[0].facts.subject));
    let Answer::Plan(second) = facts::answer(&mut histories, plan(vec![opt]), || Ok(()))
        .await
        .unwrap()
    else {
        panic!()
    };
    facts::answer(&mut histories, Task::Install(second), || Ok(()))
        .await
        .unwrap();
    let saved = one(&mut histories.dest).await.unwrap();
    let facts = personal_facts::births(&saved).unwrap();
    assert_eq!(facts.len(), 2);
    assert!(facts.iter().any(|f| f.facts.subject == subjects[1]));
    assert_eq!(personal_facts::contacts(&saved).unwrap().len(), 2);
}
