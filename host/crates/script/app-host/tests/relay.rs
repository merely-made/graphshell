// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A guest that hosts a guest (hosting relay P4): the relay component
//! imports a projection session, served here by the native `WitServer`, and
//! exports it again through graphshell-endpoint's `Relay`. The call script
//! run against its export through `WitCarrier` matches the native
//! transcript.

use std::path::PathBuf;

use graphshell_endpoint::wit::bindings::{Handler, Session};
use graphshell_endpoint::wit::testkit::{CountdownGate, FixtureEndpoint, assert_outcomes, run};
use graphshell_endpoint::wit::{
    self, Calls, Fault, MAX_FRAME, SessionCalls, WitCarrier, WitServer, serve,
};
use wasmtime::component::{Component, HasSelf, Linker, Resource, ResourceAny, ResourceTable};
use wasmtime::{Engine, Store};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

/// The host's record of one opened session: the server's handle.
pub struct SessionRep(Session);

wasmtime::component::bindgen!({
    path: ["../wit"],
    world: "mere:script/projection-relay",
    with: { "mere:script/projection-session.session": SessionRep },
});

use exports::mere::script::projection_session as out;
use mere::script::projection_session as ps;

/// The provider the relay imports. It never revokes: the relay's own door
/// does, after the script's allowance.
type Server = WitServer<FixtureEndpoint, CountdownGate>;

fn server() -> Server {
    WitServer::new(FixtureEndpoint::default(), CountdownGate::new(usize::MAX))
}

fn relay_component() -> PathBuf {
    if let Some(path) = std::env::var_os("APP_HOST_RELAY_GUEST_WASM") {
        return PathBuf::from(path);
    }
    let path = PathBuf::from("guest-relay/target/wasm32-wasip2/release/relay_guest.wasm");
    assert!(
        path.exists(),
        "relay component missing at {}. Build it with:\n  \
         cd crates/script/app-host/guest-relay && cargo build --target wasm32-wasip2 --release",
        path.display()
    );
    path
}

fn wire(f: wit::Failure) -> ps::Failure {
    match f {
        wit::Failure::Revoked => ps::Failure::Revoked,
        wit::Failure::Expired => ps::Failure::Expired,
        wit::Failure::TooLarge(n) => ps::Failure::TooLarge(n),
        wit::Failure::Refused(s) => ps::Failure::Refused(s),
        wit::Failure::Malformed(s) => ps::Failure::Malformed(s),
        wit::Failure::Disconnected(s) => ps::Failure::Disconnected(s),
    }
}

fn notice(n: wit::Notice) -> ps::Notice {
    ps::Notice {
        epoch: n.epoch,
        revision: n.revision,
    }
}

struct Host {
    wasi: WasiCtx,
    table: ResourceTable,
    server: Server,
}

impl WasiView for Host {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl Host {
    fn session(&self, s: &Resource<SessionRep>) -> Session {
        self.table
            .get(s)
            .map(|r| r.0.clone())
            .unwrap_or(Session(Vec::new()))
    }
}

impl ps::Host for Host {
    fn discover(&mut self) -> Result<Vec<u8>, ps::Failure> {
        self.server.discover().map_err(wire)
    }
    fn open(&mut self, request: Vec<u8>) -> Result<(Resource<SessionRep>, Vec<u8>), ps::Failure> {
        let (session, opened) = self.server.open(request).map_err(wire)?;
        let res = self
            .table
            .push(SessionRep(session))
            .map_err(|e| ps::Failure::Refused(e.to_string()))?;
        Ok((res, opened))
    }
}

impl ps::HostSession for Host {
    fn snapshot(&mut self, s: Resource<SessionRep>, ask: Vec<u8>) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server.session_snapshot(&s, ask).map_err(wire)
    }
    fn fetch(&mut self, s: Resource<SessionRep>, address: Vec<u8>) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server.session_fetch(&s, address).map_err(wire)
    }
    fn chunk(
        &mut self,
        s: Resource<SessionRep>,
        address: Vec<u8>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server
            .session_chunk(&s, address, offset, length)
            .map_err(wire)
    }
    fn resume(
        &mut self,
        s: Resource<SessionRep>,
        request: Vec<u8>,
    ) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server.session_resume(&s, request).map_err(wire)
    }
    fn intent(&mut self, s: Resource<SessionRep>, call: Vec<u8>) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server.session_intent(&s, call).map_err(wire)
    }
    fn query(&mut self, s: Resource<SessionRep>, request: Vec<u8>) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server.session_query(&s, request).map_err(wire)
    }
    fn retained_pages(
        &mut self,
        s: Resource<SessionRep>,
        request: Vec<u8>,
    ) -> Result<Vec<u8>, ps::Failure> {
        let s = self.session(&s);
        self.server
            .session_retained_pages(&s, request)
            .map_err(wire)
    }
    fn suspend(&mut self, s: Resource<SessionRep>) -> Result<(), ps::Failure> {
        let s = self.session(&s);
        self.server.session_suspend(&s).map_err(wire)
    }
    fn take_notice(&mut self, s: Resource<SessionRep>) -> Option<ps::Notice> {
        let s = self.session(&s);
        self.server.session_take_notice(&s).map(notice)
    }
    fn wait_notice(&mut self, s: Resource<SessionRep>) -> Result<ps::Notice, ps::Failure> {
        let s = self.session(&s);
        self.server
            .session_wait_notice(&s)
            .map(notice)
            .map_err(wire)
    }
    fn drop(&mut self, s: Resource<SessionRep>) -> wasmtime::Result<()> {
        let rep = self.table.delete(s)?;
        self.server.drop_session(rep.0);
        Ok(())
    }
}

fn load() -> (Store<Host>, ProjectionRelay) {
    let engine = Engine::new(&app_host::engine_config()).unwrap();
    let component = Component::from_file(&engine, relay_component()).expect("relay loads");
    let mut linker = Linker::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker).unwrap();
    ps::add_to_linker::<Host, HasSelf<Host>>(&mut linker, |h| h).unwrap();
    let mut store = Store::new(
        &engine,
        Host {
            wasi: WasiCtxBuilder::new().build(),
            table: ResourceTable::new(),
            server: server(),
        },
    );
    let bindings = ProjectionRelay::instantiate(&mut store, &component, &linker).unwrap();
    (store, bindings)
}

fn from_export(f: out::Failure) -> wit::Failure {
    match f {
        out::Failure::Revoked => wit::Failure::Revoked,
        out::Failure::Expired => wit::Failure::Expired,
        out::Failure::TooLarge(n) => wit::Failure::TooLarge(n),
        out::Failure::Refused(s) => wit::Failure::Refused(s),
        out::Failure::Malformed(s) => wit::Failure::Malformed(s),
        out::Failure::Disconnected(s) => wit::Failure::Disconnected(s),
    }
}

/// A trap is the component gone: the session cannot go on.
fn trapped(error: wasmtime::Error) -> Fault {
    Fault::Disconnected(format!("the relay component trapped: {error}"))
}

fn called<T>(answer: wasmtime::Result<Result<T, out::Failure>>) -> Result<T, Fault> {
    answer.map_err(trapped)?.map_err(|f| from_export(f).into())
}

/// The relay component's export as [`SessionCalls`], so a native
/// `WitCarrier` hosts it like any provider.
struct Exports {
    store: Store<Host>,
    relay: ProjectionRelay,
}

impl SessionCalls for Exports {
    type Session = ResourceAny;
    fn discover(&mut self) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session();
        called(calls.call_discover(&mut self.store))
    }
    fn open(&mut self, request: Vec<u8>) -> Result<(ResourceAny, Vec<u8>), Fault> {
        let calls = self.relay.mere_script_projection_session();
        called(calls.call_open(&mut self.store, &request))
    }
    fn snapshot(&mut self, s: &ResourceAny, ask: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_snapshot(&mut self.store, *s, &ask))
    }
    fn fetch(&mut self, s: &ResourceAny, address: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_fetch(&mut self.store, *s, &address))
    }
    fn chunk(
        &mut self,
        s: &ResourceAny,
        address: Vec<u8>,
        offset: u64,
        length: u32,
    ) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_chunk(&mut self.store, *s, &address, offset, length))
    }
    fn resume(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_resume(&mut self.store, *s, &request))
    }
    fn intent(&mut self, s: &ResourceAny, call: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_intent(&mut self.store, *s, &call))
    }
    fn query(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_query(&mut self.store, *s, &request))
    }
    fn retained_pages(&mut self, s: &ResourceAny, request: Vec<u8>) -> Result<Vec<u8>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_retained_pages(&mut self.store, *s, &request))
    }
    fn suspend(&mut self, s: &ResourceAny) -> Result<(), Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_suspend(&mut self.store, *s))
    }
    fn take_notice(&mut self, s: &ResourceAny) -> Result<Option<wit::Notice>, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        let n = calls
            .call_take_notice(&mut self.store, *s)
            .map_err(trapped)?;
        Ok(n.map(|n| wit::Notice {
            epoch: n.epoch,
            revision: n.revision,
        }))
    }
    fn wait_notice(&mut self, s: &ResourceAny) -> Result<wit::Notice, Fault> {
        let calls = self.relay.mere_script_projection_session().session();
        called(calls.call_wait_notice(&mut self.store, *s)).map(|n| wit::Notice {
            epoch: n.epoch,
            revision: n.revision,
        })
    }
    fn close(&mut self, s: ResourceAny) -> Result<(), Fault> {
        s.resource_drop(&mut self.store).map_err(trapped)
    }
}

#[test]
fn a_guest_hosting_a_guest_matches_the_native_transcript() {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    let native = std::thread::spawn(move || {
        let mut s = WitServer::new(
            FixtureEndpoint::default(),
            CountdownGate::new(graphshell_endpoint::wit::testkit::CALLS_BEFORE_REVOCATION),
        );
        serve(&mut s, end).unwrap();
    });
    let reference = run(&mut WitCarrier::new(Calls::new(client)));
    native.join().unwrap();
    assert_outcomes(&reference);

    let (store, relay) = load();
    let mut carrier = WitCarrier::new(Exports { store, relay });
    let transcript = run(&mut carrier);
    assert_eq!(transcript, reference);
}
