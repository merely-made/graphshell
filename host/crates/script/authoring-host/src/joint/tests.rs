use super::*;
use wire::*;

fn grant(value: View) -> Grant {
    Grant {
        value,
        writable: true,
        inputs: vec![],
        outputs: vec![],
    }
}
fn group(slot: u32, operations: Edits) -> Group {
    Group {
        slot,
        requires: vec![],
        bindings: vec![],
        operations,
    }
}
fn span(start: u64, end: u64) -> Span {
    Span {
        window: 0,
        start,
        end,
    }
}
fn replace(start: u64, end: u64) -> TextOperation {
    TextOperation::Replace(Replacement {
        target: span(start, end),
        value: String::new(),
    })
}
fn bytes() -> View {
    View::Bytes(vec![vec![0xff, 9]])
}
fn byte_edit() -> Edits {
    Edits::Bytes(vec![Splice {
        target: span(1, 2),
        replacement: vec![],
    }])
}
fn tree() -> View {
    View::Tree(vec![
        Node {
            parent: None,
            value: String::new(),
        },
        Node {
            parent: Some(0),
            value: String::new(),
        },
        Node {
            parent: Some(1),
            value: " leaf ".into(),
        },
    ])
}
fn graph() -> (View, Quad) {
    let row = Quad {
        subject: 0,
        predicate: 1,
        object: 2,
        graph: None,
    };
    (
        View::Graph(Statements {
            terms: ["urn:note", "urn:cites", "urn:page"]
                .map(|s| Term::Iri(s.into()))
                .into(),
            quads: vec![row],
        }),
        row,
    )
}
fn ticks(start_tick: u64, end_tick: u64) -> Interval {
    Interval {
        start_tick,
        end_tick,
    }
}
fn validate(value: View, bounds: Bounds, operations: Edits) -> Result<(), String> {
    let g = grant(value);
    let mut meter = Meter::new(Budget::pure());
    meter.view(&g, &bounds)?;
    meter.group(&g, &bounds, &group(0, operations))
}

#[test]
fn reject_invalid_tags_windows_boundaries_and_overlaps() {
    let check = |v, ops| validate(v, Bounds::WindowsOrTree, ops).is_err();
    assert!(check(bytes(), Edits::Text(vec![replace(0, 1)])));
    assert!(check(bytes(), Edits::Bytes(vec![])));
    assert!(check(
        View::Text(vec!["雪 ".into()]),
        Edits::Text(vec![replace(1, 2)])
    ));
    assert!(check(
        View::Text(vec!["abc".into()]),
        Edits::Text(vec![replace(1, 2), replace(0, 3)])
    ));
    let splice = |start, end| Splice {
        target: span(start, end),
        replacement: vec![],
    };
    assert!(check(bytes(), Edits::Bytes(vec![splice(0, u64::MAX)])));
    assert!(check(
        bytes(),
        Edits::Bytes(vec![splice(1, 1), splice(1, 2)])
    ));
    let transfer = Transfer {
        source: span(0, 1),
        destination: Point {
            window: 0,
            offset: 1,
        },
    };
    assert!(check(
        View::Text(vec!["abc".into()]),
        Edits::Text(vec![TextOperation::Relocate(transfer)])
    ));
}

#[test]
fn reject_structural_escapes_and_out_of_time_edits() {
    let edit = |target, edit| TreeOperation { target, edit };
    let check = |ops| validate(tree(), Bounds::WindowsOrTree, Edits::Tree(ops)).is_err();
    assert!(check(vec![edit(0, Change::Remove)]));
    assert!(check(vec![
        edit(1, Change::Remove),
        edit(2, Change::SetText("x".into()))
    ]));
    assert!(check(vec![edit(3, Change::Remove)]));
    let broken = View::Tree(vec![Node {
        parent: Some(0),
        value: String::new(),
    }]);
    assert!(
        Meter::new(Budget::pure())
            .view(&grant(broken), &Bounds::WindowsOrTree)
            .is_err()
    );
    let timing = |target, end| TimingEdit {
        target,
        timing: ticks(0, end),
    };
    let bad = |ops| {
        validate(
            View::Arrangement(vec![ticks(1, 3)]),
            Bounds::Arrangement { ticks: 4 },
            Edits::Arrangement(ops),
        )
        .is_err()
    };
    assert!(bad(vec![timing(0, 5)]));
    assert!(bad(vec![timing(1, 2)]));
    assert!(bad(vec![timing(0, 3), timing(0, 2)]));
}

#[test]
fn exact_quads_and_graph_level_grants_are_independent() {
    let (_, row) = graph();
    let check = |creates, ops| {
        validate(
            graph().0,
            Bounds::Graph {
                assertions: vec![],
                creates,
                drops: vec![],
            },
            Edits::Graph(ops),
        )
    };
    use StatementOperation::*;
    assert!(check(vec![], vec![Withdraw(row)]).is_ok());
    assert!(check(vec![], vec![AssertQuad(row)]).is_err());
    assert!(check(vec![], vec![Withdraw(Quad { object: 0, ..row })]).is_err());
    assert!(check(vec![], vec![CreateGraph(2)]).is_err());
    assert!(check(vec![2], vec![CreateGraph(2)]).is_ok());
    assert!(check(vec![2], vec![DropGraph(2)]).is_err());
}

#[test]
fn meter_is_shared_by_every_view_group_and_materialized_copy() {
    let g = grant(bytes());
    let mut budget = Budget::pure();
    budget.transfer_bytes = 90;
    let mut meter = Meter::new(budget);
    meter.view(&g, &Bounds::WindowsOrTree).unwrap();
    assert!(meter.view(&g, &Bounds::WindowsOrTree).is_err());
    budget.transfer_bytes = 260;
    let mut meter = Meter::new(budget);
    let text = grant(View::Text(vec!["x".repeat(72)]));
    meter.view(&text, &Bounds::WindowsOrTree).unwrap();
    let copy = TextOperation::Copy(Transfer {
        source: span(0, 72),
        destination: Point {
            window: 0,
            offset: 72,
        },
    });
    assert!(
        meter
            .group(
                &text,
                &Bounds::WindowsOrTree,
                &group(0, Edits::Text(vec![copy]))
            )
            .is_err()
    );
    budget.handles = 3;
    let mut meter = Meter::new(budget);
    meter.view(&g, &Bounds::WindowsOrTree).unwrap();
    assert!(
        meter
            .group(&g, &Bounds::WindowsOrTree, &group(0, byte_edit()))
            .is_err()
    );
}

// The transport test keeps typed edits for inspection. Actual routing,
// publication and lost-receipt controls live in authoring-owners.
struct Inspector(std::cell::Cell<bool>);
impl Owners for Inspector {
    type Target = ();
    type Proposal = Edits;
    type Receipt = ();
    type Value = ();
    fn admit(&self, _: &Call, _: &[Offer<()>]) -> Result<(), String> {
        if self.0.get() {
            Ok(())
        } else {
            Err("revoked".into())
        }
    }
    fn lower(&self, _: &Call, _: (), ops: Edits) -> Result<Edits, String> {
        Ok(ops)
    }
    fn check(&self, _: &Edits) -> Result<(), Rejection<String>> {
        Ok(())
    }
    fn resolve(&self, _: &Edits, _: &(), _: u32) -> Option<Output<()>> {
        None
    }
    fn submit(&mut self, _: Submission<'_, Edits>, _: &[()]) -> Outcome<(), String> {
        panic!("review wrote a change")
    }
}
fn offer(name: &str, value: View) -> Offer<()> {
    Offer::new(name.into(), (), grant(value), Bounds::WindowsOrTree)
}
fn tool<'a>(host: &'a Host, bytes: &'a [u8]) -> Tool<'a> {
    Tool {
        host,
        bytes,
        budget: Budget::pure(),
        request_id: "run",
        command: "joint",
        generation: 7,
    }
}

#[test]
fn joint_read_is_requested_every_time_before_component_start_and_rechecked() {
    let host = Host::new().unwrap();
    let tool = tool(&host, b"invalid component; must never be instantiated");
    let offers = || vec![offer("left", bytes()), offer("right", tree())];
    let owners = Inspector(true.into());
    for _ in 0..2 {
        let error = tool
            .joint(&owners, offers(), |call, views| {
                assert_eq!(call.command, "joint");
                assert_eq!(call.generation, 7);
                assert_eq!(views[0].name(), "left");
                assert_eq!(views[1].name(), "right");
                false
            })
            .err()
            .unwrap();
        assert_eq!(error, "joint disclosure declined");
    }
    assert!(
        tool.joint(&owners, vec![offer("one", bytes())], |_, _| panic!(
            "single target offered as joint"
        ))
        .is_err()
    );
    let changed = tool.joint(&owners, offers(), |_, _| {
        owners.0.set(false);
        true
    });
    assert_eq!(changed.err().unwrap(), "revoked");
}

#[test]
fn refuse_unknown_read_only_or_duplicate_batches_and_invalid_port_bindings() {
    let host = Host::new().unwrap();
    let call = tool(&host, b"test").call().unwrap();
    let check = |a: Offer<()>, b: Offer<()>, groups| {
        let grants = vec![a.grant.clone(), b.grant.clone()];
        review(
            call.clone(),
            &Inspector(true.into()),
            vec![a, b],
            grants,
            groups,
            Meter::new(Budget::pure()),
        )
        .is_err()
    };
    let first = || offer("first", bytes());
    let second = || offer("second", bytes());
    assert!(check(first(), second(), vec![group(2, byte_edit())]));
    assert!(check(
        first(),
        second(),
        vec![group(1, byte_edit()), group(1, byte_edit())]
    ));
    let mut read_only = first();
    read_only.grant.writable = false;
    assert!(check(read_only, second(), vec![group(0, byte_edit())]));
    let mut a = first();
    a.grant.outputs.push("source-revision".into());
    let mut b = second();
    b.grant.inputs.push("passage-reference".into());
    let mut dependent = group(1, byte_edit());
    dependent.requires.push(0);
    dependent.bindings.push(wire::Binding {
        input: 0,
        producer: 0,
        output: 0,
    });
    assert!(check(a, b, vec![group(0, byte_edit()), dependent]));
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn one_compiled_guest_reviews_all_five_domains_and_skips_read_only_inputs() {
    let artifact = std::fs::read(std::env::var_os("AUTHORING_JOINT_COMPONENT").unwrap()).unwrap();
    let host = Host::new().unwrap();
    let mut read_only = offer("reference", bytes());
    read_only.grant.writable = false;
    let offers = vec![
        offer("text", View::Text(vec!["雪 ".into()])),
        offer("binary", bytes()),
        offer("tree", tree()),
        Offer::new(
            "graph".into(),
            (),
            grant(graph().0),
            Bounds::Graph {
                assertions: vec![],
                creates: vec![],
                drops: vec![],
            },
        ),
        Offer::new(
            "timing".into(),
            (),
            grant(View::Arrangement(vec![ticks(2, 5)])),
            Bounds::Arrangement { ticks: 7 },
        ),
        read_only,
    ];
    let review = tool(&host, &artifact)
        .joint(&Inspector(true.into()), offers, |_, views| views.len() == 6)
        .unwrap();
    assert_eq!(review.steps().len(), 5);
    assert!(
        matches!(review.proposal(0),Some(Edits::Text(ops)) if matches!(&ops[0],TextOperation::Replace(r) if r.target.start==3))
    );
    assert!(matches!(review.proposal(1),Some(Edits::Bytes(ops)) if ops[0].target.end==2));
    assert!(matches!(review.proposal(2),Some(Edits::Tree(ops)) if ops[0].target==2));
    assert!(
        matches!(review.proposal(3),Some(Edits::Graph(ops)) if matches!(&ops[0],StatementOperation::Withdraw(_)))
    );
    assert!(
        matches!(review.proposal(4),Some(Edits::Arrangement(ops)) if ops[0].timing.start_tick==1)
    );
    assert!(review.proposal(5).is_none());
    assert!(review.selection(&[2]).is_err());
    assert_eq!(review.selection(&[2, 0]).unwrap(), vec![0, 2]);
}
