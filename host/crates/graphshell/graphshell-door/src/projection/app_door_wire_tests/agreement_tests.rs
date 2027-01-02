use super::*;
use agreement::{Agreement, Expected};
use chirograph::{EndpointDescriptor, ProjectionOffer, SessionStatus};

fn request(version: ProtocolVersion) -> ProjectionRequest {
    ProjectionRequest {
        version,
        session: keyframe().session,
        score: sceno::Score::new(sceno::Arrangement::Spiral(Default::default())),
    }
}

fn opened(version: ProtocolVersion, advertised: ProtocolVersion) -> CarrierResponseBody {
    CarrierResponseBody::Opened(Box::new(SessionOpened {
        version,
        descriptor: EndpointDescriptor {
            label: "test".into(),
            projections: vec![ProjectionOffer {
                label: "projection".into(),
                request: request(advertised),
            }],
        },
        status: SessionStatus::Live,
        expires_at_ms: None,
    }))
}

#[test]
fn a_lower_peer_binds_only_after_a_consistent_open_and_cannot_renegotiate() {
    let mut agreement = Agreement::default();
    let offered = ProtocolVersion::V1;
    let lower = ProtocolVersion::V1_1;
    let higher = ProtocolVersion::V1_4;
    for response in [opened(lower, offered), opened(higher, higher)] {
        assert!(
            agreement
                .accept(Expected::Open(offered), &response)
                .is_err()
        );
    }
    assert!(
        agreement
            .expect(&CarrierRequestBody::Snapshot(request(higher)))
            .is_err()
    );
    agreement
        .accept(Expected::Open(offered), &opened(lower, lower))
        .unwrap();
    assert!(
        agreement
            .accept(Expected::Open(offered), &opened(offered, offered))
            .is_err()
    );
    assert_eq!(agreement.version(), lower);
    assert!(
        agreement
            .expect(&CarrierRequestBody::Snapshot(request(offered)))
            .is_err()
    );
    agreement
        .expect(&CarrierRequestBody::Snapshot(request(lower)))
        .unwrap();
}

#[test]
fn a_valid_envelope_cannot_cross_the_bound_minor_or_session() {
    let mut agreement = Agreement::default();
    let v = ProtocolVersion::V1_2;
    agreement
        .accept(Expected::Open(ProtocolVersion::V1), &opened(v, v))
        .unwrap();
    let expected = || Expected::Snapshot(keyframe().session, v);
    let mut frame = keyframe();
    let wrap = |s| CarrierResponseBody::Snapshot(Box::new(s));
    assert!(agreement.accept(expected(), &wrap(frame.clone())).is_err());
    frame.version = v;
    agreement.accept(expected(), &wrap(frame.clone())).unwrap();
    frame.session.0.push('x');
    assert!(agreement.accept(expected(), &wrap(frame)).is_err());
    let mut first = diff(8);
    first.version = v;
    let mixed = ResumeReply::Diffs(vec![first, diff(9)]);
    assert!(
        agreement
            .accept(
                Expected::Resume(keyframe().session),
                &CarrierResponseBody::Resume(mixed)
            )
            .is_err()
    );
}
