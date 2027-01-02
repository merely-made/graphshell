use super::*;
use crate::budget::{Budget, Limits, Meter};

fn action(label: &str) -> AdvertisedAction {
    AdvertisedAction {
        intent: IntentReference("owner:edit".into()),
        label: label.into(),
        explanation: "Review the current selection".into(),
        payload_schema: "selection/v2".into(),
        effect: IntentEffect::Curation,
        input_form: None,
        icon: None,
    }
}

fn offer(id: usize) -> SharedOffer {
    let mut actions = SharedActions::from(vec![
        action("Edit"),
        action("Edit"),
        action(&id.to_string()),
    ]);
    actions.link(1, Reference::first("owner:edit")).unwrap();
    SharedOffer {
        resource: ContentHash::of(b"one"),
        byte_size: 3,
        requires: PresentationCapability::NativeGlyph,
        codec: PresentationCodec::NativeGlyphV1,
        semantics: SharedSemantics {
            label: format!("Item {id}"),
            role: SemanticRole::Graphic,
            bounds: BoundsRelationship::FillFootprint,
            actions,
        },
    }
}

fn frame(n: usize) -> ProjectionSnapshot {
    let mut presentation = PresentationManifest::default();
    for i in 0..n {
        presentation
            .offers
            .insert(PresentationKey(i.to_string()), vec![offer(0)]);
    }
    ProjectionSnapshot {
        version: ProtocolVersion::V1_4,
        session: ProjectionSession("public".into()),
        scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(2), sceno::Scene::new()).unwrap(),
        presentation,
        cache_policy: Default::default(),
    }
}

#[test]
fn mixed_shared_and_unique_use_exact_sizes_at_index_transitions() {
    for n in [0, 1, 2, 23, 24, 25, 255, 256, 257] {
        for distinct in [1, 2, n.max(1)] {
            let mut b = Builder::default();
            let input = (0..n).map(|i| offer(i % distinct)).collect::<Vec<_>>();
            let rows = b.rows(&input).unwrap();
            let expanded = b
                .uses
                .iter()
                .map(|&i| b.profiles[i as usize].map(|&a| b.actions[a as usize].clone()))
                .collect();
            let inline = payload_bytes(&Descriptions::Inline(expanded)).unwrap();
            let tables = payload_bytes(&Descriptions::Tables {
                actions: b.actions.clone(),
                profiles: b.profiles.clone(),
                uses: b.uses.clone(),
            })
            .unwrap();
            let d = b.finish().unwrap();
            assert_eq!(
                payload_bytes(&d).unwrap(),
                if tables.len() < inline.len() {
                    tables
                } else {
                    inline
                }
            );
            let mut m = Meter::new(0, Limits::for_input(1_000_000)).unwrap();
            let mut r = Reader::new(d, &mut m).unwrap();
            assert_eq!(r.rows(rows).unwrap(), input);
            r.finish().unwrap();
        }
    }
}

#[test]
fn local_numbers_links_and_copy_on_write() {
    let s = frame(12);
    let bytes = envelope::seal(&s).unwrap();
    let mut copy: ProjectionSnapshot = envelope::open(&bytes).unwrap();
    assert_eq!(s, copy);
    assert!(ProjectionCaptureV1::from_projection(&copy).is_err());
    let mut it = copy.presentation.offers.values();
    assert!(
        it.next().unwrap()[0]
            .semantics
            .actions
            .shares_with(&it.next().unwrap()[0].semantics.actions)
    );
    let key = PresentationKey("0".into());
    copy.presentation.offers.get_mut(&key).unwrap()[0]
        .semantics
        .actions
        .swap(0, 2);
    assert!(
        !copy.presentation.offers[&key][0]
            .semantics
            .actions
            .has_links()
    );
    assert_eq!(s.presentation.changes_to(&copy.presentation).len(), 1);
    assert_eq!(envelope::seal(&s).unwrap(), bytes);
    copy.version = ProtocolVersion::V1;
    assert!(envelope::seal(&copy).is_err());
}

#[test]
fn reject_invalid_references_before_expanding() {
    assert!(references(&[0], [1].into_iter()).is_err());
    assert!(references(&[0, 0], [0, 1].into_iter()).is_err());
    assert!(references(&[0, 1], [0].into_iter()).is_err());
    assert!(references(&[0, 1], [1, 0].into_iter()).is_err());
    let mut b = Builder::default();
    b.rows(&[offer(1), offer(1)]).unwrap();
    let mut d = b.finish().unwrap();
    let Descriptions::Tables { uses, .. } = &mut d else {
        panic!()
    };
    uses[1] = u32::MAX;
    let mut m = Meter::new(0, Limits::for_input(65536)).unwrap();
    assert!(Reader::new(d, &mut m).is_err());
}

#[test]
fn reservation_fanout_and_low_headroom() {
    let shared = Budget::new(32);
    let held = shared.reserve(31).unwrap();
    assert!(shared.reserve(2).is_err());
    let b = shared.clone();
    assert_eq!(
        std::thread::spawn(move || b.reserve(1).unwrap().bytes())
            .join()
            .unwrap(),
        1
    );
    drop(held);
    assert_eq!(shared.available(), 32);
    assert!(shared.reserve(33).is_err());
    let s = frame(30);
    let bytes = envelope::seal(&s).unwrap();
    let header = Envelope::read(&bytes).unwrap();
    let mut limits = Limits::for_input(bytes.len());
    limits.eager = 0;
    limits.work = 90;
    assert_eq!(
        header
            .payload_with_limits::<ProjectionSnapshot>(limits)
            .unwrap(),
        s
    );
    limits.work = 89;
    assert!(
        header
            .payload_with_limits::<ProjectionSnapshot>(limits)
            .is_err()
    );
    limits.work = 91;
    limits.bytes = bytes.len();
    assert!(
        header
            .payload_with_limits::<ProjectionSnapshot>(limits)
            .is_err()
    );
    // A 2^32-1 element table with no body must not reserve a single row.
    let mut meter = Meter::new(5, Limits::for_input(64)).unwrap();
    #[derive(Deserialize)]
    struct Huge(#[serde(deserialize_with = "budget::table")] Vec<u64>);
    let value: ResultOf<Huge> = meter.decode(5, || envelope::strict(&[0x9a, 255, 255, 255, 255]));
    assert!(value.map(|v| v.0).is_err());
    // A key's offer array has a separate count. A single correct slot
    // must not mask an over-limit array inside that slot.
    let mut s = frame(1);
    s.presentation
        .offers
        .insert(PresentationKey("0".into()), vec![offer(0); 9]);
    let bytes = envelope::seal(&s).unwrap();
    let h = Envelope::read(&bytes).unwrap();
    let mut limits = Limits::for_input(bytes.len());
    limits.rows = 9;
    assert_eq!(
        h.payload_with_limits::<ProjectionSnapshot>(limits).unwrap(),
        s
    );
    limits.rows = 8;
    assert!(h.payload_with_limits::<ProjectionSnapshot>(limits).is_err());
}

#[test]
fn two_advertisements_same_id_do_not_save_by_caption() {
    use hest::{EffectClass, declarations::*};
    let mut catalog = Catalog::default();
    let d = Declaration {
        operation: Reference::first("owner:edit"),
        meaning: "edit".into(),
        label: "Edit".into(),
        signature: Signature {
            subjects: vec![],
            kind: Kind::Command {
                input: "selection/v2".into(),
                result: None,
                effect: EffectClass::Curation,
                destructive: false,
            },
            wit: None,
        },
        accepts: Default::default(),
        retain_label: false,
    };
    catalog
        .publish(
            Package {
                owner: "owner".into(),
                schema: 1,
                declarations: vec![d.clone()],
            },
            "owner",
            "owner",
            |_| true,
        )
        .unwrap();
    let p = Provider {
        operation: d.operation,
        signature: d.signature,
        key: "editing".into(),
        implementation: Version::FIRST,
        generation: 2,
    };
    let list = offer(0).semantics.actions;
    assert!(list.verified(1, &catalog, &p, &list[1]).is_none());
    catalog.implement(p.clone()).unwrap();
    assert!(list.verified(0, &catalog, &p, &list[0]).is_none());
    assert!(list.verified(1, &catalog, &p, &list[1]).is_some());
    assert!(list.verified(1, &catalog, &p, &list[2]).is_none());
    catalog.remove_provider("editing");
    assert!(list.verified(1, &catalog, &p, &list[1]).is_none());
}

#[test]
fn an_inline_diff_never_needs_a_previous_table() {
    let mut s = frame(4);
    let mut legacy = frame(4);
    for offers in legacy.presentation.offers.values_mut() {
        for offer in offers {
            offer.semantics.actions = SharedActions::from(offer.semantics.actions.to_vec())
        }
    }
    for v in [ProtocolVersion::V1, ProtocolVersion::V1_4] {
        legacy.version = v;
        let round: ProjectionSnapshot = envelope::open(&envelope::seal(&legacy).unwrap()).unwrap();
        let capture = ProjectionCaptureV1::from_projection(&round).unwrap();
        assert_eq!(
            ProjectionCaptureV1::decode(&capture.encode().unwrap())
                .unwrap()
                .presentation,
            legacy.presentation
        );
    }
    let original = s.presentation.clone();
    let mut changed = s.clone();
    changed.scene.revision = Revision(3);
    changed
        .presentation
        .offers
        .get_mut(&PresentationKey("1".into()))
        .unwrap()[0]
        .semantics
        .label = "changed".into();
    let diff = ProjectionDiff {
        session: s.session.clone(),
        version: s.version,
        scene: s.scene.diff_to(&changed.scene).unwrap(),
        presentation: s.presentation.changes_to(&changed.presentation),
        status: None,
    };
    let bytes = envelope::seal(&diff).unwrap();
    assert!(bytes.windows(6).any(|x| x == b"Inline"));
    let reopened: ProjectionDiff = envelope::open(&bytes).unwrap();
    s.presentation.apply_changes(&reopened.presentation);
    assert_eq!(s.presentation, changed.presentation);
    assert_ne!(s.presentation, original);
}

#[test]
fn charge_lives_through_mount_and_refusal_returns_the_reservation() {
    let src = envelope::seal(&frame(31)).unwrap();
    let caps = Limits::for_input(src.len());
    let host = Budget::new(caps.bytes);
    let held = host.open::<ProjectionSnapshot>(&src, caps).unwrap();
    let n = held.charged();
    assert_eq!(host.available(), caps.bytes - n);
    let rest = host.reserve(host.available()).unwrap();
    assert!(host.open::<ProjectionSnapshot>(&src, caps).is_err());
    assert_eq!(host.available(), 0);
    assert_eq!(held.presentation.offers.len(), 31);
    drop((held, rest));
    assert_eq!(host.available(), caps.bytes);
    for bytes in [n - 1, n, n + 1] {
        let result = host.open::<ProjectionSnapshot>(&src, Limits { bytes, ..caps });
        assert_eq!(result.is_ok(), bytes >= n);
        drop(result);
        assert_eq!(host.available(), caps.bytes);
    }
}

#[test]
fn preparation_needs_validated_storage_and_host_headroom() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn prepare(input: usize, storage: usize, headroom: usize) {
        assert!(input > 0 && storage > 0 && storage <= headroom);
        CALLS.fetch_add(1, Ordering::Relaxed);
    }
    let bytes = envelope::seal(&frame(25)).unwrap();
    let mut limits = Limits::for_input(bytes.len());
    let b = Budget::new(limits.bytes);
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(
        b.open_with_headroom::<ProjectionSnapshot>(&bad, limits, Some(prepare))
            .is_err()
    );
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    b.open_with_headroom::<ProjectionSnapshot>(&bytes, limits, Some(prepare))
        .unwrap();
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    limits.eager = 0;
    b.open_with_headroom::<ProjectionSnapshot>(&bytes, limits, Some(prepare))
        .unwrap();
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
}

#[test]
fn varying_one_action_does_not_duplicate_every_other_action() {
    let mut s = frame(32);
    for i in 0..32 {
        s.presentation
            .offers
            .insert(PresentationKey(i.to_string()), vec![offer(i)]);
    }
    let decoded: ProjectionSnapshot = envelope::open(&envelope::seal(&s).unwrap()).unwrap();
    for value in [&s, &decoded] {
        let actions = |k: &str| {
            &value
                .presentation
                .offers
                .get(&PresentationKey(k.to_owned()))
                .unwrap()[0]
                .semantics
                .actions
        };
        let (a, b) = (actions("1"), actions("2"));
        assert!(!a.shares_with(b));
        assert!(std::ptr::eq(a.first().unwrap(), b.first().unwrap()));
        assert_ne!(a.get(2), b.get(2));
    }
}
