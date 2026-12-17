// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection-relay test guest (hosting relay P4): a guest that hosts a
//! guest. It serves its export with the same `WitServer` a native channel
//! uses, over a `Relay` whose guest carriers run on this component's imports.

wit_bindgen::generate!({
    path: ["../../wit"],
    world: "mere:script/projection-relay",
    // The conversions cover every value, also those this world never names.
    generate_unused_types: true,
});

use chirograph::CarrierError;
use graphshell_endpoint::relay::{Connect, GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate};
use graphshell_endpoint::wit::{Failure, WitCarrier, WitServer};

graphshell_endpoint::cross_session_values!(mere::script);
graphshell_endpoint::import_session!(Imports, mere::script);

/// Each guest session gets its own carrier over the one set of imports.
struct OverImports;

impl Connect for OverImports {
    type Carrier = WitCarrier<Imports>;
    fn connect(&mut self, _host: Option<&HostSession>) -> Result<Self::Carrier, CarrierError> {
        Ok(WitCarrier::new(Imports))
    }
}

/// The relay's own door: the fixture gate, revoking after the call script's
/// allowance as the native server's gate does, so the two transcripts match.
type Door = CountdownGate;
type Server = WitServer<SharedRelay<OverImports>, GatedRelay<OverImports, Door>>;

fn server() -> Result<Server, Failure> {
    let relay = Relay::discover("relay", OverImports)
        .map_err(|error| Failure::Disconnected(format!("the imported provider: {error}")))?;
    let shared = SharedRelay::new(relay);
    let gate = GatedRelay {
        relay: shared.clone(),
        door: CountdownGate::new(CALLS_BEFORE_REVOCATION),
    };
    Ok(WitServer::new(shared, gate))
}

struct Component;

graphshell_endpoint::export_session!(
    Component,
    exports::mere::script::projection_session,
    Server,
    server
);

export!(Component);
