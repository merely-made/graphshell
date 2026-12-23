use guest_build::{Guest, build_guest, materialize_wit};

const GUESTS: &[Guest] = &[
    Guest { dir: "guest", artifact: "document_core_guest.wasm", watch: &[] },
    Guest { dir: "guest-bomb", artifact: "document_core_guest_bomb.wasm", watch: &[] },
];

fn main() {
    materialize_wit();
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some() {
        GUESTS.iter().for_each(build_guest);
    }
}
