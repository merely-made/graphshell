//! Run the transfer on an actual Relay leg. Neither hop constructs a new
//! envelope. Only the two ends see (and verify) the projection payload.
use crate::{
    door::Socket,
    large::Probe,
    wire::{Client, Mux},
};
use chirograph::{
    CapabilityProfile, Carrier, CarrierError, CarrierNotice, CarrierRequestBody as Request,
    CarrierResponseBody as Response, PresentationCapability, ProjectionSession, ProtocolVersion,
    SessionOpen,
};
use graphshell_endpoint::{
    ProjectionCatalog,
    relay::{Connect, HostSession, Relay},
    wit::{Calls, WitCarrier, testkit::FixtureEndpoint},
};
use std::{
    io,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    task::spawn_blocking,
};

// Separate resource lifetimes. Closing a stream is not closing its session.
struct Leg {
    control: WitCarrier<Calls<Client>>,
    streams: Mux,
}
impl Carrier for Leg {
    fn request(&mut self, request: Request) -> Result<Response, CarrierError> {
        self.control.request(request)
    }
    fn take_notice(&mut self) -> Option<CarrierNotice> {
        self.control.take_notice()
    }
    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
        self.control.wait_for_notice()
    }
    fn shutdown(&mut self) -> Result<(), CarrierError> {
        self.control.shutdown()
    }
}

struct Connector(Option<Mux>, ProjectionSession);
impl Connect for Connector {
    type Carrier = Leg;
    fn connect(
        &mut self,
        mount: Option<&str>,
        host: Option<&HostSession>,
    ) -> Result<Leg, CarrierError> {
        assert!(mount.is_none());
        assert_eq!(host.unwrap().session, self.1);
        let streams = self.0.take().unwrap();
        Ok(Leg {
            control: WitCarrier::new(Calls::new(Client::Mux(streams.clone()))),
            streams,
        })
    }
}

pub fn public() -> ProjectionSession {
    ProjectionSession("p6:public".into())
}

pub struct Bridge(Mutex<Relay<Connector>>, ProjectionSession);
impl Bridge {
    pub fn session(&self) -> ProjectionSession {
        self.1.clone()
    }

    pub async fn open(streams: Mux, session: ProjectionSession) -> Arc<Self> {
        spawn_blocking(move || {
            let mut relay = Relay::new(
                "transfer",
                FixtureEndpoint::default().describe(),
                Connector(Some(streams), session.clone()),
            );
            let opened = relay
                .open_as(
                    session.clone(),
                    None,
                    SessionOpen {
                        version: ProtocolVersion::V1_4,
                        capabilities: CapabilityProfile::new([
                            PresentationCapability::PortableCard,
                        ]),
                    },
                )
                .unwrap();
            assert_eq!(opened.version, ProtocolVersion::V1_4);
            assert_eq!(opened.descriptor.projections[0].request.session, session);
            let bridge = Arc::new(Self(Mutex::new(relay), session));
            assert!(
                bridge
                    .begin(&ProjectionSession("unregistered".into()))
                    .is_err()
            );
            bridge
        })
        .await
        .unwrap()
    }

    fn begin(&self, session: &ProjectionSession) -> io::Result<Mux> {
        self.0
            .lock()
            .unwrap()
            .begin_transfer(session, |leg, inner| {
                assert_ne!(inner, session);
                Ok(leg.streams.clone())
            })
            .map_err(io::Error::other)
    }

    pub async fn close(self: Arc<Self>) {
        spawn_blocking(move || {
            {
                let mut relay = self.0.lock().unwrap();
                relay.close(&self.1);
                assert_eq!(relay.open_sessions(), 0);
            }
            assert!(self.begin(&self.1).is_err());
        })
        .await
        .unwrap();
    }
}

pub enum Delivery {
    Direct(Arc<Probe>),
    Forward(Arc<Bridge>),
}
impl Delivery {
    pub async fn send(&self, request: &[u8], socket: &mut Socket) -> io::Result<()> {
        match self {
            Self::Direct(probe) => probe.send(request, socket).await,
            Self::Forward(bridge) => {
                let mut inner = bridge.begin(&bridge.1)?.stream().await?;
                inner.write_all(request).await?;
                inner.flush().await?;
                let mut buf = [0; 16 * 1024];
                // Bound framed traffic as well as the receiving value budget.
                let mut left = 256 * 1024 * 1024 + 1024 * 1024;
                loop {
                    let n = inner.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    if n > left {
                        return Err(io::Error::other("relay budget"));
                    }
                    left -= n;
                    socket.write_all(&buf[..n]).await?;
                }
                socket.flush().await
            },
        }
    }
}
