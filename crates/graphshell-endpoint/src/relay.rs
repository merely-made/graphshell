// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! An endpoint made of a carrier: the relay half of recursive hosting.
//!
//! A host that mounts a guest holds a [`Carrier`] to it. Wrapping that carrier
//! in [`CarrierEndpoint`] makes the host an endpoint in turn, so it can offer
//! the guest's projections onward over any carrier of its own. Every verb is
//! forwarded as it is; nothing is reinterpreted (hosting contract, R2).
//!
//! The adapter's error is [`RelayError`], a [`CarrierError`] that shows only
//! the relayed message, so a refusal reaches the next host in the guest's own
//! words and the relay keeps refused, disconnected and lapsed apart while it
//! holds them. The wire does not yet
//! carry that distinction one level further: `dispatch_common` reports every
//! endpoint error as a `CarrierFailure` message, which the next host reads as
//! a refusal (hosting relay plan, Findings).

use chirograph::{
    Carrier, CarrierError, CarrierNotice, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, IntentInvocation, IntentResult, ProjectionRequest, ProjectionSnapshot,
    QueryRequest, QueryResponse, ResourceChunkRequest, ResourceChunkResponse, ResourceRequest,
    ResourceResponse, RetainedPagesRequest, RetainedPagesResponse, ResumeReply, ResumeRequest,
};

use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

/// A relayed endpoint's failure, kept typed.
///
/// Displays as the relayed message alone. [`CarrierError`]'s own display
/// prefixes its kind, and a relay that passed that on would add one prefix
/// per level of nesting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayError(pub CarrierError);

impl RelayError {
    /// The carrier's error, kind included.
    pub fn carrier_error(&self) -> &CarrierError {
        &self.0
    }
}

impl From<CarrierError> for RelayError {
    fn from(error: CarrierError) -> Self {
        Self(error)
    }
}

impl std::fmt::Display for RelayError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.message())
    }
}

impl std::error::Error for RelayError {}

/// An endpoint whose every verb is answered by the session behind a carrier.
pub struct CarrierEndpoint<C> {
    carrier: C,
    descriptor: EndpointDescriptor,
}

impl<C: Carrier> CarrierEndpoint<C> {
    /// Ask the carrier's endpoint what it offers, and keep the answer for
    /// [`ProjectionCatalog::describe`], which cannot fail.
    ///
    /// # Errors
    ///
    /// The carrier's error if discovery fails, or a disconnection if the
    /// endpoint answers discovery with anything but a descriptor.
    pub fn discover(mut carrier: C) -> Result<Self, CarrierError> {
        let descriptor = match carrier.request(CarrierRequestBody::Discover)? {
            CarrierResponseBody::Descriptor(descriptor) => descriptor,
            other => return Err(mismatch("discover", &other)),
        };
        Ok(Self {
            carrier,
            descriptor,
        })
    }

    /// The carrier, for a relay that also answers the session plane itself.
    pub fn carrier_mut(&mut self) -> &mut C {
        &mut self.carrier
    }

    /// Give the carrier back, for a relay that is shutting it down.
    pub fn into_carrier(self) -> C {
        self.carrier
    }
}

/// An answer of the wrong kind means the two ends no longer agree on the
/// protocol, so no later request on this session can be trusted either.
fn mismatch(verb: &str, answer: &CarrierResponseBody) -> CarrierError {
    CarrierError::Disconnected(format!(
        "relayed endpoint answered {verb} with {}",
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

impl<C> ProjectionCatalog for CarrierEndpoint<C> {
    fn describe(&self) -> EndpointDescriptor {
        self.descriptor.clone()
    }
}

impl<C: Carrier> ProjectionSource for CarrierEndpoint<C> {
    type Error = RelayError;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, RelayError> {
        match self.carrier.request(CarrierRequestBody::Snapshot(request))? {
            CarrierResponseBody::Snapshot(snapshot) => Ok(*snapshot),
            other => Err(mismatch("snapshot", &other).into()),
        }
    }
}

impl<C: Carrier> PresentationSource for CarrierEndpoint<C> {
    type Error = RelayError;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, RelayError> {
        match self.carrier.request(CarrierRequestBody::Resource(request))? {
            CarrierResponseBody::Resource(resource) => Ok(resource),
            other => Err(mismatch("resource", &other).into()),
        }
    }

    /// Forwarded as a chunk request, so the relayed endpoint's own seeking
    /// is used rather than the default's whole read.
    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, RelayError> {
        match self.carrier.request(CarrierRequestBody::ResourceChunk(request))? {
            CarrierResponseBody::ResourceChunk(chunk) => Ok(*chunk),
            other => Err(mismatch("resource chunk", &other).into()),
        }
    }

    /// A relayed endpoint that keeps no page text refuses, and the refusal
    /// is passed on as it came rather than turned into `Ok(None)`.
    fn retained_pages(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<Option<RetainedPagesResponse>, RelayError> {
        match self.carrier.request(CarrierRequestBody::RetainedPages(request))? {
            CarrierResponseBody::RetainedPages(pages) => Ok(Some(*pages)),
            other => Err(mismatch("retained pages", &other).into()),
        }
    }

    /// As for [`Self::retained_pages`]: the relayed refusal is passed on.
    fn query(&mut self, request: QueryRequest) -> Result<Option<QueryResponse>, RelayError> {
        match self.carrier.request(CarrierRequestBody::Query(request))? {
            CarrierResponseBody::Query(page) => Ok(Some(*page)),
            other => Err(mismatch("query", &other).into()),
        }
    }
}

impl<C: Carrier> ResumableProjectionSource for CarrierEndpoint<C> {
    type Error = RelayError;

    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, RelayError> {
        match self.carrier.request(CarrierRequestBody::Resume(request))? {
            CarrierResponseBody::Resume(reply) => Ok(reply),
            other => Err(mismatch("resume", &other).into()),
        }
    }
}

impl<C: Carrier> IntentSink for CarrierEndpoint<C> {
    type Error = RelayError;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, RelayError> {
        match self.carrier.request(CarrierRequestBody::Intent(intent))? {
            CarrierResponseBody::Intent(result) => Ok(result),
            other => Err(mismatch("intent", &other).into()),
        }
    }
}

/// The relayed endpoint's notices become this endpoint's notices (hosting
/// contract, R4). Never blocks: a carrier's queued notices are taken as they
/// are.
impl<C: Carrier> ProjectionNoticeSource for CarrierEndpoint<C> {
    type Error = RelayError;

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, RelayError> {
        Ok(self.carrier.take_notice())
    }
}

#[cfg(all(test, feature = "local"))]
#[path = "relay_tests.rs"]
mod tests;
