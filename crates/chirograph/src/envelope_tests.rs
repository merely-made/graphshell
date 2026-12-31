use sceno::{Footprint, ProjectedItem, Representation, Scene, SourceRef, Transform2};
use scenotime::{SceneDiff, SceneOp};

use super::*;
use crate::{CachePolicy, PresentationManifest, ProjectionSession, ProtocolVersion};

fn engine(cursor: u64) -> EngineRevision {
    EngineRevision {
        session: "engine-session".into(),
        cursor,
        digest: format!("v2:{cursor:064x}"),
    }
}

fn keyframe() -> ProjectionSnapshot {
    let mut scene = Scene::new();
    let source = scene.intern_source(SourceRef::new("mere.graph", "node:a"));
    scene.items.push(ProjectedItem {
        source,
        space: Scene::WORLD,
        transform: Transform2::translation(1.5, -2.0),
        footprint: Footprint::Circle { radius: 4.0 },
        representation: Representation::Glyph,
        layer: 0,
        visible: true,
        hit: None,
        channels: vec![("weight".into(), 0.25)],
    });
    ProjectionSnapshot {
        version: ProtocolVersion::V1,
        session: ProjectionSession("projection-session".into()),
        scene: crate::SceneSnapshot::from_dense(SceneEpoch(3), Revision(7), scene)
            .unwrap()
            .with_engine_revision(engine(41)),
        presentation: PresentationManifest::default(),
        cache_policy: CachePolicy::default(),
    }
}

fn diff() -> ProjectionDiff {
    ProjectionDiff {
        version: ProtocolVersion::V1,
        session: ProjectionSession("projection-session".into()),
        scene: SceneDiff::new(
            SceneEpoch(3),
            Revision(7),
            Revision(8),
            vec![SceneOp::SetItemLayer {
                index: sceno::InstanceId(0),
                layer: 2,
            }],
        )
        .with_engine(engine(41), engine(42)),
        presentation: Vec::new(),
        status: None,
    }
}

fn forge(edit: impl FnOnce(&mut Value<'static>)) -> Vec<u8> {
    let bytes = seal(&keyframe()).unwrap();
    let mut envelope = Value::decode_owned(&bytes).unwrap();
    envelope.remove(DIGEST);
    edit(&mut envelope);
    let digest = digest_of(&envelope);
    envelope.insert(DIGEST, Value::from(digest.to_vec()));
    envelope.encode()
}

#[test]
fn a_keyframe_and_a_diff_round_trip() {
    let snapshot = keyframe();
    assert_eq!(
        open::<ProjectionSnapshot>(&seal(&snapshot).unwrap()).unwrap(),
        snapshot
    );
    let delta = diff();
    let sealed = seal(&delta).unwrap();
    let envelope = Envelope::read(&sealed).unwrap();
    assert_eq!(envelope.kind, EnvelopeKind::Diff);
    assert_eq!(envelope.identity.engine, Some(engine(42)));
    assert_eq!(envelope.identity.revision, Revision(8));
    assert_eq!(envelope.payload::<ProjectionDiff>().unwrap(), delta);
}

#[test]
fn sealing_is_deterministic() {
    assert_eq!(seal(&keyframe()).unwrap(), seal(&keyframe()).unwrap());
}

#[test]
fn non_canonical_bytes_are_refused() {
    let bytes = seal(&keyframe()).unwrap();
    assert!(open::<ProjectionSnapshot>(&bytes).is_ok(), "control");
    let epoch = [0x65, b'e', b'p', b'o', b'c', b'h', 0x03];
    let at = bytes
        .windows(epoch.len())
        .position(|window| window == epoch)
        .unwrap();
    let mut longer = bytes[..at + 6].to_vec();
    longer.extend([0x18, 0x03]);
    longer.extend(&bytes[at + 7..]);
    assert!(matches!(
        open::<ProjectionSnapshot>(&longer),
        Err(EnvelopeError::NonCanonical(_))
    ));
}

#[test]
fn a_non_canonical_payload_is_refused_under_an_honest_digest() {
    let honest = forge(|_| {});
    assert!(open::<ProjectionSnapshot>(&honest).is_ok(), "control");
    let unsorted = forge(|envelope| {
        let payload = envelope.get(PAYLOAD).unwrap().as_bytes().unwrap().to_vec();
        let value = Value::decode(&payload).unwrap();
        let map = value.as_map().unwrap();
        let mut entries: Vec<_> = map.iter().collect();
        entries.swap(0, 1);
        let mut out = vec![0xa0 | entries.len() as u8];
        for (key, value) in entries {
            out.extend(key.encode());
            out.extend(value.encode());
        }
        envelope.insert(PAYLOAD, Value::from(out));
    });
    assert!(matches!(
        open::<ProjectionSnapshot>(&unsorted),
        Err(EnvelopeError::NonCanonical(_))
    ));
}

#[test]
fn payload_bytes_take_precedence_over_a_wrong_shape() {
    let open_payload = |bytes: &[u8]| {
        let sealed = forge(|outer| {
            outer.insert(PAYLOAD, Value::from(bytes.to_vec()));
        });
        open::<ProjectionSnapshot>(&sealed)
    };
    // The snapshot visitor rejects an array immediately. Its contents
    // still determine whether the envelope is malformed or noncanonical.
    assert!(matches!(
        open_payload(&[0x81, 1]),
        Err(EnvelopeError::Payload(_))
    ));
    for bytes in [
        &[0x81, 0x18, 1][..],
        &[0x83, 0x18, 1],
        &[0xa2, 1, 0, 1, 1],
        &[0xa2, 1, 0, 0, 1],
    ] {
        assert!(
            matches!(open_payload(bytes), Err(EnvelopeError::NonCanonical(_))),
            "{bytes:02x?}"
        );
    }
    for bytes in [
        &[1, 1][..],
        &[0x81, 0x61],
        &[0x81, 0x61, 0xff],
        &[0xa2, 1, 0, 1, 0xff],
    ] {
        assert!(
            matches!(open_payload(bytes), Err(EnvelopeError::Malformed(_))),
            "{bytes:02x?}"
        );
    }
}

#[test]
fn simple_values_are_not_numbers_on_either_typed_path() {
    // A dynamic field dispatches through deserialize_any, unlike a typed
    // integer. Reuse the identity fields of the keyframe fixture.
    #[derive(Debug, PartialEq, Serialize, serde::Deserialize)]
    struct Dynamic(serde_json::Value);

    impl Enveloped for Dynamic {
        const KIND: EnvelopeKind = EnvelopeKind::Keyframe;

        fn identity(&self) -> Result<EnvelopeIdentity, EnvelopeError> {
            keyframe().identity()
        }
    }

    let payload = |bytes: &[u8]| {
        let sealed = forge(|outer| {
            outer.insert(PAYLOAD, Value::from(bytes.to_vec()));
        });
        open::<Dynamic>(&sealed)
    };
    for (bytes, expected) in [
        (&[0x01][..], serde_json::json!(1)),
        (&[0x18, 42], serde_json::json!(42)),
        (&[0xf4], serde_json::json!(false)),
        (&[0xf5], serde_json::json!(true)),
        (&[0xf6], serde_json::Value::Null),
    ] {
        assert_eq!(
            crate::wire::decode::<serde_json::Value>(bytes).unwrap(),
            expected
        );
        assert_eq!(payload(bytes).unwrap(), Dynamic(expected));
    }
    for bytes in [&[0xe1][..], &[0xf7], &[0xf8, 42]] {
        assert!(Value::decode(bytes).is_ok(), "valid CBOR simple value");
        assert!(matches!(
            crate::wire::decode::<serde_json::Value>(bytes),
            Err(crate::wire::WireError::Value(_))
        ));
        assert!(matches!(payload(bytes), Err(EnvelopeError::Payload(_))));
    }
}

#[test]
fn an_unknown_version_is_refused() {
    assert!(
        open::<ProjectionSnapshot>(&forge(|e| {
            e.insert(VERSION, Value::from(ENVELOPE_VERSION));
        }))
        .is_ok()
    );
    let newer = forge(|e| {
        e.insert(VERSION, Value::from(ENVELOPE_VERSION + 1));
    });
    assert_eq!(
        open::<ProjectionSnapshot>(&newer),
        Err(EnvelopeError::UnknownVersion(ENVELOPE_VERSION + 1))
    );
}

#[test]
fn a_projection_without_an_engine_declares_none() {
    let mut unbound = keyframe();
    unbound.scene.engine_revision = None;
    let sealed = seal(&unbound).unwrap();
    let header = Envelope::read(&sealed).unwrap();
    assert_eq!(header.identity.engine, None);
    let envelope = Value::decode(&sealed).unwrap();
    assert!(
        envelope.get(ENGINE).unwrap().data_type().is_null(),
        "the marker is written, not omitted"
    );
    assert_eq!(header.payload::<ProjectionSnapshot>().unwrap(), unbound);
    let mut delta = diff();
    delta.scene.base_engine = None;
    delta.scene.engine_revision = None;
    assert_eq!(
        open::<ProjectionDiff>(&seal(&delta).unwrap()).unwrap(),
        delta
    );
}

#[test]
fn a_diff_naming_one_engine_revision_is_not_sealed() {
    assert!(seal(&diff()).is_ok(), "control");
    let mut half = diff();
    half.scene.base_engine = None;
    assert_eq!(
        seal(&half),
        Err(EnvelopeError::MissingIdentity("base_engine"))
    );
    let mut other = diff();
    other.scene.engine_revision = None;
    assert_eq!(
        seal(&other),
        Err(EnvelopeError::MissingIdentity("engine_revision"))
    );
}

#[test]
fn a_header_without_its_identity_is_refused() {
    for name in [ENGINE, EPOCH, REVISION] {
        assert!(
            open::<ProjectionSnapshot>(&forge(|_| {})).is_ok(),
            "control"
        );
        let headless = forge(|e| {
            e.remove(name);
        });
        assert_eq!(
            open::<ProjectionSnapshot>(&headless),
            Err(EnvelopeError::MissingIdentity(name)),
            "{name}"
        );
    }
    let sessionless = forge(|e| {
        e.get_mut(ENGINE).unwrap().remove("session");
    });
    assert_eq!(
        open::<ProjectionSnapshot>(&sessionless),
        Err(EnvelopeError::MissingIdentity("session"))
    );
}

#[test]
fn a_no_engine_header_over_an_engine_payload_is_refused() {
    assert!(
        open::<ProjectionSnapshot>(&forge(|_| {})).is_ok(),
        "control"
    );
    let forged = forge(|e| {
        e.insert(ENGINE, Value::null());
    });
    assert_eq!(
        open::<ProjectionSnapshot>(&forged),
        Err(EnvelopeError::IdentityMismatch)
    );
}

#[test]
fn an_unknown_payload_field_is_refused() {
    let honest = payload_bytes(&keyframe()).unwrap();
    assert!(
        open::<ProjectionSnapshot>(&forge(|e| {
            e.insert(PAYLOAD, Value::from(honest.clone()));
        }))
        .is_ok(),
        "control"
    );
    for path in [&[][..], &["scene"][..], &["scene", "tables"][..]] {
        let mut payload = Value::decode_owned(&honest).unwrap();
        let mut at = &mut payload;
        for key in path {
            at = at.get_mut(*key).unwrap();
        }
        at.insert("note", Value::from("unlisted"));
        let forged = forge(|e| {
            e.insert(PAYLOAD, Value::from(payload.encode()));
        });
        assert!(
            matches!(
                open::<ProjectionSnapshot>(&forged),
                Err(EnvelopeError::Payload(ref e)) if e.contains("unknown field")
            ),
            "{path:?}"
        );
    }
}

#[test]
fn a_digest_mismatch_is_refused() {
    let bytes = seal(&keyframe()).unwrap();
    assert!(open::<ProjectionSnapshot>(&bytes).is_ok(), "control");
    let session = b"projection-session";
    let at = bytes
        .windows(session.len())
        .position(|window| window == session)
        .unwrap();
    let mut tampered = bytes.clone();
    tampered[at] = b'P';
    assert_eq!(
        open::<ProjectionSnapshot>(&tampered),
        Err(EnvelopeError::DigestMismatch)
    );
    let mut wrong = Value::decode_owned(&bytes).unwrap();
    wrong.insert(DIGEST, Value::from(vec![0u8; 32]));
    assert_eq!(
        open::<ProjectionSnapshot>(&wrong.encode()),
        Err(EnvelopeError::DigestMismatch)
    );
}

#[test]
fn the_digest_is_domain_separated() {
    let bytes = seal(&keyframe()).unwrap();
    let mut envelope = Value::decode_owned(&bytes).unwrap();
    let digest = envelope.remove(DIGEST).unwrap();
    assert_eq!(digest.as_bytes().unwrap(), digest_of(&envelope));
    assert_ne!(
        digest.as_bytes().unwrap(),
        blake3::hash(&envelope.encode()).as_bytes(),
        "a plain hash of the same bytes is not the envelope digest"
    );
}

#[test]
fn a_header_that_is_not_the_payloads_own_is_refused() {
    assert!(
        open::<ProjectionSnapshot>(&forge(|_| {})).is_ok(),
        "control"
    );
    let elsewhere = forge(|e| {
        e.insert(EPOCH, Value::from(4u64));
    });
    assert!(
        Envelope::read(&elsewhere).is_ok(),
        "the header alone verifies"
    );
    assert_eq!(
        open::<ProjectionSnapshot>(&elsewhere),
        Err(EnvelopeError::IdentityMismatch)
    );
    let other_engine = forge(|e| {
        e.insert(ENGINE, Value::serialized(&engine(40)).unwrap());
    });
    assert_eq!(
        open::<ProjectionSnapshot>(&other_engine),
        Err(EnvelopeError::IdentityMismatch)
    );
}

#[test]
fn an_unknown_field_or_kind_is_refused() {
    assert!(
        open::<ProjectionSnapshot>(&forge(|_| {})).is_ok(),
        "control"
    );
    let extra = forge(|e| {
        e.insert("note", Value::from("hello"));
    });
    assert!(matches!(
        open::<ProjectionSnapshot>(&extra),
        Err(EnvelopeError::UnknownField(_))
    ));
    let extra_engine = forge(|e| {
        e.get_mut(ENGINE).unwrap().insert("host", Value::from("x"));
    });
    assert!(matches!(
        open::<ProjectionSnapshot>(&extra_engine),
        Err(EnvelopeError::UnknownField(_))
    ));
    let resume = forge(|e| {
        e.insert(KIND, Value::from("resume"));
    });
    assert_eq!(
        open::<ProjectionSnapshot>(&resume),
        Err(EnvelopeError::Kind("resume".into()))
    );
    assert_eq!(
        open::<ProjectionDiff>(&seal(&keyframe()).unwrap()),
        Err(EnvelopeError::Kind("keyframe".into())),
        "a keyframe is not opened as a diff"
    );
}

#[test]
fn trailing_bytes_are_refused() {
    let mut bytes = seal(&keyframe()).unwrap();
    assert!(open::<ProjectionSnapshot>(&bytes).is_ok(), "control");
    bytes.push(0x00);
    assert!(matches!(
        open::<ProjectionSnapshot>(&bytes),
        Err(EnvelopeError::Malformed(_))
    ));
}
