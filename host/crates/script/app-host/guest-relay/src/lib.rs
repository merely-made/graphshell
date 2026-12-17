// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection-relay test guest (hosting relay P4): a guest that hosts
//! guests. It serves its export with the same `WitServer` a native channel
//! uses, over a `Relay` whose guest carriers run on this component's imports,
//! and mounts every route its imports mount (wasm components W5).

wit_bindgen::generate!({
    path: ["../../wit"],
    world: "mere:script/projection-relay",
    // The conversions cover every value, also those this world never names.
    generate_unused_types: true,
});

use chirograph::{CarrierError, ProjectionSession, SessionOpen, SessionOpened};
use graphshell_endpoint::relay::{Connect, GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate};
use graphshell_endpoint::wit::{Failure, SessionCalls, SessionGate, WitCarrier, WitServer};

graphshell_endpoint::cross_session_values!(mere::script);
graphshell_endpoint::import_session!(Imports, mere::script);

/// Each guest session gets its own carrier over the one set of imports.
struct OverImports;

impl Connect for OverImports {
    type Carrier = WitCarrier<Imports>;
    fn connect(
        &mut self,
        mount: Option<&str>,
        _host: Option<&HostSession>,
    ) -> Result<Self::Carrier, CarrierError> {
        Ok(WitCarrier::to_mount(Imports, mount.map(Into::into)))
    }
}

/// The relay's own door: the fixture gate, revoking after the call script's
/// allowance as the native server's gate does, so the two transcripts match.
/// Sessions on a mount do not count against it. One on the mount `trap` is
/// admitted, and its next call traps.
struct Door {
    own: CountdownGate,
    mounted: Vec<(ProjectionSession, String)>,
}

impl SessionGate for Door {
    fn open(&mut self, open: SessionOpen) -> Result<(ProjectionSession, SessionOpened), Failure> {
        self.own.open(open)
    }
    fn open_mount(
        &mut self,
        mount: &str,
        open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), Failure> {
        let opened = self.own.open(open)?;
        self.mounted.push((opened.0.clone(), mount.into()));
        Ok(opened)
    }
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure> {
        match self.mounted.iter().find(|(id, _)| id == session) {
            None => self.own.recheck(session),
            Some((_, mount)) => {
                assert!(mount != "trap", "the fixture's trap");
                Ok(())
            },
        }
    }
    fn wake_on_lapse(&mut self, session: &ProjectionSession, waker: &std::task::Waker) -> bool {
        self.own.wake_on_lapse(session, waker)
    }
}

type Server = WitServer<SharedRelay<OverImports>, GatedRelay<OverImports, Door>>;

fn server() -> Result<Server, Failure> {
    let mut relay = Relay::discover("relay", OverImports)
        .map_err(|error| Failure::Disconnected(format!("the imported provider: {error}")))?;
    for route in Imports.mounts()? {
        // A guest that does not answer is not offered; the others are.
        let _ = relay.mount(route);
    }
    let shared = SharedRelay::new(relay);
    let gate = GatedRelay {
        relay: shared.clone(),
        door: Door {
            own: CountdownGate::new(CALLS_BEFORE_REVOCATION),
            mounted: Vec::new(),
        },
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
