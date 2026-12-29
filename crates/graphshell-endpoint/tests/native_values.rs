#![cfg(feature = "values")]

use graphshell_endpoint::values::projections::{Failure, PresentationCapability, SessionOpened};
use serde_json::json;

#[test]
fn native_json_keeps_record_enum_and_variant_spellings() {
    let opened = json!({
        "version": {"major": 1, "minor": 0},
        "descriptor": {"label": "test", "projections": []},
        "status": "live",
        "expiresAtMs": 7
    });
    let data: SessionOpened = serde_json::from_value(opened.clone()).unwrap();
    assert_eq!(data.expires_at_ms, Some(7));
    assert_eq!(serde_json::to_value(data).unwrap(), opened);
    assert_eq!(
        serde_json::to_value(PresentationCapability::PortableCard).unwrap(),
        "portable-card"
    );
    let failure = json!({"tag": "too-large", "val": 1048577});
    let decoded: Failure = serde_json::from_value(failure.clone()).unwrap();
    assert_eq!(decoded, Failure::TooLarge(1048577));
    assert_eq!(serde_json::to_value(decoded).unwrap(), failure);
    assert_eq!(
        serde_json::to_value(Failure::Revoked).unwrap(),
        json!({"tag": "revoked"})
    );
    assert!(serde_json::from_value::<Failure>(json!({"TooLarge": 1048577})).is_err());
}

#[test]
fn data_module_has_no_component_or_rpc_entry_points() {
    let source = include_str!(concat!(env!("OUT_DIR"), "/values.rs"));
    for item in [
        "__WIT_BINDGEN_COMPONENT_TYPE",
        "link_section",
        "export_name",
        "pub fn ",
        "impl Wire for",
        "pub trait Handler",
    ] {
        assert!(!source.contains(item), "unexpected {item}");
    }
}

#[cfg(feature = "value-wire")]
#[test]
fn optional_codec_uses_the_native_type() {
    use script_wire::{Wire, finish};
    let value = Failure::TooLarge(1048577);
    let mut bytes = Vec::new();
    value.put(&mut bytes);
    assert_eq!(bytes, [2, 0x81, 0x80, 0x40]);
    assert_eq!(finish::<Failure>(&bytes).unwrap(), value);
    bytes.push(0);
    assert!(finish::<Failure>(&bytes).is_err());
}
