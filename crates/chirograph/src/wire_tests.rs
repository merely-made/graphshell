use super::*;
use crate::{CarrierOutput, CarrierRequest, CarrierRequestBody, CarrierResponse};

fn request(id: u64) -> Vec<u8> {
    encode(&CarrierRequest {
        id,
        body: CarrierRequestBody::Close,
    })
    .unwrap()
}

#[test]
fn an_item_split_across_two_pushes_arrives_once() {
    let item = request(1);
    let mut items = ItemAssembler::default();
    items.push(&item[..3]);
    assert_eq!(
        items.next_item().unwrap(),
        None,
        "part of an item is not one"
    );
    items.push(&item[3..]);
    assert_eq!(items.next_item().unwrap(), Some(item));
    assert_eq!(items.next_item().unwrap(), None);
    assert!(items.is_empty());
}

#[test]
fn two_items_in_one_push_come_out_as_two() {
    let (a, b) = (request(1), request(2));
    let mut items = ItemAssembler::default();
    items.push(&[a.clone(), b.clone()].concat());
    assert_eq!(items.next_item().unwrap(), Some(a));
    assert_eq!(items.next_item().unwrap(), Some(b));
    assert_eq!(items.next_item().unwrap(), None);
}

#[test]
fn an_item_arriving_a_byte_at_a_time_is_walked_once() {
    let mut nested = Value::from(vec![0u8; 300]);
    for _ in 0..50 {
        nested = Value::map([("inner", nested), ("text", Value::from("ä €"))]);
    }
    let item = nested.encode();
    let mut items = ItemAssembler::default();
    for byte in &item[..item.len() - 1] {
        items.push(&[*byte]);
        assert_eq!(items.next_item().unwrap(), None);
    }
    items.push(&item[item.len() - 1..]);
    assert_eq!(items.next_item().unwrap(), Some(item));
}

#[test]
fn an_indefinite_length_or_stray_break_is_refused() {
    let mut items = ItemAssembler::default();
    items.push(&[0x82, 0x01, 0x02]);
    assert!(items.next_item().unwrap().is_some(), "control");
    for bad in [[0x9f, 0x01, 0xff], [0xff, 0x00, 0x00], [0x1c, 0x00, 0x00]] {
        let mut items = ItemAssembler::default();
        items.push(&bad);
        assert!(
            matches!(items.next_item(), Err(WireError::Malformed(_))),
            "{bad:02x?}"
        );
    }
}

#[test]
fn an_item_past_the_limit_is_refused_before_it_arrives() {
    let whole = Value::from(vec![7u8; 100]).encode();
    let mut items = ItemAssembler::limited(whole.len());
    items.push(&whole);
    assert_eq!(items.next_item().unwrap(), Some(whole.clone()));
    let most = whole.len() - 1;
    let heads: [&[u8]; 4] = [
        &whole[..2],
        &[0x5b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        &[0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
        &[0x82, 0x9b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    ];
    for head in heads {
        let mut items = ItemAssembler::limited(most);
        items.push(head);
        assert_eq!(items.next_item(), Err(WireError::TooLarge(most)), "{head:02x?}");
    }
    let mut many = ItemAssembler::limited(8);
    many.push(&[0x88, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(many.next_item(), Err(WireError::TooLarge(8)));
}

#[test]
fn the_unfinished_tail_is_named_at_end_of_stream() {
    let item = request(1);
    let mut items = ItemAssembler::default();
    items.push(&item);
    assert!(items.next_item().unwrap().is_some());
    assert_eq!(items.finish(), Ok(()), "control");
    items.push(&item[..2]);
    assert_eq!(items.next_item().unwrap(), None);
    assert_eq!(items.finish(), Err(WireError::Truncated(2)));
}

#[test]
fn a_value_round_trips_through_one_item() {
    let output = CarrierOutput::Response(CarrierResponse {
        id: 3,
        body: Ok(crate::CarrierResponseBody::Closed),
    });
    let item = encode(&output).unwrap();
    assert_eq!(decode::<CarrierOutput>(&item).unwrap(), output);
}

#[test]
fn non_canonical_trailing_or_foreign_bytes_are_refused() {
    let item = request(23);
    assert!(decode::<CarrierRequest>(&item).is_ok(), "control");
    let at = item.iter().position(|byte| *byte == 0x17).unwrap();
    let mut longer = item[..at].to_vec();
    longer.extend([0x18, 0x17]);
    longer.extend(&item[at + 1..]);
    assert!(matches!(
        decode::<CarrierRequest>(&longer),
        Err(WireError::Malformed(_))
    ));
    let mut trailing = item.clone();
    trailing.push(0x00);
    assert!(matches!(
        decode::<CarrierRequest>(&trailing),
        Err(WireError::Malformed(_))
    ));
    assert!(matches!(
        decode::<CarrierRequest>(&[0x01]),
        Err(WireError::Value(_))
    ));
}

#[test]
fn a_type_error_cannot_mask_bad_bytes_or_consume_the_next_item() {
    let invalid = [0x81, 0x18, 1];
    let stream = [invalid.as_slice(), &[0x81, 1], &request(7)].concat();
    let mut reader = ItemReader::new(&stream[..]);
    let mut next = || reader.next::<CarrierRequest>().unwrap().unwrap();
    assert!(matches!(next(), Err(WireError::Malformed(_))));
    assert!(matches!(next(), Err(WireError::Value(_))));
    assert_eq!(next().unwrap().id, 7);
    assert!(reader.next_item().unwrap().is_none());
    for bytes in [&[1, 1][..], &[0x81, 0x61], &[0xa2, 1, 0, 1, 2]] {
        assert!(matches!(
            decode::<CarrierRequest>(bytes),
            Err(WireError::Malformed(_))
        ));
    }
}

#[test]
fn a_reader_yields_items_and_names_a_truncated_end() {
    let stream = [request(1), request(2)].concat();
    let mut reader = ItemReader::new(&stream[..]);
    assert_eq!(
        reader
            .next::<CarrierRequest>()
            .unwrap()
            .unwrap()
            .unwrap()
            .id,
        1
    );
    assert_eq!(
        reader
            .next::<CarrierRequest>()
            .unwrap()
            .unwrap()
            .unwrap()
            .id,
        2
    );
    assert!(reader.next::<CarrierRequest>().unwrap().is_none());
    let cut = &stream[..stream.len() - 1];
    let mut reader = ItemReader::new(cut);
    assert!(reader.next_item().unwrap().is_some());
    assert_eq!(
        reader.next_item().unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

fn snapshot_output() -> CarrierOutput {
    let scene = sceno::Scene::new();
    CarrierOutput::Response(CarrierResponse {
        id: 5,
        body: Ok(crate::CarrierResponseBody::Snapshot(Box::new(
            crate::ProjectionSnapshot {
                version: crate::ProtocolVersion::V1,
                session: crate::ProjectionSession("fixture".into()),
                scene: crate::SceneSnapshot::from_dense(
                    crate::SceneEpoch(1),
                    crate::Revision(1),
                    scene,
                )
                .unwrap(),
                presentation: Default::default(),
                cache_policy: Default::default(),
            },
        ))),
    })
}

#[test]
fn a_snapshot_on_the_wire_is_its_envelope_and_nothing_else() {
    let output = snapshot_output();
    let item = encode(&output).unwrap();
    assert_eq!(decode::<CarrierOutput>(&item).unwrap(), output, "control");
    let body = &Value::decode(&item).unwrap()["body"]["Ok"]["Snapshot"];
    let envelope = crate::Envelope::read(body.as_bytes().unwrap()).unwrap();
    assert_eq!(envelope.kind, crate::EnvelopeKind::Keyframe);
    let CarrierOutput::Response(CarrierResponse {
        body: Ok(crate::CarrierResponseBody::Snapshot(snapshot)),
        ..
    }) = &output
    else {
        unreachable!()
    };
    let mut plain = Value::decode_owned(&item).unwrap();
    plain["body"]["Ok"].insert("Snapshot", Value::serialized(snapshot).unwrap());
    assert!(matches!(
        decode::<CarrierOutput>(&plain.encode()),
        Err(WireError::Value(_))
    ));
}

#[test]
fn bad_sealed_bytes_are_a_value_error_in_a_well_formed_carrier_item() {
    let mut item = Value::decode_owned(encode(&snapshot_output()).unwrap()).unwrap();
    let sealed = &mut item["body"]["Ok"]["Snapshot"];
    let mut envelope = Value::decode_owned(sealed.as_bytes().unwrap()).unwrap();
    envelope.insert("digest", Value::from(vec![0_u8; 32]));
    *sealed = Value::from(envelope.encode());
    assert!(matches!(
        decode::<CarrierOutput>(&item.encode()),
        Err(WireError::Value(message)) if message.contains("digest")
    ));
}

#[test]
fn the_json_edge_writes_and_reads_the_snapshot_plainly() {
    let output = snapshot_output();
    let json = serde_json::to_value(&output).unwrap();
    assert!(json["body"]["Ok"]["Snapshot"]["presentation"]["bindings"].is_array());
    assert_eq!(
        serde_json::from_value::<CarrierOutput>(json).unwrap(),
        output
    );
}
