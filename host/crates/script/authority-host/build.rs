use guest_build::{Guest, build_guest, materialize_wit};

fn main() {
    materialize_wit();
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some() {
        build_guest(&Guest { dir: "guest", artifact: "authority_fixture_guest.wasm", watch: &[] });
    }
}
