use super::{Budget, Call, Host, Tool};
use crate::source::{ByteGrant, ByteOwner, LocalSourceOwner, SourceRevision};
use crate::statements::{ChangeSet, Refusal, StatementOwner, Statements};
use authoring_host::{Outcome, Owner, Rejection};
use kernel::graph::Graph;
use mere::model::Author;
use mere::projection::resource_quads;
use mere::session::SessionGraph;
use muniment::DirectoryBackend;
use pandect::MereSessions;
use pandect::authoring::assertion;
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

fn component(file: &str) -> Vec<u8> {
    let folder = std::env::var_os("AUTHORING_COMPONENTS").expect("set AUTHORING_COMPONENTS");
    fs::read(PathBuf::from(folder).join(file)).unwrap()
}
fn tool<'a>(host: &'a Host, bytes: &'a [u8]) -> Tool<'a> {
    Tool {
        host,
        bytes,
        budget: Budget::pure(),
        request_id: "local-call",
        command: "owner-test",
        generation: 1,
    }
}

#[test]
#[ignore = "set AUTHORING_COMPONENTS to the directory containing authoring_trim_bytes.wasm"]
fn trim_real_byte_windows_and_save_only_when_requested() {
    let bytes = component("authoring_trim_bytes.wasm");
    let host = Host::new().unwrap();
    let mut tool = tool(&host, &bytes);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private.html");
    let original = b"priv\xff \t...\x00X  end\t";
    fs::write(&path, original).unwrap();
    let mut source = LocalSourceOwner::default();
    let file = source.open(&path).unwrap();
    let ranges = vec![4..7, 10..14];
    let active = Cell::new(false);
    let admitted = |call: &Call, grant: &ByteGrant| {
        active.get()
            && call.digest == proofs::Hash::sha256(&bytes).to_oci()
            && call.generation == 1
            && call.command == "owner-test"
            && call.request_id == "local-call"
            && grant.file() == file
            && grant.ranges() == ranges
    };
    let mut owner = ByteOwner {
        source: &mut source,
        admitted: &admitted,
    };
    assert!(owner.propose(&tool, file, ranges.clone()).is_err());
    active.set(true);
    tool.command = "other";
    assert!(owner.propose(&tool, file, ranges.clone()).is_err());
    tool.command = "owner-test";
    tool.generation = 2;
    assert!(owner.propose(&tool, file, ranges.clone()).is_err());
    tool.generation = 1;
    tool.budget.handles = 1;
    assert!(owner.propose(&tool, file, ranges.clone()).is_err());
    tool.budget = Budget::pure();
    let mut proposal = owner.propose(&tool, file, ranges.clone()).unwrap().unwrap();
    let patch = owner.review(&proposal).unwrap();
    assert_eq!(patch.splices.len(), 2);
    assert_eq!(patch.splices[0].bytes, 5..7);
    assert_eq!(patch.splices[0].expect.as_ref(), b" \t");
    assert_eq!(patch.splices[1].bytes, 12..14);
    assert_eq!(owner.source.working(file).unwrap().bytes, original);
    proposal.operations[0].target.end += 1;
    assert!(matches!(owner.submit(&proposal), Outcome::Refused(_)));
    proposal.operations[0].target.end -= 1;
    active.set(false);
    assert!(matches!(owner.submit(&proposal), Outcome::Refused(_)));
    active.set(true);
    owner.check(&proposal).unwrap();
    let Outcome::Applied(revision) = owner.submit(&proposal) else {
        panic!("working edit failed")
    };
    assert!(matches!(owner.submit(&proposal), Outcome::Stale));
    assert_eq!(fs::read(&path).unwrap(), original);
    let staged = owner
        .source
        .snapshot(file, SourceRevision(0))
        .unwrap()
        .stage()
        .unwrap();
    assert_eq!(owner.source.commit(staged).unwrap().revision, revision);
    assert_eq!(fs::read(path).unwrap(), b"priv\xff...\x00Xend\t");
}

#[test]
#[ignore = "set AUTHORING_COMPONENTS to the directory containing authoring_withdraw.wasm"]
fn withdraw_selected_statements_and_reopen_the_stored_graph() {
    pollster::block_on(async {
        let bytes = component("authoring_withdraw.wasm");
        let host = Host::new().unwrap();
        let tool = tool(&host, &bytes);
        let dir = tempfile::tempdir().unwrap();
        let open =
            || MereSessions::<_, Graph>::new_with(DirectoryBackend::open(dir.path()).unwrap());
        let sessions = open();
        let author = Author::person("urn:test:writer");
        let id = sessions
            .mint(author.clone(), None)
            .await
            .unwrap()
            .session_id;
        let mut session = sessions.open_with(id).await.unwrap();
        let mut seed = assertion("urn:note", "urn:cites", "urn:selected").unwrap();
        seed.asserted.extend(
            assertion("urn:note", "urn:cites", "urn:private")
                .unwrap()
                .asserted,
        );
        Statements::capture(&session, author.clone(), seed.clone())
            .unwrap()
            .transact(&mut session, &seed, SystemTime::now())
            .await
            .unwrap();
        let pick = ChangeSet {
            withdrawn: vec![seed.asserted[0].clone()],
            ..Default::default()
        };
        let active = Cell::new(true);
        let admitted = |call: &Call, grant: &Statements| {
            active.get()
                && call.generation == 1
                && call.command == "owner-test"
                && call.digest == proofs::Hash::sha256(&bytes).to_oci()
                && grant.allowed() == &pick
                && grant.author() == &author
        };
        let mut owner = StatementOwner {
            session: &mut session,
            admitted: &admitted,
        };
        let mut proposal = owner
            .propose(&tool, author.clone(), pick.clone())
            .unwrap()
            .unwrap();
        assert_eq!(proposal.operations, pick);
        let rev = owner.session.revision();
        proposal.operations.withdrawn.push(seed.asserted[1].clone());
        assert!(matches!(
            owner.check(&proposal),
            Err(Rejection::Refused(Refusal::OutsideGrant))
        ));
        assert!(matches!(
            owner.transact(&proposal).await,
            Err(Rejection::Refused(Refusal::OutsideGrant))
        ));
        proposal.operations = pick.clone();
        active.set(false);
        assert!(matches!(owner.submit(&proposal), Outcome::Refused(_)));
        assert_eq!(owner.session.revision(), rev);
        active.set(true);
        owner.check(&proposal).unwrap();
        assert_eq!(owner.session.revision(), rev);
        let receipt = owner.transact(&proposal).await.unwrap();
        assert_eq!(receipt.revision, rev + 1);
        assert!(matches!(owner.submit(&proposal), Outcome::Stale));
        // The directory backend admits a single open owner. Release both handles
        // and read from disk instead of reusing the in-memory graph.
        drop(session);
        drop(sessions);
        let reopened = open().open_with(id).await.unwrap();
        let rows: Vec<_> = resource_quads(reopened.graph().resources()).collect();
        assert!(!rows.contains(&seed.asserted[0]));
        assert!(rows.contains(&seed.asserted[1]));
    });
}

#[test]
#[ignore = "set AUTHORING_COMPONENTS to the directory containing authoring_withdraw.wasm"]
fn one_other_asserter_stops_the_compiled_tools_entire_batch() {
    use muniment::MemoryBackend;
    let bytes = component("authoring_withdraw.wasm");
    let host = Host::new().unwrap();
    let tool = tool(&host, &bytes);
    let author = Author::person("urn:test:writer");
    let mut session =
        MereSessions::<_, Graph>::new_with(MemoryBackend::new()).begin_with(author.clone(), None);
    let shared = assertion("urn:note", "urn:cites", "urn:shared").unwrap();
    let mut both = assertion("urn:note", "urn:cites", "urn:mine").unwrap();
    both.asserted.extend(shared.asserted.clone());
    for (actor, changes) in [
        (author.clone(), &both),
        (Author::person("urn:test:coauthor"), &shared),
    ] {
        Statements::capture(&session, actor, changes.clone())
            .unwrap()
            .apply(&mut session, changes, SystemTime::now())
            .unwrap();
    }
    let offered = ChangeSet {
        withdrawn: both.asserted,
        ..Default::default()
    };
    let before = (session.revision(), session.changes().len());
    let mut owner = StatementOwner {
        session: &mut session,
        admitted: &|_, grant| grant.allowed() == &offered,
    };
    let proposal = owner
        .propose(&tool, author, offered.clone())
        .unwrap()
        .unwrap();
    assert!(matches!(
        owner.check(&proposal),
        Err(Rejection::Refused(Refusal::Incomplete { .. }))
    ));
    let Outcome::Refused(why) = owner.submit(&proposal) else {
        panic!("partial write accepted")
    };
    assert!(why.to_string().contains("urn:test:coauthor"));
    assert_eq!(
        before,
        (owner.session.revision(), owner.session.changes().len())
    );
    let rows: Vec<_> = resource_quads(owner.session.graph().resources()).collect();
    assert!(offered.withdrawn.iter().all(|q| rows.contains(q)));
}
