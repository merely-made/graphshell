// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection-session test guest: the shared call script through the
//! WIT carrier, over this component's imports.

wit_bindgen::generate!({
    path: ["../../wit", "wit"],
    world: "mere:projection-test/projection-consumer",
    // The imported interface lives in another package, mere:script.
    generate_all,
    // The conversions cover every value, also those this world never names.
    generate_unused_types: true,
});

use graphshell_endpoint::wit::{WitCarrier, testkit};
use mere::script::projection_session as ps;

graphshell_endpoint::cross_session_values!(mere::script);
graphshell_endpoint::import_session!(Imports, mere::script);

struct Component;

impl Guest for Component {
    async fn run() -> Vec<(String, String)> {
        testkit::run(&mut WitCarrier::new(Imports))
    }
    fn echo_failure(value: ps::Failure) -> ps::Failure {
        value
    }
    fn echo_notice(value: Option<ps::Notice>) -> Option<ps::Notice> {
        value
    }
}

export!(Component);
