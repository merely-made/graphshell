use super::*;
use mere_source_edit::{
    EditError, SourceSnapshot, SourceStamp,
    grant::{Access, Limits},
};

/// Build line-endings for wasm32-wasip2 before running this integration test.
#[test]
#[ignore = "requires the built line-endings component via AUTHORING_COMPONENT"]
fn component_proposals_are_bounded_and_stale_safe() {
    let bytes = std::fs::read(std::env::var_os("AUTHORING_COMPONENT").unwrap()).unwrap();
    let host = Host::new().unwrap();
    let source = "private\r\n雪\r\nend\r\n";
    let stamp = SourceStamp {
        document: "private/file".to_owned(),
        instance: 5,
        revision: 7,
    };
    let snapshot = SourceSnapshot::capture(stamp.clone(), source);
    let offer = |range, limit| {
        Grant::open(
            snapshot.clone(),
            Access::Selected(std::iter::once(range).collect()),
            Limits {
                windows: 1,
                read_bytes: 64,
                operations: limit,
                write_bytes: 64,
            },
        )
        .unwrap()
    };
    let request = host
        .text_request(
            &bytes,
            Budget::pure(),
            offer(9..14, 1),
            "run",
            "line-endings",
            "knot",
        )
        .unwrap()
        .unwrap();
    request.check_text("knot", &stamp, source).unwrap();
    let plan = request.operations;
    assert_eq!(plan.preview(), "private\r\n雪\nend\r\n");
    assert_eq!(
        plan.application(&stamp, source).unwrap().text,
        plan.preview()
    );
    let mut stale = stamp;
    stale.revision += 1;
    assert_eq!(
        plan.application(&stale, source),
        Err(EditError::StaleRevision)
    );
    assert!(
        host.propose_text(&bytes, Budget::pure(), offer(9..13, 1))
            .unwrap()
            .is_none()
    );
    assert!(
        host.propose_text(&bytes, Budget::pure(), offer(9..14, 0))
            .is_err()
    );
    let request = Request {
        request_id: "mismatch".into(),
        author: "line-endings".into(),
        owner: "bytes".into(),
        target: (),
        expected: 1u64,
        schema: "mere.authoring.bytes/1".into(),
        operations: vec![vec![0xff, 13, 10]],
    };
    assert!(host.propose_bytes(&bytes, Budget::pure(), request).is_err());
    assert!(
        host.propose_text(
            &bytes,
            Budget {
                fuel: 1,
                ..Budget::pure()
            },
            offer(9..14, 1)
        )
        .is_err()
    );
}
