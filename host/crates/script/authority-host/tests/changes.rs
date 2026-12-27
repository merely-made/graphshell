use std::path::PathBuf;

use authority_host::{
    AuthorityComponent, Budget, CALL_BYTES, Changed, Facet, MOST_ROUNDS, Shown, Verdict, Wanted,
};

fn component(budget: Budget) -> AuthorityComponent {
    let path = std::env::var_os("AUTHORITY_HOST_GUEST_WASM")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("guest/target/wasm32-wasip2/release/authority_fixture_guest.wasm"));
    let engine = AuthorityComponent::engine().unwrap();
    AuthorityComponent::load(&engine, &std::fs::read(path).unwrap(), budget).unwrap()
}

fn shown(iri: &str, bytes: usize) -> Shown {
    let facet = Facet { name: "body".into(), value_json: "1".repeat(bytes) };
    Shown { iri: iri.into(), facets: vec![facet], statements: Vec::new() }
}

fn added(iri: &str, bytes: usize) -> Changed {
    Changed { iri: iri.into(), was: None, is: Some(shown(iri, bytes)) }
}

/// The verdict, and what each round was asked for.
fn check(changed: &[Changed], held: &[Shown]) -> (Verdict, Vec<usize>) {
    let mut rounds = Vec::new();
    let verdict = component(Budget::default()).check_changes(changed, |asked| {
        rounds.push(asked.len());
        let wants = |one: &&Shown| {
            asked.iter().any(|wanted| match wanted {
                Wanted::One(iri) => one.iri == *iri,
                Wanted::Under(prefix) => one.iri.starts_with(prefix.as_str()),
            })
        };
        Ok(held.iter().filter(wants).cloned().collect())
    });
    (verdict.unwrap().0, rounds)
}

#[test]
fn a_change_is_judged_with_the_resources_it_names() {
    let guest = component(Budget::default());
    assert!(guest.checks_changes());
    assert_eq!(check(&[added("item/a", 1)], &[]), (Verdict::Admitted, vec![]));
    let named = [added("item/b?a", 1)];
    assert_eq!(check(&named, &[shown("item/a", 1)]), (Verdict::Admitted, vec![1]));
    let refused = Verdict::Refused("item/b?a needs item/a".into());
    assert_eq!(check(&named, &[]), (refused, vec![1]));
    let forbidden = Verdict::Refused("fixture forbids the change".into());
    assert_eq!(check(&[added("Forbidden", 1)], &[]).0, forbidden);
}

#[test]
fn more_than_one_call_holds_is_cut_and_every_part_is_judged() {
    let size = CALL_BYTES / 2 + 1;
    let mut changed: Vec<Changed> = (0..9).map(|n| added(&format!("item/{n}"), size)).collect();
    assert_eq!(check(&changed, &[]).0, Verdict::Admitted, "over 16 MB in all");
    changed.push(added("Forbidden", 1));
    assert!(matches!(check(&changed, &[]).0, Verdict::Refused(_)));
    changed.rotate_right(1);
    assert!(matches!(check(&changed, &[]).0, Verdict::Refused(_)));
}

#[test]
fn a_check_that_asks_for_too_much_or_never_stops_is_cut_off() {
    let (verdict, rounds) = check(&[added("GREEDY", 1)], &[]);
    assert!(matches!(verdict, Verdict::Trapped(_)));
    assert_eq!(rounds.len(), MOST_ROUNDS);
    let (verdict, rounds) = check(&[added("AGAIN", 1)], &[]);
    assert!(matches!(verdict, Verdict::Trapped(_)));
    assert_eq!(rounds, [1]);
    let held: Vec<Shown> = (0..5).map(|n| shown(&format!("item/{n}"), CALL_BYTES)).collect();
    let Verdict::Trapped(reason) = check(&[added("EVERYTHING", 1)], &held).0 else {
        panic!("20 MB must not be read");
    };
    assert!(reason.contains("over the 16777216 byte budget"), "{reason}");
}

#[test]
fn a_panic_is_a_trap_and_a_failed_lookup_refuses() {
    assert!(matches!(check(&[added("PANIC", 1)], &[]).0, Verdict::Trapped(_)));
    let guest = component(Budget::default());
    let verdict = guest.check_changes(&[added("item/b?a", 1)], |_| Err("unreadable".into()));
    assert_eq!(verdict.unwrap().0, Verdict::Refused("unreadable".into()));
}
