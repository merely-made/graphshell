use mod_targets::{Admission, Kind, Target, admit, refusal};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn this_build_is_the_browser() {
    assert_eq!(Target::current(), Target::Browser);
}

#[wasm_bindgen_test]
fn browser_refuses_native_and_cwasm_with_a_reason() {
    for (kind, word) in [
        (Kind::Cwasm, "CPU"),
        (Kind::Native, "compiled into the binary"),
    ] {
        assert!(
            matches!(admit(kind, Target::Browser), Admission::Refused(_)),
            "{kind:?}"
        );
        let msg = refusal(kind, Target::Browser).expect("refused");
        assert!(msg.contains(word), "{msg}");
    }
}

#[wasm_bindgen_test]
fn browser_does_not_load_wasm_components_yet() {
    for kind in [Kind::DocumentScript, Kind::Parser, Kind::Viewer] {
        let a = admit(kind, Target::Browser);
        assert!(matches!(a, Admission::Planned(_)), "{kind:?}");
        assert!(!a.loads());
        let msg = refusal(kind, Target::Browser).expect("not loaded");
        assert!(
            msg.contains("no Wasm engine in the browser build yet"),
            "{msg}"
        );
    }
}

#[wasm_bindgen_test]
fn browser_plans_lua_packs_until_a_loader() {
    assert!(!admit(Kind::LuaPack, Target::Browser).loads());
    let msg = refusal(Kind::LuaPack, Target::Browser).expect("not loaded");
    assert!(msg.contains("no pack loader yet"), "{msg}");
}

#[wasm_bindgen_test]
fn desktop_loads_every_kind() {
    for kind in Kind::ALL {
        assert!(admit(kind, Target::Desktop).loads(), "{kind:?}");
    }
}
