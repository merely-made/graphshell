use super::*;
use crate::source::LocalSourceOwner;
use kernel::graph::Graph;
use mere::projection::resource_quads;
use muniment::MemoryBackend;
use pandect::{MereSessions, authoring::assertion};
use std::cell::Cell;
use std::time::SystemTime;

type Pair<'a> = SourceGraph<'a, MemoryBackend, Graph>;
const BEFORE: &[u8] = b"secret|\xff \t|private ";
const AFTER: &[u8] = b"secret|\xff|private ";

fn writer() -> Author {
    Author::person("urn:author:writer")
}
fn selected() -> ChangeSet {
    let seed = assertion("urn:note", "urn:cites", "urn:page").unwrap();
    ChangeSet {
        withdrawn: seed.asserted,
        ..Default::default()
    }
}
fn held(pair: &Pair<'_>) -> bool {
    let q = selected().withdrawn.remove(0);
    resource_quads(pair.graph.session.graph().resources()).any(|row| row == q)
}
fn seed(pair: &mut Pair<'_>, author: Author, batch: ChangeSet) {
    Statements::capture(pair.graph.session, author, batch.clone())
        .unwrap()
        .apply(pair.graph.session, &batch, SystemTime::now())
        .unwrap();
}
fn fixture(run: impl FnOnce(&Tool<'_>, &mut Pair<'_>, SourceFileKey, &Cell<bool>)) {
    with_request("joint-test", run)
}
fn with_request(
    request_id: &str,
    run: impl FnOnce(&Tool<'_>, &mut Pair<'_>, SourceFileKey, &Cell<bool>),
) {
    let bytes = std::fs::read(std::env::var_os("AUTHORING_JOINT_COMPONENT").unwrap()).unwrap();
    let host = crate::Host::new().unwrap();
    let tool = Tool {
        host: &host,
        bytes: &bytes,
        budget: crate::Budget::pure(),
        command: "trim-and-withdraw",
        request_id,
        generation: 11,
    };
    let approved = tool.call().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private.txt");
    std::fs::write(&path, BEFORE).unwrap();
    let mut source = LocalSourceOwner::default();
    let file = source.open(&path).unwrap();
    let mut session =
        MereSessions::<_, Graph>::new_with(MemoryBackend::new()).begin_with(writer(), None);
    let active = Cell::new(true);
    let mut pair = SourceGraph {
        bytes: ByteOwner {
            source: &mut source,
            admitted: &|call, grant| {
                active.get()
                    && call == &approved
                    && grant.file() == file
                    && grant.ranges().iter().eq(std::iter::once(&(7..10)))
            },
        },
        graph: StatementOwner {
            session: &mut session,
            admitted: &|call, grant| {
                call == &approved && grant.author() == &writer() && grant.allowed() == &selected()
            },
        },
    };
    seed(
        &mut pair,
        writer(),
        assertion("urn:note", "urn:cites", "urn:page").unwrap(),
    );
    run(&tool, &mut pair, file, &active);
    assert_eq!(std::fs::read(path).unwrap(), BEFORE);
}

fn inputs(file: SourceFileKey) -> (SourceInput, GraphInput) {
    (
        SourceInput {
            name: "Working selection".into(),
            file,
            windows: std::iter::once(7..10).collect(),
        },
        GraphInput {
            name: "Selected relation".into(),
            author: writer(),
            permitted: selected(),
        },
    )
}

fn prepare(
    pair: &Pair<'_>,
    tool: &Tool<'_>,
    file: SourceFileKey,
    d: Dependency,
) -> Review<Proposal> {
    let (source, graph) = inputs(file);
    let consent = |call: &Call, offers: &[Offer<Target>]| {
        assert_eq!(call.command, "trim-and-withdraw");
        assert_eq!(offers.len(), 2);
        assert_eq!(offers[0].name(), "Working selection");
        assert_eq!(offers[1].name(), "Selected relation");
        assert_eq!(offers[0].target().source().unwrap().file(), file);
        assert_eq!(offers[1].target().graph().unwrap().allowed(), &selected());
        let wire::View::Bytes(windows) = &offers[0].grant().value else {
            panic!("missing working source selection");
        };
        assert_eq!(windows, &[b"\xff \t".to_vec()]);
        let wire::View::Graph(rows) = &offers[1].grant().value else {
            panic!("missing graph selection");
        };
        assert_eq!((rows.quads.len(), rows.terms.len()), (1, 3));
        true
    };
    pair.propose(tool, source, graph, d, consent).unwrap()
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn two_admissions_cannot_replace_consent_and_a_declined_edit_is_not_written() {
    fixture(|tool, pair, file, active| {
        let (source, graph) = inputs(file);
        let denied = pair.propose(tool, source, graph, Dependency::Independent, |_, _| false);
        assert_eq!(denied.err().unwrap(), "joint disclosure declined");
        let (source, graph) = inputs(file);
        let revoked = pair.propose(tool, source, graph, Dependency::Independent, |_, _| {
            active.set(false);
            true
        });
        assert!(revoked.is_err());
        active.set(true);
        let review = prepare(pair, tool, file, Dependency::Independent);
        assert_eq!(
            review.proposal(0).unwrap().patch().unwrap().splices[0].bytes,
            8..10
        );
        assert_eq!(review.proposal(1).unwrap().changes(), Some(&selected()));
        assert_eq!(pair.bytes.source.working(file).unwrap().bytes, BEFORE);
        // A later edit to an independent, declined target does not block
        // the single accepted owner.
        seed(
            pair,
            writer(),
            assertion("urn:note", "urn:cites", "urn:another").unwrap(),
        );
        let reports = review.run(&[0], pair).unwrap();
        assert!(matches!(
            reports[0].outcome,
            Outcome::Applied(Receipt::Working(_))
        ));
        assert!(!reports[1].selected);
        assert!(matches!(reports[1].outcome, Outcome::Unattempted));
        assert_eq!(pair.bytes.source.working(file).unwrap().bytes, AFTER);
        assert!(held(pair));
    });
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn stale_second_owner_blocks_the_first_and_an_incomplete_offer_never_reaches_review() {
    fixture(|tool, pair, file, _| {
        let review = prepare(pair, tool, file, Dependency::Independent);
        seed(
            pair,
            Author::person("urn:author:other"),
            assertion("urn:note", "urn:cites", "urn:page").unwrap(),
        );
        let reports = review.run(&[0, 1], pair).unwrap();
        assert!(matches!(reports[0].outcome, Outcome::Unattempted));
        assert!(matches!(reports[1].outcome, Outcome::Stale));
        let (source, graph) = inputs(file);
        let refused = pair.propose(tool, source, graph, Dependency::Independent, |_, _| true);
        assert!(refused.err().unwrap().contains("urn:author:other"));
        assert_eq!(pair.bytes.source.working(file).unwrap().bytes, BEFORE);
        assert!(held(pair));
    });
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn graph_dependency_uses_a_confirmed_revision_without_exposing_its_value() {
    fixture(|tool, pair, file, _| {
        let review = prepare(pair, tool, file, Dependency::GraphRequiresRevision);
        assert!(review.selection(&[1]).is_err());
        assert_eq!(review.selection(&[1, 0]).unwrap(), vec![0, 1]);
        assert_eq!(review.steps()[1].bindings[0].producer, 0);
        let grants: Vec<_> = review.sources().map(|(_, g)| g).collect();
        assert_eq!(grants[0].outputs, [REVISION]);
        assert_eq!(grants[1].inputs, [REVISION]);
        let reports = review.run(&[1, 0], pair).unwrap();
        assert!(matches!(
            reports[0].outcome,
            Outcome::Applied(Receipt::Working(_))
        ));
        assert!(matches!(
            reports[1].outcome,
            Outcome::Applied(Receipt::Journal(_))
        ));
        assert_eq!(pair.bytes.source.working(file).unwrap().bytes, AFTER);
        assert!(!held(pair));
    });
}

// Inject a transport or revision failure only after the real Genet owner
// accepted and installed its patch. The second owner must not be replayed.
#[derive(Clone, Copy)]
enum Fault {
    LostConfirmation,
    MissingResult,
    ChangedAfterResolution,
    RevokedAfterResolution,
}

struct Interrupted<'a, 'b> {
    pair: &'a mut Pair<'b>,
    fault: Fault,
    active: &'a Cell<bool>,
    writes: usize,
}
impl Owners for Interrupted<'_, '_> {
    type Target = Target;
    type Proposal = Proposal;
    type Receipt = Receipt;
    type Value = SourceResult;
    fn admit(&self, call: &Call, offers: &[Offer<Target>]) -> Result<(), String> {
        self.pair.admit(call, offers)
    }
    fn lower(&self, call: &Call, t: Target, ops: wire::Edits) -> Result<Proposal, String> {
        self.pair.lower(call, t, ops)
    }
    fn check(&self, p: &Proposal) -> Result<(), Rejection<String>> {
        self.pair.check(p)
    }
    fn resolve(&self, p: &Proposal, r: &Receipt, output: u32) -> Option<Output<SourceResult>> {
        match self.fault {
            Fault::MissingResult => None,
            _ => self.pair.resolve(p, r, output),
        }
    }
    fn submit(
        &mut self,
        p: Submission<'_, Proposal>,
        inputs: &[SourceResult],
    ) -> Outcome<Receipt, String> {
        if let (Fault::ChangedAfterResolution, [input]) = (self.fault, inputs) {
            self.pair
                .bytes
                .source
                .edit(
                    input.installed.file(),
                    input.installed.revision(),
                    b"newer".as_slice().into(),
                )
                .unwrap();
        }
        if !inputs.is_empty() && matches!(self.fault, Fault::RevokedAfterResolution) {
            self.active.set(false);
        }
        let result = self.pair.submit(p, inputs);
        if matches!(result, Outcome::Applied(_)) {
            self.writes += 1;
            if matches!(self.fault, Fault::LostConfirmation) {
                return Outcome::Submitted;
            }
        }
        result
    }
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn uncertain_or_changed_source_result_never_replays_or_submits_the_graph_write() {
    for fault in [
        Fault::LostConfirmation,
        Fault::MissingResult,
        Fault::ChangedAfterResolution,
        Fault::RevokedAfterResolution,
    ] {
        fixture(|tool, pair, file, active| {
            let review = prepare(pair, tool, file, Dependency::GraphRequiresRevision);
            let mut interrupted = Interrupted {
                pair,
                fault,
                active,
                writes: 0,
            };
            let reports = review.run(&[0, 1], &mut interrupted).unwrap();
            assert_eq!(interrupted.writes, 1);
            match fault {
                Fault::LostConfirmation => {
                    assert!(matches!(reports[0].outcome, Outcome::Submitted))
                },
                Fault::MissingResult => assert!(reports[0].issue.is_some()),
                Fault::RevokedAfterResolution => assert!(
                    matches!(&reports[1].outcome, Outcome::Refused(why) if why=="source result access revoked")
                ),
                Fault::ChangedAfterResolution => {
                    assert!(matches!(reports[1].outcome, Outcome::Stale))
                },
            }
            if matches!(fault, Fault::MissingResult | Fault::LostConfirmation) {
                assert!(matches!(reports[1].outcome, Outcome::Unattempted));
                assert_eq!(pair.bytes.source.working(file).unwrap().bytes, AFTER);
            }
            assert!(held(pair));
        });
    }
}

#[test]
#[ignore = "set AUTHORING_JOINT_COMPONENT to the compiled joint tool"]
fn command_ticket_runs_once_and_replacement_cannot_write() {
    use authoring_host::command::{EffectClass, Operation, Status};
    let op = Operation {
        id: "trim-and-withdraw",
        label: "Trim and withdraw",
        schema: "joint/1",
        role: "authoring.joint",
        output: "joint.report",
        effect: EffectClass::DomainTruth,
    };
    for replaced in [true, false] {
        let offer = op.offer(2, 11).unwrap();
        let invocation = offer.invocation().clone();
        let pending = offer.activate(&invocation, 11).unwrap();
        with_request(&pending.request_id(), |tool, pair, file, _| {
            let review = pending
                .review_joint(
                    tool.host,
                    tool.bytes,
                    crate::Budget::pure(),
                    11,
                    |activated| {
                        Ok(prepare(
                            pair,
                            activated,
                            file,
                            Dependency::GraphRequiresRevision,
                        ))
                    },
                )
                .unwrap();
            let result = pending.apply_joint(
                if replaced { b"new tool" } else { tool.bytes },
                11,
                review,
                &[0, 1],
                pair,
            );
            if replaced {
                assert!(result.is_err());
                assert!(held(pair));
                assert_eq!(pair.bytes.source.working(file).unwrap().bytes, BEFORE);
            } else {
                let completed = result.unwrap();
                assert!(matches!(completed.status, Some(Status::Done)));
                assert_eq!(completed.result.len(), 2);
                assert!(!held(pair));
                assert_eq!(pair.bytes.source.working(file).unwrap().bytes, AFTER);
            }
        });
    }
}
