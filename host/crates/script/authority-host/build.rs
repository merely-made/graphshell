use guest_build::{Guest, build_guest, materialize_wit};

fn main() {
    materialize_wit();
    build_guest(&Guest { dir: "guest", artifact: "authority_fixture_guest.wasm", watch: &[] });
}
