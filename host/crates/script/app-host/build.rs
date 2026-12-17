// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Builds the component guests the integration tests load. Each test names its artifact by a
//! path from the package root, overridable by an environment variable.

use guest_build::{Guest, build_guest, materialize_wit};

const GUESTS: &[Guest] = &[
    Guest { dir: "guest", artifact: "app_core_guest.wasm", watch: &[] },
    // Runs the shared call script through graphshell-endpoint's WIT carrier (capability
    // door C0, D18).
    Guest { dir: "guest-projection", artifact: "projection_guest.wasm", watch: &[] },
    // Serves the session it imports through graphshell-endpoint's relay (hosting relay P4).
    Guest { dir: "guest-relay", artifact: "relay_guest.wasm", watch: &[] },
    // Runs settings-wit's call script over the imported settings (capability door K1, D22).
    Guest {
        dir: "guest-settings",
        artifact: "settings_guest.wasm",
        watch: &[
            "../../system/settings-wit/src",
            "../../system/settings-wit/Cargo.toml",
        ],
    },
];

fn main() {
    materialize_wit();
    GUESTS.iter().for_each(build_guest);
}
