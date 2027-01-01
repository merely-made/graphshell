use std::collections::BTreeMap;

use chirograph::{
    Carrier, CarrierError, CarrierFailure, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, ProjectionSession, ProtocolVersion, SessionOpen, SessionOpened,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayError(pub CarrierError, bool);

impl RelayError {
    pub fn carrier_error(&self) -> &CarrierError {
        &self.0
    }

    pub fn failure(&self) -> CarrierFailure {
        CarrierFailure::of(&self.0, self.1)
    }

    fn unheld(outer: &ProjectionSession) -> Self {
        Self(
            CarrierError::Refused(format!("this relay holds no session {}", outer.0)),
            false,
        )
    }
}

impl From<CarrierError> for RelayError {
    fn from(error: CarrierError) -> Self {
        Self(error, true)
    }
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.message())
    }
}

impl std::error::Error for RelayError {}

#[derive(Clone, Debug, PartialEq)]
pub struct HostSession {
    pub session: ProjectionSession,
    pub open: SessionOpen,
}

pub trait Connect {
    type Carrier: Carrier;

    fn connect(
        &mut self,
        mount: Option<&str>,
        host: Option<&HostSession>,
    ) -> Result<Self::Carrier, CarrierError>;
}

impl<F, C> Connect for F
where
    F: FnMut(Option<&str>, Option<&HostSession>) -> Result<C, CarrierError>,
    C: Carrier,
{
    type Carrier = C;

    fn connect(
        &mut self,
        mount: Option<&str>,
        host: Option<&HostSession>,
    ) -> Result<C, CarrierError> {
        self(mount, host)
    }
}

struct Leg<C> {
    version: ProtocolVersion,
    carrier: C,
    inner: ProjectionSession,
    ended: Option<CarrierError>,
}

pub struct Relay<K: Connect> {
    connect: K,
    descriptor: EndpointDescriptor,
    mounts: BTreeMap<String, EndpointDescriptor>,
    prefix: String,
    next: u64,
    legs: BTreeMap<ProjectionSession, Leg<K::Carrier>>,
}

impl<K: Connect> Relay<K> {
    pub fn new(prefix: impl Into<String>, descriptor: EndpointDescriptor, connect: K) -> Self {
        Self {
            connect,
            descriptor,
            mounts: BTreeMap::new(),
            prefix: prefix.into(),
            next: 1,
            legs: BTreeMap::new(),
        }
    }

    pub fn discover(prefix: impl Into<String>, mut connect: K) -> Result<Self, RelayError> {
        let descriptor = offered(&mut connect, None)?;
        Ok(Self::new(prefix, descriptor, connect))
    }

    pub fn mount(&mut self, route: impl Into<String>) -> Result<(), RelayError> {
        let route = route.into();
        let descriptor = offered(&mut self.connect, Some(&route))?;
        self.mounts.insert(route, descriptor);
        Ok(())
    }

    pub fn unmount(&mut self, route: &str) {
        self.mounts.remove(route);
    }

    pub fn open(
        &mut self,
        open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), RelayError> {
        let outer = ProjectionSession(format!("{}:{}", self.prefix, self.next));
        let opened = self.open_as(outer.clone(), None, open)?;
        self.next += 1;
        Ok((outer, opened))
    }

    pub fn open_as(
        &mut self,
        outer: ProjectionSession,
        mount: Option<&str>,
        open: SessionOpen,
    ) -> Result<SessionOpened, RelayError> {
        if self.legs.contains_key(&outer) {
            return Err(RelayError(
                CarrierError::Refused(format!("this relay already holds session {}", outer.0)),
                false,
            ));
        }
        if let Some(route) = mount.filter(|route| !self.mounts.contains_key(*route)) {
            return Err(RelayError(
                CarrierError::Refused(format!("nothing is mounted at {route}")),
                false,
            ));
        }
        let open = SessionOpen {
            version: open
                .version
                .common(ProtocolVersion::V1_4)
                .ok_or_else(|| CarrierError::Refused("incompatible projection protocol".into()))?,
            ..open
        };
        let host = HostSession {
            session: outer.clone(),
            open: open.clone(),
        };
        let mut carrier = self.connect.connect(mount, Some(&host))?;
        let mut opened = match carrier.request(CarrierRequestBody::Open(Box::new(open)))? {
            CarrierResponseBody::Opened(opened) => *opened,
            other => return Err(mismatch("open", &other).into()),
        };
        if let Err(e) = opened.negotiate(host.open.version) {
            let _ = carrier.request(CarrierRequestBody::Close);
            return Err(CarrierError::Refused(e).into());
        }
        let inner = opened
            .descriptor
            .projections
            .first()
            .map(|offer| offer.request.session.clone())
            .ok_or_else(|| {
                CarrierError::Disconnected("the guest opened a session with no projection".into())
            })?;
        for offer in &mut opened.descriptor.projections {
            if offer.request.session == inner {
                offer.request.session = outer.clone();
            }
        }
        self.legs.insert(
            outer.clone(),
            Leg {
                version: opened.version,
                carrier,
                inner,
                ended: None,
            },
        );
        Ok(opened)
    }

    pub fn close(&mut self, outer: &ProjectionSession) {
        if let Some(mut leg) = self.legs.remove(outer) {
            if leg.ended.is_none() {
                let _ = leg.carrier.request(CarrierRequestBody::Close);
            }
            let _ = leg.carrier.shutdown();
        }
    }

    pub fn suspend(&mut self, outer: &ProjectionSession) -> Result<(), RelayError> {
        match self.call(outer, |_| CarrierRequestBody::Suspend)? {
            CarrierResponseBody::Suspended => Ok(()),
            other => Err(self.fault(outer, "suspend", &other)),
        }
    }

    pub fn status(&self, outer: &ProjectionSession) -> Result<(), RelayError> {
        match self.legs.get(outer) {
            None => Err(RelayError::unheld(outer)),
            Some(Leg {
                ended: Some(ended), ..
            }) => Err(ended.clone().into()),
            Some(_) => Ok(()),
        }
    }

    /// A qualification-only operation on a live leg. The sealed payload
    /// cannot pass through snapshot(), which deliberately rewrites the
    /// session on an already decoded value. Never expose the private handle
    /// or transport to the outer caller.
    ///
    /// # Errors
    /// Returns the leg's status error, an unheld session, or the
    /// carrier error from starting the transfer.
    #[cfg(feature = "wit-testkit")]
    pub fn begin_transfer<R>(
        &mut self,
        outer: &ProjectionSession,
        start: impl FnOnce(&mut K::Carrier, &ProjectionSession) -> Result<R, CarrierError>,
    ) -> Result<R, RelayError> {
        self.status(outer)?;
        let leg = self
            .legs
            .get_mut(outer)
            .ok_or_else(|| RelayError::unheld(outer))?;
        start(&mut leg.carrier, &leg.inner).map_err(Into::into)
    }

    pub fn open_sessions(&self) -> usize {
        self.legs.len()
    }

    fn call(
        &mut self,
        outer: &ProjectionSession,
        body: impl FnOnce(ProjectionSession) -> CarrierRequestBody,
    ) -> Result<CarrierResponseBody, RelayError> {
        let leg = self
            .legs
            .get_mut(outer)
            .ok_or_else(|| RelayError::unheld(outer))?;
        if let Some(ended) = &leg.ended {
            return Err(ended.clone().into());
        }
        let request = body(leg.inner.clone());
        if matches!(&request,CarrierRequestBody::Snapshot(r) if r.version!=leg.version) {
            return Err(CarrierError::Refused("snapshot outside relay agreement".into()).into());
        }
        match leg.carrier.request(request) {
            Ok(answer) => {
                let valid = match &answer {
                    CarrierResponseBody::Snapshot(s) => {
                        s.version == leg.version && s.session == leg.inner
                    },
                    CarrierResponseBody::Resume(r) => r.agrees(leg.version, &leg.inner),
                    _ => true,
                };
                if !valid {
                    return Err(
                        CarrierError::Refused("reply outside relay agreement".into()).into(),
                    );
                }
                Ok(answer)
            },
            Err(error) => {
                if !matches!(error, CarrierError::Refused(_)) {
                    leg.ended = Some(error.clone());
                }
                Err(error.into())
            },
        }
    }

    fn fault(
        &mut self,
        outer: &ProjectionSession,
        verb: &str,
        answer: &CarrierResponseBody,
    ) -> RelayError {
        let error = mismatch(verb, answer);
        if let Some(leg) = self.legs.get_mut(outer) {
            leg.ended = Some(error.clone());
        }
        error.into()
    }
}

fn offered<K: Connect>(
    connect: &mut K,
    mount: Option<&str>,
) -> Result<EndpointDescriptor, RelayError> {
    let mut carrier = connect.connect(mount, None)?;
    let descriptor = match carrier.request(CarrierRequestBody::Discover)? {
        CarrierResponseBody::Descriptor(descriptor) => descriptor,
        other => return Err(mismatch("discover", &other).into()),
    };
    let _ = carrier.shutdown();
    Ok(descriptor)
}

fn mismatch(verb: &str, answer: &CarrierResponseBody) -> CarrierError {
    CarrierError::Disconnected(format!(
        "the guest answered {verb} with {}",
        answer_name(answer)
    ))
}

fn answer_name(answer: &CarrierResponseBody) -> &'static str {
    match answer {
        CarrierResponseBody::Descriptor(_) => "a descriptor",
        CarrierResponseBody::Snapshot(_) => "a snapshot",
        CarrierResponseBody::Resource(_) => "a resource",
        CarrierResponseBody::ResourceChunk(_) => "a resource chunk",
        CarrierResponseBody::Resume(_) => "a resume reply",
        CarrierResponseBody::Intent(_) => "an intent result",
        CarrierResponseBody::Opened(_) => "an opened session",
        CarrierResponseBody::Closed => "a close",
        CarrierResponseBody::Suspended => "a suspend",
        CarrierResponseBody::RetainedPages(_) => "retained pages",
        CarrierResponseBody::Query(_) => "a query page",
        CarrierResponseBody::QueryV3(_) => "a query fragment",
    }
}

#[path = "relay_serve.rs"]
mod serve;
#[path = "relay_shared.rs"]
mod shared;
#[cfg(feature = "wit")]
pub use shared::GatedRelay;
pub use shared::SharedRelay;

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
