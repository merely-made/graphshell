use guest_build::{Guest, build_guest, materialize_wit};

const FIXTURE: Guest = Guest { dir: "guest", artifact: "block_fixture_guest.wasm", watch: &[] };

fn main() {
    materialize_wit();
    println!(
        "cargo::rustc-env=BLOCK_HOST_FIXTURE_GUEST_WASM={}",
        FIXTURE.path().display()
    );
    println!("cargo::rerun-if-env-changed=BLOCK_HOST_SKIP_FIXTURE");
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some()
        && std::env::var_os("BLOCK_HOST_SKIP_FIXTURE").is_none()
    {
        build_guest(&FIXTURE);
    }
}
