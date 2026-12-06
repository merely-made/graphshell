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
});

use std::cell::RefCell;

use chirograph::CarrierError;
use exports::mere::script::projection_session as out;
use graphshell_endpoint::relay::{Connect, GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate};
use graphshell_endpoint::wit::{self, Fault, SessionCalls, WitCarrier, WitServer};
use mere::script::projection_session as imp;

fn from_import(f: imp::Failure) -> wit::Failure {
    match f {
        imp::Failure::Revoked => wit::Failure::Revoked,
        imp::Failure::Expired => wit::Failure::Expired,
        imp::Failure::TooLarge(n) => wit::Failure::TooLarge(n),
        imp::Failure::Refused(s) => wit::Failure::Refused(s),
        imp::Failure::Malformed(s) => wit::Failure::Malformed(s),
        imp::Failure::Disconnected(s) => wit::Failure::Disconnected(s),
    }
}

fn to_export(f: wit::Failure) -> out::Failure {
    match f {
        wit::Failure::Revoked => out::Failure::Revoked,
        wit::Failure::Expired => out::Failure::Expired,
        wit::Failure::TooLarge(n) => out::Failure::TooLarge(n),
        wit::Failure::Refused(s) => out::Failure::Refused(s),
        wit::Failure::Malformed(s) => out::Failure::Malformed(s),
        wit::Failure::Disconnected(s) => out::Failure::Disconnected(s),
    }
}

fn fault(f: imp::Failure) -> Fault {
    from_import(f).into()
}

/// The imports as [`SessionCalls`].
struct Imports;

impl SessionCalls for Imports {
    type Session = imp::Session;
    fn discover(&mut self) -> Result<Vec<u8>, Fault> {
        imp::discover().map_err(fault)
    }
    fn open(&mut self, request: Vec<u8>) -> Result<(imp::Session, Vec<u8>), Fault> {
        imp::open(&request).map_err(fault)
    }
    fn snapshot(&mut self, s: &imp::Session, ask: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.snapshot(&ask).map_err(fault)
    }
    fn fetch(&mut self, s: &imp::Session, address: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.fetch(&address).map_err(fault)
    }
    fn chunk(
        &mut self,
        s: &imp::Session,
        address: Vec<u8>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, Fault> {
        s.chunk(&address, offset, length).map_err(fault)
    }
    fn resume(&mut self, s: &imp::Session, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.resume(&request).map_err(fault)
    }
    fn intent(&mut self, s: &imp::Session, call: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.intent(&call).map_err(fault)
    }
    fn query(&mut self, s: &imp::Session, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.query(&request).map_err(fault)
    }
    fn retained_pages(&mut self, s: &imp::Session, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        s.retained_pages(&request).map_err(fault)
    }
    fn suspend(&mut self, s: &imp::Session) -> Result<(), Fault> {
        s.suspend().map_err(fault)
    }
    fn take_notice(&mut self, s: &imp::Session) -> Result<Option<wit::Notice>, Fault> {
        Ok(s.take_notice().map(|n| wit::Notice {
            epoch: n.epoch,
            revision: n.revision,
        }))
    }
    fn wait_notice(&mut self, s: &imp::Session) -> Result<wit::Notice, Fault> {
        s.wait_notice()
            .map(|n| wit::Notice {
                epoch: n.epoch,
                revision: n.revision,
            })
            .map_err(fault)
    }
    fn close(&mut self, s: imp::Session) -> Result<(), Fault> {
        drop(s);
        Ok(())
    }
}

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

thread_local! {
    static SERVER: RefCell<Option<Server>> = const { RefCell::new(None) };
}

/// Run `f` on the server, made on first use.
fn with<R>(f: impl FnOnce(&mut Server) -> R) -> Result<R, out::Failure> {
    SERVER.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            let relay = Relay::discover("relay", OverImports).map_err(|error| {
                out::Failure::Disconnected(format!("the imported provider: {error}"))
            })?;
            let shared = SharedRelay::new(relay);
            let gate = GatedRelay {
                relay: shared.clone(),
                door: CountdownGate::new(CALLS_BEFORE_REVOCATION),
            };
            *slot = Some(WitServer::new(shared, gate));
        }
        Ok(f(slot.as_mut().expect("made above")))
    })
}

/// One exported session: the server's handle for it.
struct Held(Session);

impl Drop for Held {
    fn drop(&mut self) {
        let handle = Session(std::mem::take(&mut self.0.0));
        let _ = with(|s| s.drop_session(handle));
    }
}

fn notice(n: wit::Notice) -> out::Notice {
    out::Notice {
        epoch: n.epoch,
        revision: n.revision,
    }
}

impl out::GuestSession for Held {
    fn snapshot(&self, ask: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_snapshot(&self.0, ask))?.map_err(to_export)
    }
    fn fetch(&self, address: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_fetch(&self.0, address))?.map_err(to_export)
    }
    fn chunk(&self, address: Vec<u8>, offset: u64, length: u32) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_chunk(&self.0, address, offset, length))?.map_err(to_export)
    }
    fn resume(&self, request: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_resume(&self.0, request))?.map_err(to_export)
    }
    fn intent(&self, call: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_intent(&self.0, call))?.map_err(to_export)
    }
    fn query(&self, request: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_query(&self.0, request))?.map_err(to_export)
    }
    fn retained_pages(&self, request: Vec<u8>) -> Result<Vec<u8>, out::Failure> {
        with(|s| s.session_retained_pages(&self.0, request))?.map_err(to_export)
    }
    fn suspend(&self) -> Result<(), out::Failure> {
        with(|s| s.session_suspend(&self.0))?.map_err(to_export)
    }
    fn take_notice(&self) -> Option<out::Notice> {
        with(|s| s.session_take_notice(&self.0))
            .ok()
            .flatten()
            .map(notice)
    }
    fn wait_notice(&self) -> Result<out::Notice, out::Failure> {
        with(|s| s.session_wait_notice(&self.0))?
            .map(notice)
            .map_err(to_export)
    }
}

struct Component;

impl out::Guest for Component {
    type Session = Held;
    fn discover() -> Result<Vec<u8>, out::Failure> {
        with(|s| s.discover())?.map_err(to_export)
    }
    fn open(request: Vec<u8>) -> Result<(out::Session, Vec<u8>), out::Failure> {
        let (handle, opened) = with(|s| s.open(request))?.map_err(to_export)?;
        Ok((out::Session::new(Held(handle)), opened))
    }
}

export!(Component);
