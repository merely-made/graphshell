use guest_build::{Guest, build_guest, materialize_wit};

const PARSER: Guest =
    Guest { dir: "guest-parser", artifact: "parser_fixture_guest.wasm", watch: &[] };
const VIEWER: Guest =
    Guest { dir: "guest-viewer", artifact: "viewer_fixture_guest.wasm", watch: &[] };

fn main() {
    materialize_wit();
    for (var, guest) in [
        ("MOD_HOST_PARSER_FIXTURE_WASM", &PARSER),
        ("MOD_HOST_VIEWER_FIXTURE_WASM", &VIEWER),
    ] {
        println!("cargo::rustc-env={var}={}", guest.path().display());
    }
    println!("cargo::rerun-if-env-changed=MOD_HOST_SKIP_FIXTURE");
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some()
        && std::env::var_os("MOD_HOST_SKIP_FIXTURE").is_none()
    {
        build_guest(&PARSER);
        build_guest(&VIEWER);
    }
}
