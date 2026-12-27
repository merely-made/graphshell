use super::*;

#[test]
fn writes_and_values_survive_the_trip_and_refuse_a_wrong_length() {
    let writes = vec![
        WriteOp::Put {
            key: "log/a".into(),
            value: vec![0, 1, 2, 255],
        },
        WriteOp::Delete { key: "gone".into() },
        WriteOp::Put {
            key: "empty".into(),
            value: Vec::new(),
        },
    ];
    let bytes = encode_writes(&writes).unwrap();
    assert_eq!(decode_writes(&bytes).unwrap(), writes);
    assert!(decode_writes(&bytes[..bytes.len() - 1]).is_err());
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(decode_writes(&longer).is_err());
    assert!(decode_writes(&[0, 0]).is_err());

    let lengths = [Some(2), None, Some(0)];
    assert_eq!(
        split_values(&lengths, b"ab").unwrap(),
        [Some(b"ab".to_vec()), None, Some(Vec::new())]
    );
    assert!(split_values(&lengths, b"abc").is_err());
}
