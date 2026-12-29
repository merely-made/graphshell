use settings_wit::bindings::{Guard, Value, WriteRequest};

#[test]
fn a_settings_request_is_plain_data() {
    let request = WriteRequest {
        request_id: "a".into(),
        reference: "appearance".into(),
        setting_id: "ui.zoom".into(),
        expected: Guard {
            owner: "local".into(),
            domain: "ui".into(),
            revision: 3,
        },
        value: Value::Number(1.25),
    };
    let snapshot = request.clone();
    assert_eq!(snapshot.expected.revision, 3);
    assert_eq!(snapshot, request);

    let source = include_str!(concat!(env!("OUT_DIR"), "/values.rs"));
    assert!(!source.contains("__WIT_BINDGEN_COMPONENT_TYPE"));
    assert!(!source.contains("pub trait Handler"));
    assert!(!source.contains("pub struct Client"));
}
