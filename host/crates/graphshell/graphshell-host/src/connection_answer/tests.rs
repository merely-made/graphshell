use std::{cell::RefCell, rc::Rc};

use cambium::{GenetAppRunner, KeyEvent, NamedKey, PointerClick, RadioGroup, ShellSlot};
use genet_scripted_dom::{NodeId, ScriptedDom};
use kernel::graph::RelationClaim;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta, assert_relation};
use kernel::graph::{NavigationTrigger, NodeKey};
use layout_dom_api::LayoutDom;
use mere::profile::core::ids;

use super::*;

struct Page {
    graph: Graph,
    keys: Vec<NodeKey>,
    answer: ConnectionAnswer<u8>,
    radio: RadioGroup,
    sent: Vec<ConnectionCommand>,
}

fn id(page: usize) -> Uuid {
    Uuid::from_u128(page as u128 + 1)
}

/// Field notes and Tide tables joined through Drift survey and through Harbour
/// log, and by a visit.
fn page() -> Page {
    let mut graph = Graph::new();
    let keys: Vec<_> = ["Field notes", "Drift survey", "Harbour log", "Tide tables"]
        .iter()
        .enumerate()
        .map(|(page, title)| {
            let address = format!("https://pages.test/{page}");
            let key = add_node(&mut graph, Some(id(page)), address, Default::default());
            let title = (*title).into();
            apply_graph_delta(&mut graph, GraphDelta::SetNodeTitle { key, title });
            key
        })
        .collect();
    for (from, to, kind) in [
        (0, 1, ids::REL_CITES),
        (0, 1, ids::REL_QUOTES),
        (3, 1, ids::REL_HYPERLINK),
        (0, 2, ids::REL_HYPERLINK),
        (2, 3, ids::REL_HYPERLINK),
    ] {
        let claim = RelationClaim::of(kind);
        assert_relation(&mut graph, keys[from], keys[to], claim).unwrap();
    }
    let visit = GraphDelta::AppendTraversal {
        from: keys[0],
        to: keys[3],
        trigger: NavigationTrigger::LinkClick,
        timestamp_ms: Some(1),
    };
    apply_graph_delta(&mut graph, visit);
    let answer = ConnectionAnswer::ask(&graph, RouteQuery::new(7, id(0), id(3)));
    Page {
        graph,
        keys,
        answer,
        radio: RadioGroup::new(0),
        sent: Vec::new(),
    }
}

fn view(page: &Page) -> ShellSlot<Page, ()> {
    let card = page.answer.card(&page.graph, &[]);
    connection_card(
        &card,
        false,
        false,
        |page| &mut page.radio,
        |page: &mut Page, command| {
            page.sent.push(command);
            match command {
                ConnectionCommand::Choose(route) => page.answer.choose(route),
                ConnectionCommand::OpenStep(step) => page.answer.open_step(step),
                ConnectionCommand::Swap => page.answer.swap(&page.graph),
                ConnectionCommand::Visits(on) => page.answer.set_visits(&page.graph, on),
                _ => {},
            }
            page.radio.selected = 0;
            if let ConnectionCommand::Choose(route) = command {
                page.radio.selected = route;
            }
        },
    )
}

type Runner = GenetAppRunner<Page, fn(&Page) -> ShellSlot<Page, ()>, ShellSlot<Page, ()>, ()>;

fn runner() -> (cambium::DomHandle, Runner) {
    let dom = Rc::new(RefCell::new(ScriptedDom::new()));
    let runner = GenetAppRunner::new(dom.clone(), view as fn(&Page) -> _, page());
    (dom, runner)
}

fn named(dom: &cambium::DomHandle, root: NodeId, name: &str) -> NodeId {
    let dom = dom.borrow();
    let space = layout_dom_api::Namespace::from("");
    let label = layout_dom_api::LocalName::from("aria-label");
    let mut waiting = vec![root];
    while let Some(node) = waiting.pop() {
        if dom.attribute(node, &space, &label) == Some(name) {
            return node;
        }
        waiting.extend(dom.dom_children(node));
    }
    panic!("nothing is named {name}");
}

#[test]
fn the_card_says_each_route_and_sends_what_was_pressed() {
    let (dom, mut runner) = runner();
    let html = dom.borrow().outer_html(runner.root());
    for text in [
        "How Field notes connects to Tide tables",
        "By way of Drift survey · 2 links",
        "By way of Harbour log · 2 links",
        "Directly · 1 link",
        ", which is linked from ",
        " (and 1 more)",
    ] {
        assert!(html.contains(text), "{text} in {html}");
    }
    let mut press = |name: &str| {
        let node = named(&dom, runner.root(), name);
        runner.dispatch_click(node, PointerClick::at((0.0, 0.0)));
        dom.borrow().outer_html(runner.root())
    };
    press("Peek at Drift survey");
    assert!(press("Show every relationship in this step").contains("Quotes"));
    assert!(press("Directly · 1 link").contains("You left "));
    assert!(press("Swap ends").contains("You reached "));
    assert!(!press("Count visits as connections").contains("Directly"));
    press("Done");
    assert_eq!(
        runner.state().sent,
        [
            ConnectionCommand::Peek(id(1)),
            ConnectionCommand::OpenStep(0),
            ConnectionCommand::Choose(2),
            ConnectionCommand::Swap,
            ConnectionCommand::Visits(false),
            ConnectionCommand::Done,
        ]
    );
}

#[test]
fn arrows_move_between_routes_and_enter_peeks() {
    let (dom, mut runner) = runner();
    let first = named(&dom, runner.root(), "By way of Drift survey · 2 links");
    runner.set_focus(Some(first));
    runner.dispatch_key(KeyEvent::new(cambium::Key::Named(NamedKey::ArrowDown)));
    assert_eq!(runner.state().sent, [ConnectionCommand::Choose(1)]);
    let second = named(&dom, runner.root(), "By way of Harbour log · 2 links");
    assert_eq!(runner.focus(), Some(second));
    let between = named(&dom, runner.root(), "Peek at Harbour log");
    runner.set_focus(Some(between));
    runner.dispatch_key(KeyEvent::new(cambium::Key::Named(NamedKey::Enter)));
    assert_eq!(
        runner.state().sent.last(),
        Some(&ConnectionCommand::Peek(id(2)))
    );
}

#[test]
fn an_edit_updates_the_answer_and_keeps_the_chosen_route() {
    let mut page = page();
    page.answer.choose(1);
    assert_eq!(page.answer.members(), [id(0), id(2), id(3)]);
    assert!(!page.answer.refresh(&page.graph));
    apply_graph_delta(
        &mut page.graph,
        GraphDelta::RetractRelations {
            from: page.keys[3],
            to: page.keys[1],
            selector: kernel::graph::RelationTerm::of(ids::REL_HYPERLINK).selector(),
        },
    );
    assert!(page.answer.refresh(&page.graph));
    assert_eq!(page.answer.members(), [id(0), id(2), id(3)]);
    assert_eq!(page.answer.routes().routes.len(), 2);

    for (from, to) in [(0, 2), (2, 3)] {
        apply_graph_delta(
            &mut page.graph,
            GraphDelta::RetractRelations {
                from: page.keys[from],
                to: page.keys[to],
                selector: kernel::graph::RelationTerm::of(ids::REL_HYPERLINK).selector(),
            },
        );
    }
    page.answer.refresh(&page.graph);
    assert_eq!(
        page.answer.card(&page.graph, &[]).routes[0].name,
        "Directly"
    );
    page.answer.set_visits(&page.graph, false);
    let card = page.answer.card(&page.graph, &[]);
    assert_eq!(
        card.status.as_deref(),
        Some("No connection found among the pages here with visits left out.")
    );
    assert!(page.answer.members().is_empty());

    apply_graph_delta(
        &mut page.graph,
        GraphDelta::RemoveNode { key: page.keys[3] },
    );
    page.answer.refresh(&page.graph);
    let card = page.answer.card(&page.graph, &[]);
    assert_eq!(
        card.status.as_deref(),
        Some("Tide tables is no longer here.")
    );
}

#[test]
fn a_page_off_the_map_is_said_in_the_card() {
    let page = page();
    let card = page.answer.card(&page.graph, &[id(1)]);
    assert_eq!(card.off_map, ["Drift survey"]);
}

#[test]
fn the_picker_lists_every_other_page_and_asks_about_the_one_picked() {
    let mut page = page();
    for extra in 4..14 {
        let address = format!("https://pages.test/{extra}");
        add_node(
            &mut page.graph,
            Some(id(extra)),
            address,
            Default::default(),
        );
    }
    let mut held = Connection::choose(7_u8, id(0));
    let picker = |held: &Connection<u8>, graph: &Graph| match held.panel(graph, &[]) {
        ConnectionPanel::Choosing(picker) => picker,
        other => panic!("{other:?}"),
    };
    let first = picker(&held, &page.graph);
    assert_eq!((first.from.as_str(), first.total), ("Field notes", 13));
    assert_eq!(first.pages[0].1, "Drift survey");
    held.command(&page.graph, ConnectionCommand::Pages(8));
    let second = picker(&held, &page.graph);
    assert_eq!((second.start, second.pages.len()), (8, 5));
    let shown: std::collections::BTreeSet<_> = first
        .pages
        .iter()
        .chain(&second.pages)
        .map(|page| page.0)
        .collect();
    assert_eq!(shown.len(), 13);
    assert!(!shown.contains(&id(0)));
    assert!(held.members().is_empty());
    held.command(&page.graph, ConnectionCommand::Ask(id(3)));
    assert_eq!(held.members(), [id(0), id(1), id(3)]);
    assert_eq!(held.graph(), 7);
}
