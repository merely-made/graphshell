// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A host that re-offers what it mounts: the relay half of recursive hosting
//! (hosting contract, R2).
//!
//! [`Relay`] answers its own hosts as an endpoint and holds one session on its
//! guest for each session it has opened for them. Session ids are minted by
//! whoever serves, so the relay mints its own and maps them both ways: an
//! outer id in every request becomes the guest's id, and the guest's id in
//! every answer and notice becomes the outer one. Each outer session gets its
//! own carrier to the guest, opened with the outer host's `SessionOpen`, so the
//! guest renders for the host's capabilities rather than the relay's.
//!
//! The relay's error is [`RelayError`], a typed [`CarrierError`] that displays
//! as the guest's message alone. A disconnection or lapse ends that outer
//! session and is repeated for every later call on it. Served again, the
//! kind crosses the wire in [`CarrierFailure`], marked as from beyond
//! (hosting relay plan, P2).

use std::collections::BTreeMap;

use chirograph::{
    Carrier, CarrierError, CarrierFailure, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, ProjectionSession, ProtocolVersion, SessionOpen, SessionOpened,
};

/// A relayed failure, kept typed.
///
/// Displays as the relayed message alone. [`CarrierError`]'s own display
/// prefixes its kind, and a relay that passed that on would add one prefix
/// per level of nesting. The second field says the failure came from the
/// guest's side; the relay's own refusal of a session it does not hold is
/// the one failure that did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayError(pub CarrierError, bool);

impl RelayError {
    /// The carrier's error, kind included.
    pub fn carrier_error(&self) -> &CarrierError {
        &self.0
    }

    /// The failure as a server reports it to the relay's host.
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

/// The outer session a guest carrier is being opened for.
///
/// What the relay knows of its host: the outer session's id and what the
/// host asked for. The host's subject and application, which R3 attenuates,
/// are known to the door in front of it (`GatedRelay`) and not yet passed
/// here (hosting relay plan, P6).
#[derive(Clone, Debug, PartialEq)]
pub struct HostSession {
    pub session: ProjectionSession,
    pub open: SessionOpen,
}

/// How a relay reaches its guests: one new carrier per outer session.
pub trait Connect {
    type Carrier: Carrier;

    /// A fresh carrier to the guest at `mount`, or to the relay's own guest when it
    /// names none, admitted and not yet opened. `host` is `None` when the relay only
    /// asks the guest what it offers.
    ///
    /// # Errors
    ///
    /// The carrier's error when the guest cannot be reached or admitted.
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

/// The older of two protocol versions. A relay decodes and re-encodes every
/// message, so it speaks no newer version than its own build.
fn older(a: ProtocolVersion, b: ProtocolVersion) -> ProtocolVersion {
    if (a.major, a.minor) <= (b.major, b.minor) {
        a
    } else {
        b
    }
}

/// One outer session and the guest session behind it.
struct Leg<C> {
    carrier: C,
    inner: ProjectionSession,
    /// Set once the guest session is gone; every later call repeats it.
    ended: Option<CarrierError>,
}

/// An endpoint whose sessions are sessions on a guest, or on one of several it
/// mounts by route. A guest that ends takes only its own sessions with it.
pub struct Relay<K: Connect> {
    connect: K,
    descriptor: EndpointDescriptor,
    mounts: BTreeMap<String, EndpointDescriptor>,
    prefix: String,
    next: u64,
    legs: BTreeMap<ProjectionSession, Leg<K::Carrier>>,
}

impl<K: Connect> Relay<K> {
    /// A relay that offers `descriptor` before any session is open, and mints
    /// outer session ids as `<prefix>:<n>`.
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

    /// A relay that offers what the guest answers to discovery.
    ///
    /// # Errors
    ///
    /// The carrier's error, or a disconnection if the guest answers discovery
    /// with anything but a descriptor.
    pub fn discover(prefix: impl Into<String>, mut connect: K) -> Result<Self, RelayError> {
        let descriptor = offered(&mut connect, None)?;
        Ok(Self::new(prefix, descriptor, connect))
    }

    /// Re-offer the guest `connect` reaches at `route`, after asking what it offers.
    /// Mounting a route again asks again.
    ///
    /// # Errors
    ///
    /// As [`Relay::discover`]. The mounts already there stay as they were.
    pub fn mount(&mut self, route: impl Into<String>) -> Result<(), RelayError> {
        let route = route.into();
        let descriptor = offered(&mut self.connect, Some(&route))?;
        self.mounts.insert(route, descriptor);
        Ok(())
    }

    /// Stop offering the guest at `route`. Sessions already open on it go on.
    pub fn unmount(&mut self, route: &str) {
        self.mounts.remove(route);
    }

    /// Open a guest session for an outer one, passing the outer host's
    /// capabilities on unchanged and its version no newer than the relay's.
    ///
    /// The guest's session id is read from its first offer, as every host
    /// reads it today.
    ///
    /// # Errors
    ///
    /// The guest's refusal, or a disconnection if it cannot be reached,
    /// answers with anything but an opened session, or offers no projection.
    pub fn open(
        &mut self,
        open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), RelayError> {
        let outer = ProjectionSession(format!("{}:{}", self.prefix, self.next));
        let opened = self.open_as(outer.clone(), None, open)?;
        self.next += 1;
        Ok((outer, opened))
    }

    /// [`Relay::open`] on the guest at `mount`, or the relay's own, under an id
    /// a gate already minted for the outer session, as a server's admission
    /// does (D13).
    ///
    /// # Errors
    ///
    /// As [`Relay::open`], and a refusal if the relay already holds `outer` or
    /// mounts nothing at `mount`.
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
            version: older(open.version, ProtocolVersion::V1),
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
        opened.version = older(opened.version, ProtocolVersion::V1);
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
                carrier,
                inner,
                ended: None,
            },
        );
        Ok(opened)
    }

    /// Close an outer session and the guest session behind it. Closing a
    /// session the relay does not hold does nothing.
    pub fn close(&mut self, outer: &ProjectionSession) {
        if let Some(mut leg) = self.legs.remove(outer) {
            if leg.ended.is_none() {
                let _ = leg.carrier.request(CarrierRequestBody::Close);
            }
            let _ = leg.carrier.shutdown();
        }
    }

    /// Tell the guest an outer session is going away but may resume.
    ///
    /// # Errors
    ///
    /// The guest's refusal, or the error that ended the session.
    pub fn suspend(&mut self, outer: &ProjectionSession) -> Result<(), RelayError> {
        match self.call(outer, |_| CarrierRequestBody::Suspend)? {
            CarrierResponseBody::Suspended => Ok(()),
            other => Err(self.fault(outer, "suspend", &other)),
        }
    }

    /// Whether an outer session can still be served, without asking the
    /// guest: the error that ended it, or a refusal if the relay never held it.
    ///
    /// # Errors
    ///
    /// As described.
    pub fn status(&self, outer: &ProjectionSession) -> Result<(), RelayError> {
        match self.legs.get(outer) {
            None => Err(RelayError::unheld(outer)),
            Some(Leg {
                ended: Some(ended), ..
            }) => Err(ended.clone().into()),
            Some(_) => Ok(()),
        }
    }

    /// The outer sessions still held, ended or not.
    pub fn open_sessions(&self) -> usize {
        self.legs.len()
    }

    /// Send one request on an outer session's guest session.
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
        match leg.carrier.request(body(leg.inner.clone())) {
            Ok(answer) => Ok(answer),
            Err(error) => {
                if !matches!(error, CarrierError::Refused(_)) {
                    leg.ended = Some(error.clone());
                }
                Err(error.into())
            },
        }
    }

    /// An answer of the wrong kind: the two ends no longer agree on the
    /// protocol, so the session ends here.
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

/// What the guest at `mount` answers to discovery.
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
