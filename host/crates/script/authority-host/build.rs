// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Places the `mere:script` WIT and builds the fixture guest the tests load.

use guest_build::{Guest, build_guest, materialize_wit};

fn main() {
    materialize_wit();
    build_guest(&Guest { dir: "guest", artifact: "authority_fixture_guest.wasm", watch: &[] });
}
