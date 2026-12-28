use super::*;
use muniment::{Backend, MemoryBackend};

#[test]
fn a_record_written_before_c7_is_refused_by_name() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pre_c7_live_view.json"
    ))
    .unwrap();
    let dump: serde_json::Value = serde_json::from_str(&text).unwrap();
    pollster::block_on(async {
        let mut store = MemoryBackend::new();
        let mut payload = None;
        for (key, value) in dump["entries"].as_object().unwrap() {
            let hex = value.as_str().unwrap();
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            if key.starts_with("blob:") {
                payload = Some(bytes.clone());
            }
            store.put(key, &bytes).await.unwrap();
        }
        let payload = payload.expect("the record's payload blob");
        for word in ["camera", "focus", "mirror_tiles"] {
            assert!(
                payload.windows(word.len()).any(|w| w == word.as_bytes()),
                "the fixture holds {word}"
            );
        }

        let id = ManifestId::of_blob(&payload);
        let error = load_live_view_record(&mut store, id)
            .await
            .expect_err("a pre-C7 record names a hidden relation by ordinal tag");
        assert!(
            error
                .to_string()
                .contains(incipit::view::RELATION_ORDINAL_TAG),
            "{error}"
        );
        for (key, value) in dump["entries"].as_object().unwrap() {
            let held = store.get(key).await.unwrap().expect("the entry is kept");
            let hex: String = held.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(hex, value.as_str().unwrap(), "{key} is left as it is");
        }
    });
}
