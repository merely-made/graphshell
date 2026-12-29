use guest_build::{Guest, build_guest, materialize_wit};

const GUESTS: &[Guest] = &[
    Guest { dir: "guest", artifact: "app_core_guest.wasm", watch: &[] },
    Guest { dir: "guest-projection", artifact: "projection_guest.wasm", watch: &[] },
    Guest { dir: "guest-relay", artifact: "relay_guest.wasm", watch: &[] },
    Guest {
        dir: "guest-settings",
        artifact: "settings_guest.wasm",
        watch: &[
            "../../system/settings-wit/src",
            "../../system/settings-wit/build.rs",
            "../../system/settings-wit/Cargo.toml",
        ],
    },
];

fn main() {
    materialize_wit();
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some() {
        GUESTS.iter().for_each(build_guest);
    }
}
