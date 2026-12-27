use super::*;

const SOURCE: &str = r#"
schema = 1
id = "example"
revision = 3

[roles.canvas]
version = 1
input = "graph"
output = "view"

[roles.attach]
version = 1
input = "source"
output = "graph"

[roles.inspect]
version = 1
input = "graph"
output = "detail"

[workspaces.main]
root = "canvas"
tools = ["inspect"]

[entries.start]
workspace = "main"
input = "source"
steps = ["attach", "canvas"]
output = "view"
"#;

impl Payload for &'static str {
    fn kind(&self) -> &str {
        self
    }
}

fn offers() -> Inventory {
    Definition::read(SOURCE)
        .unwrap()
        .roles
        .into_iter()
        .map(|(name, contract)| {
            (
                name,
                Offer {
                    generation: 4,
                    contract,
                },
            )
        })
        .collect()
}

#[test]
fn inspect_before_admission_and_reject_unknown_or_reserved_references() {
    for (key, replacement) in [
        ("schema = 1", "schema = 2"),
        ("version = 1", "other = 1"),
        ("workspace = \"main\"", "workspace = \"gone\""),
        ("root = \"canvas\"", "root = \"host.location\""),
        ("[\"inspect\"]", "[\"canvas\"]"),
        ("\"attach\", \"canvas\"", "\"canvas\", \"attach\""),
        ("steps = [\"attach\", \"canvas\"]", "steps = []"),
    ] {
        assert!(
            Definition::read(&SOURCE.replace(key, replacement)).is_err(),
            "{replacement}"
        );
    }
}

#[test]
fn entry_requires_compatible_providers_but_explains_missing_tools() {
    let mut inventory = offers();
    let definition = Definition::read(SOURCE).unwrap();
    inventory.remove("inspect");
    let plan = definition.prepare("start", &inventory).unwrap();
    assert_eq!(plan.missing_tools(), &[Refusal::Missing("inspect".into())]);
    assert!(!plan.available("inspect"));
    inventory.get_mut("attach").unwrap().contract.version = 2;
    assert!(matches!(
        definition.prepare("start", &inventory),
        Err(Refusal::Incompatible(_))
    ));
    inventory.remove("attach");
    assert!(matches!(
        definition.prepare("start", &inventory),
        Err(Refusal::Missing(_))
    ));
    assert!(plan.start(&inventory, 1, "source").is_err());
}

#[test]
fn only_validated_completion_advances_the_program() {
    let inventory = offers();
    let plan = Definition::read(SOURCE)
        .unwrap()
        .prepare("start", &inventory)
        .unwrap();
    assert!(plan.clone().start(&inventory, 3, "graph").is_err());
    let mut run = plan.start(&inventory, 2, "source").unwrap();
    let first = run.dispatch(&inventory).unwrap().unwrap();
    assert!(run.dispatch(&inventory).unwrap().is_none());
    assert_eq!(first.ticket.role, "attach");
    let mut stale = first.ticket.clone();
    stale.invocation = 1;
    assert!(
        run.complete(&inventory, stale, Outcome::Completed("graph"))
            .is_err()
    );
    assert!(
        run.complete(&inventory, first.ticket.clone(), Outcome::Completed("view"))
            .is_err()
    );
    run.complete(
        &inventory,
        first.ticket.clone(),
        Outcome::Completed("graph"),
    )
    .unwrap();
    let second = run.dispatch(&inventory).unwrap().unwrap();
    assert_eq!(second.input, "graph");
    assert_eq!(second.ticket.role, "canvas");
    assert!(
        run.complete(&inventory, first.ticket, Outcome::Completed("graph"))
            .is_err()
    );
    run.complete(&inventory, second.ticket, Outcome::Completed("view"))
        .unwrap();
    assert_eq!(run.outcome(), Some(&Outcome::Completed("view")));
    assert!(run.dispatch(&inventory).unwrap().is_none());
}

#[test]
fn changed_generation_invalidates_late_replies_and_queued_dispatch() {
    let mut inventory = offers();
    let plan = Definition::read(SOURCE)
        .unwrap()
        .prepare("start", &inventory)
        .unwrap();
    let mut running = plan.clone().start(&inventory, 3, "source").unwrap();
    let ticket = running.dispatch(&inventory).unwrap().unwrap().ticket;
    let mut queued = plan.start(&inventory, 4, "source").unwrap();
    inventory.get_mut("attach").unwrap().generation += 1;
    assert!(
        running
            .complete(&inventory, ticket, Outcome::Completed("graph"))
            .is_err()
    );
    assert_eq!(running.outcome(), Some(&Outcome::Stale));
    assert!(queued.dispatch(&inventory).is_err());
    assert_eq!(queued.outcome(), Some(&Outcome::Stale));
}

#[test]
fn failures_do_not_dispatch_downstream_work() {
    let inventory = offers();
    let plan = Definition::read(SOURCE)
        .unwrap()
        .prepare("start", &inventory)
        .unwrap();
    for result in [
        Outcome::Rejected("denied".to_owned()),
        Outcome::Failed("failed".to_owned()),
        Outcome::Unavailable("offline".to_owned()),
        Outcome::Cancelled,
        Outcome::Stale,
    ] {
        let mut run = plan.clone().start(&inventory, 1, "source").unwrap();
        let ticket = run.dispatch(&inventory).unwrap().unwrap().ticket;
        run.complete(&inventory, ticket, result.clone()).unwrap();
        assert_eq!(run.outcome(), Some(&result));
        assert!(run.dispatch(&inventory).unwrap().is_none());
    }
}
