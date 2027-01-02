use super::*;

fn command(id: &str) -> Declaration {
    Declaration {
        operation: Reference::first(id),
        label: "Clip".into(),
        meaning: "Insert approved source into selected note".into(),
        signature: Signature {
            subjects: vec![Subject {
                role: "note".into(),
                kind: "document/v1".into(),
                min: 1,
                max: Some(1),
            }],
            kind: Kind::Command {
                input: "clip/v2".into(),
                result: Some("passage/v1".into()),
                effect: EffectClass::DomainTruth,
                destructive: false,
            },
            wit: None,
        },
        accepts: Default::default(),
        retain_label: true,
    }
}
fn publish(c: &mut Catalog, d: Declaration) -> Result<(), Refusal> {
    let p = Package {
        schema: 1,
        owner: "notebook".into(),
        declarations: vec![d],
    };
    let data = serde_json::to_vec(&p).unwrap();
    c.publish(
        serde_json::from_slice(&data).unwrap(),
        "notebook",
        "knot",
        |_| true,
    )
}
fn provider(d: &Declaration, key: &str) -> Provider {
    Provider {
        key: key.into(),
        generation: 1,
        implementation: Version::FIRST,
        operation: d.operation.clone(),
        signature: d.signature.clone(),
    }
}

#[test]
fn admitted_offline_and_live_are_independent() {
    let d = command("knot:clip");
    let mut c = Catalog::default();
    publish(&mut c, d.clone()).unwrap();
    let mut alias = command("private:clip");
    assert_eq!(publish(&mut c, alias.clone()), Err(Refusal::Namespace));
    c.publish(
        Package {
            schema: 1,
            owner: "other".into(),
            declarations: vec![alias.clone()],
        },
        "other",
        "private",
        |_| true,
    )
    .unwrap();
    c.implement(provider(&alias, "a")).unwrap();
    alias.operation = d.operation.clone();
    alias.meaning = "Delete instead".into();
    assert_eq!(publish(&mut c, alias), Err(Refusal::Conflict));
    let mut saved = c.save(&d.operation, ProviderRule::Follow, true).unwrap();
    let pin = c
        .save(&d.operation, ProviderRule::Pin("a".into()), false)
        .unwrap();
    assert_eq!(c.resolve(&saved, "a"), Err(Refusal::Unavailable));
    for k in ["a", "b"] {
        c.implement(provider(&d, k)).unwrap()
    }
    let a = c.resolve(&saved, "a").unwrap();
    assert_eq!(a, c.resolve(&pin, "b").unwrap());
    assert_eq!(c.resolve(&saved, "b").unwrap().provider, "b");
    assert_eq!(c.recheck(&saved, "b", &a), Err(Refusal::Stale));
    c.remove_provider("a");
    assert_eq!(c.resolve(&pin, "b"), Err(Refusal::Unavailable));
    assert_eq!(c.implement(provider(&d, "a")), Err(Refusal::Conflict));
    c.implement(Provider {
        generation: 2,
        ..provider(&d, "a")
    })
    .unwrap();
    assert_eq!(c.recheck(&pin, "b", &a), Err(Refusal::Stale));
    c.remove_provider("b");
    c.remove_provider("a");
    assert_eq!(saved.explanation.as_deref(), Some("Clip"));
    c.withdraw(&d.operation);
    c.redact(&mut saved, true);
    assert_eq!(saved.explanation, None);
    assert_eq!(c.resolve(&saved, "b"), Err(Refusal::Missing));
}

#[test]
fn an_explicit_promise_does_not_override_the_contract() {
    let mut c = Catalog::default();
    let mut d = command("knot:clip");
    publish(&mut c, d.clone()).unwrap();
    let saved = c.save(&d.operation, ProviderRule::Follow, false).unwrap();
    d.operation.version.minor = 1;
    d.accepts.insert(Version::FIRST);
    let mut broken = d.clone();
    if let Kind::Command { result, .. } = &mut broken.signature.kind {
        *result = None
    }
    assert_eq!(publish(&mut c, broken.clone()), Err(Refusal::Incompatible));
    publish(&mut c, d.clone()).unwrap();
    assert_eq!(
        c.implement(provider(&broken, "a")),
        Err(Refusal::Incompatible)
    );
    c.implement(provider(&d, "a")).unwrap();
    assert_eq!(c.resolve(&saved, "a").unwrap().operation, d.operation);
    let mut step = saved.clone();
    if let Kind::Command { input, .. } = &mut step.signature.kind {
        *input = "passage/v1".into()
    }
    assert!(saved.supplies(&step));
    assert!(!step.supplies(&saved));
    assert_eq!(c.resolve(&step, "a"), Err(Refusal::Incompatible));
    d.operation.version.major = 2;
    assert_eq!(publish(&mut c, d), Err(Refusal::Malformed));
}

#[test]
fn a_replacement_cannot_reuse_an_old_name_to_change_its_meaning() {
    let mut d = command("knot:clip");
    let mut first = Catalog::default();
    publish(&mut first, d.clone()).unwrap();
    let mut saved = first
        .save(&d.operation, ProviderRule::Follow, true)
        .unwrap();
    let mut replacement = Catalog::default();
    d.meaning = "Remove passage".into();
    publish(&mut replacement, d.clone()).unwrap();
    replacement.implement(provider(&d, "next")).unwrap();
    assert_eq!(
        replacement.resolve(&saved, "next"),
        Err(Refusal::Incompatible)
    );
    replacement.redact(&mut saved, true);
    assert!(saved.explanation.is_none());
}
