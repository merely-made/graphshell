use graphshell_endpoint::wit::WitServer;
use graphshell_endpoint::wit::bindings::Session;
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, Store};

pub struct SessionRep(Session);

wasmtime::component::bindgen!({
    path: [
        "../../../../crates/graphshell-endpoint/wit",
        "../../../crates/script/app-host/guest-projection/wit",
    ],
    world: "mere:projection-test/projection-consumer",
    imports: { default: async },
    with: { "mere:script/projection-session.session": SessionRep },
});

use mere::script::{projection_session as ps, projections, scenes, scores};

graphshell_endpoint::cross_session_values!(mere::script);
type Service = Box<Server>;

#[path = "../../../crates/script/app-host/src/projection/imports.rs"]
mod imports;
use imports::Imports;

pub type Server = WitServer<FixtureEndpoint, CountdownGate>;

pub fn server() -> Server {
    WitServer::new(
        FixtureEndpoint::default(),
        CountdownGate::new(CALLS_BEFORE_REVOCATION),
    )
}

pub struct Projection {
    pub transcript: Vec<(String, String)>,
    pub closed_sessions: usize,
    pub open_sessions: usize,
    pub stderr: String,
    pub wasi_calls: std::collections::BTreeMap<&'static str, u32>,
}

pub struct Started {
    store: Store<Imports>,
    guest: ProjectionConsumer,
    output: crate::stubs::StubOutput,
}

pub fn start(engine: &Engine, component: &Component) -> wasmtime::Result<Started> {
    let mut linker = Linker::new(engine);
    let output = crate::stubs::add_wasi_stubs(&mut linker)?;
    ps::add_to_linker::<Imports, HasSelf<Imports>>(&mut linker, |h| h)?;
    let mut store = Store::new(engine, Imports::new(Box::new(server())));
    let guest = crate::config::drive(ProjectionConsumer::instantiate_async(
        &mut store, component, &linker,
    ))?;
    Ok(Started {
        store,
        guest,
        output,
    })
}

impl Started {
    pub fn run(mut self) -> wasmtime::Result<Projection> {
        let transcript = crate::config::drive(
            self.store
                .run_concurrent(async |accessor| self.guest.call_run(accessor).await),
        )??;
        let server = self.store.data().service.as_ref().expect("fixture server");
        Ok(Projection {
            transcript,
            closed_sessions: server.gate.closed.len(),
            open_sessions: server.open_sessions(),
            stderr: self.output.stderr(),
            wasi_calls: self.output.calls(),
        })
    }
}
