wit_bindgen::generate!({
    path: ["../../wit"],
    world: "mere:script/projection-relay",
    generate_unused_types: true,
});

use chirograph::{CarrierError, ProjectionSession, SessionOpen, SessionOpened};
use graphshell_endpoint::relay::{Connect, GatedRelay, HostSession, Relay, SharedRelay};
use graphshell_endpoint::wit::testkit::{CALLS_BEFORE_REVOCATION, CountdownGate};
use graphshell_endpoint::wit::{Failure, SessionCalls, SessionGate, WitCarrier, WitServer};

graphshell_endpoint::cross_session_values!(mere::script);
graphshell_endpoint::import_session!(Imports, mere::script);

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
