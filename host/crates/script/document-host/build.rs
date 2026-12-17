// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Builds the two guest components the integration tests load. The tests name them by a path
//! from the package root, overridable by `DOC_HOST_GUEST_WASM` and `DOC_HOST_BOMB_WASM`.

use guest_build::{Guest, build_guest, materialize_wit};

const GUESTS: &[Guest] = &[
    Guest { dir: "guest", artifact: "document_core_guest.wasm", watch: &[] },
    Guest { dir: "guest-bomb", artifact: "document_core_guest_bomb.wasm", watch: &[] },
];

fn main() {
    materialize_wit();
    GUESTS.iter().for_each(build_guest);
}
