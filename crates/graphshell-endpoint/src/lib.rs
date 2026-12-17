// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Traits application adapters implement beside their own source truth.
//!
//! The default feature set is empty. `projection` enables the endpoint traits;
//! the `stdio`, `local`, `network` and `wit` carriers imply it. `network` is
//! native-only.
//!
//! Nothing here depends on Mere. The application door client, the identity
//! profile and the projection provider routes need Mere's custody and identity
//! stack and live in `graphshell-door` (`host/crates/graphshell/graphshell-door`
//! in this repository), which depends on this crate.

#[cfg(feature = "local")]
pub mod local;
#[cfg(all(feature = "network", any(unix, windows), not(target_arch = "wasm32")))]
pub mod network;
#[cfg(feature = "relay")]
pub mod relay;
#[cfg(feature = "stdio")]
pub mod stdio;
#[cfg(feature = "values")]
pub mod values;
#[cfg(feature = "wit")]
pub mod wit;

#[cfg(feature = "projection")]
mod projection_contract {
    use std::fmt::Display;

    use chirograph::{
        CarrierFailure, CarrierNotice, CarrierRequest, CarrierRequestBody, CarrierResponse,
        CarrierResponseBody, EndpointDescriptor, IntentInvocation, IntentResult,
        LiveViewReferenceV1, ProjectionRequest, ProjectionSession, ProjectionSnapshot,
        QueryRequest, QueryResponse, ResourceChunkRequest, ResourceChunkResponse, ResourceRequest,
        ResourceResponse, ResumeReply, ResumeRequest, RetainedPagesRequest, RetainedPagesResponse,
        SessionOpen,
    };

    /// Everything a carrier needs from an endpoint to serve the common verbs.
    ///
    /// A name for the bound `dispatch_common` already requires, so a carrier can
    /// say "a complete endpoint" once instead of repeating four traits at every
    /// signature. Blanket-implemented: satisfying the four IS satisfying this,
    /// and no adapter implements it directly.
    pub trait CompleteEndpoint:
        ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink
    {
    }

    impl<T> CompleteEndpoint for T where
        T: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink
    {
    }

    /// Discovery boundary for a product-neutral host.
    pub trait ProjectionCatalog {
        fn describe(&self) -> EndpointDescriptor;

        /// The routes of the guests this endpoint re-offers (hosting contract, R1).
        fn mounts(&self) -> Vec<String> {
            Vec::new()
        }

        /// What the guest at `mount` offers; `None` if none is mounted there.
        fn describe_mount(&self, _mount: &str) -> Option<EndpointDescriptor> {
            None
        }
    }

    /// The read boundary. Implementations authorize selection before they disclose
    /// a score or scene and retain ownership of native source data.
    pub trait ProjectionSource {
        type Error;

        /// How an error of this source crosses the wire: a refusal in the
        /// error's own words unless the source says otherwise. A relay says
        /// otherwise, so a guest's disconnection or lapse keeps its kind
        /// (hosting relay P2).
        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn snapshot(
            &mut self,
            request: ProjectionRequest,
        ) -> Result<ProjectionSnapshot, Self::Error>;
    }

    /// The presentation-resource boundary. Resource authorization remains
    /// endpoint-side and is evaluated independently of scene disclosure.
    pub trait PresentationSource {
        type Error;

        /// How an error of this source crosses the wire: a refusal in the
        /// error's own words unless the source says otherwise. A relay says
        /// otherwise, so a guest's disconnection or lapse keeps its kind
        /// (hosting relay P2).
        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error>;

        /// Serve one slice of a resource, for resources larger than a carrier
        /// frame.
        ///
        /// Defaulted so every existing endpoint can serve large resources
        /// correctly the moment a client asks, without being rewritten. The
        /// default reads the whole resource and cuts one chunk from it, which is
        /// right but not cheap; an endpoint that can seek should override it and
        /// read only the requested range.
        fn resource_chunk(
            &mut self,
            request: ResourceChunkRequest,
        ) -> Result<ResourceChunkResponse, Self::Error> {
            let whole = self.resource(ResourceRequest {
                session: request.session,
                resource: request.resource,
            })?;
            Ok(ResourceChunkResponse::slice(
                &whole,
                request.offset,
                request.length,
            ))
        }

        /// The page text this endpoint has retained for the graph session the
        /// client holds: bounded, read-only, with its omissions counted.
        ///
        /// Defaulted to `Ok(None)`, "this endpoint keeps no page text", so the
        /// verb is additive: only a mere that owns a retained store answers it,
        /// and `dispatch_common` reports `None` as a refusal.
        fn retained_pages(
            &mut self,
            _request: RetainedPagesRequest,
        ) -> Result<Option<RetainedPagesResponse>, Self::Error> {
            Ok(None)
        }

        /// A page of a SPARQL query's result over this endpoint's dataset
        /// (graphshell:mere-cli D4). Defaulted to `Ok(None)`, "this endpoint
        /// holds no dataset", which `dispatch_common` reports as a refusal.
        fn query(&mut self, _request: QueryRequest) -> Result<Option<QueryResponse>, Self::Error> {
            Ok(None)
        }
    }

    /// Reconnect and acknowledgement boundary. An endpoint may replay contiguous
    /// diffs or fall back to an epoch-preserving snapshot.
    pub trait ResumableProjectionSource {
        type Error;

        /// How an error of this source crosses the wire: a refusal in the
        /// error's own words unless the source says otherwise. A relay says
        /// otherwise, so a guest's disconnection or lapse keeps its kind
        /// (hosting relay P2).
        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, Self::Error>;
    }

    /// Payload-free change signal for carriers that support endpoint-initiated
    /// frames. Returning `None` means the source has not advanced.
    pub trait ProjectionNoticeSource {
        type Error;

        /// As [`ProjectionSource::failure`].
        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error>;

        /// [`poll_notice`](Self::poll_notice) on behalf of one session. A source whose
        /// sessions are served apart asks only where that session's notices are; any
        /// other, as by default, may answer with another session's.
        fn poll_notice_for(
            &mut self,
            _session: &ProjectionSession,
        ) -> Result<Option<CarrierNotice>, Self::Error> {
            self.poll_notice()
        }

        /// Wait for a notice, for `session` or another: `Pending` has
        /// registered `cx` to be woken when one may be ready. The last
        /// registration may replace earlier ones. `None` means this source
        /// cannot wake anyone and the caller polls instead, which is the
        /// default (hosting relay P4).
        fn poll_wait(
            &mut self,
            _session: &ProjectionSession,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Result<Option<CarrierNotice>, Self::Error>> {
            std::task::Poll::Ready(Ok(None))
        }

        /// The wait on `session` is over: let go of what
        /// [`poll_wait`](Self::poll_wait) has under way for it, if anything.
        /// Called from the wait's own task.
        fn end_wait(&mut self, _session: &ProjectionSession) {}
    }

    /// The write boundary. Implementations validate revision and authority before
    /// lowering an intent into a product-specific action.
    pub trait IntentSink {
        type Error;

        /// How an error of this source crosses the wire: a refusal in the
        /// error's own words unless the source says otherwise. A relay says
        /// otherwise, so a guest's disconnection or lapse keeps its kind
        /// (hosting relay P2).
        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error>;
    }

    /// Dispatch the request verbs that mean the same thing on every carrier.
    ///
    /// `Discover`, `Snapshot`, `Resource`, `Resume`, and `Intent` are pure
    /// delegation to the traits above: no carrier has an opinion about them, and
    /// every carrier would otherwise write the same five match arms. The session
    /// plane is the opposite — `Open`, `Close`, and `Suspend` are answers about
    /// the *carrier*, not the endpoint, so they are returned unhandled for the
    /// caller to answer for itself.
    ///
    /// Stdio refuses `Open` because inherited pipes perform no key exchange, and
    /// refuses `Suspend` because no session outlives its process. An admitted
    /// carrier that authenticated its peer and can be reconnected answers both.
    /// Neither answer belongs in here.
    pub fn dispatch_common<E, F, R>(
        endpoint: &mut E,
        request: CarrierRequest,
        resume: &mut F,
    ) -> Result<CarrierResponse, SessionPlaneRequest>
    where
        E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, R>,
        R: Into<CarrierFailure>,
    {
        let id = request.id;
        let body = match request.body {
            CarrierRequestBody::Discover => {
                Ok(CarrierResponseBody::Descriptor(endpoint.describe()))
            },
            CarrierRequestBody::Snapshot(request) => endpoint
                .snapshot(request)
                .map(|snapshot| CarrierResponseBody::Snapshot(Box::new(snapshot)))
                .map_err(|error| <E as ProjectionSource>::failure(&error)),
            CarrierRequestBody::Resource(request) => endpoint
                .resource(request)
                .map(CarrierResponseBody::Resource)
                .map_err(|error| <E as PresentationSource>::failure(&error)),
            CarrierRequestBody::ResourceChunk(request) => endpoint
                .resource_chunk(request)
                .map(|chunk| CarrierResponseBody::ResourceChunk(Box::new(chunk)))
                .map_err(|error| <E as PresentationSource>::failure(&error)),
            CarrierRequestBody::RetainedPages(request) => endpoint
                .retained_pages(request)
                .map_err(|error| <E as PresentationSource>::failure(&error))
                .and_then(|pages| {
                    pages.ok_or_else(|| {
                        CarrierFailure::refused("this endpoint retains no page text")
                    })
                })
                .map(|pages| CarrierResponseBody::RetainedPages(Box::new(pages))),
            CarrierRequestBody::Query(request) => endpoint
                .query(request)
                .map_err(|error| <E as PresentationSource>::failure(&error))
                .and_then(|page| {
                    page.ok_or_else(|| CarrierFailure::refused("this endpoint holds no dataset"))
                })
                .map(|page| CarrierResponseBody::Query(Box::new(page))),
            CarrierRequestBody::Resume(request) => resume(endpoint, request)
                .map(CarrierResponseBody::Resume)
                .map_err(Into::into),
            CarrierRequestBody::Intent(intent) => endpoint
                .invoke(intent)
                .map(CarrierResponseBody::Intent)
                .map_err(|error| <E as IntentSink>::failure(&error)),
            CarrierRequestBody::Open(open) => {
                return Err(SessionPlaneRequest {
                    id,
                    verb: SessionPlaneVerb::Open(open),
                });
            },
            CarrierRequestBody::Close => {
                return Err(SessionPlaneRequest {
                    id,
                    verb: SessionPlaneVerb::Close,
                });
            },
            CarrierRequestBody::Suspend => {
                return Err(SessionPlaneRequest {
                    id,
                    verb: SessionPlaneVerb::Suspend,
                });
            },
        };
        Ok(CarrierResponse { id, body })
    }

    /// A session-plane request [`dispatch_common`] declined to answer.
    ///
    /// Carries the request id so the caller's answer still correlates.
    #[derive(Clone, Debug, PartialEq)]
    pub struct SessionPlaneRequest {
        /// The id to answer under.
        pub id: u64,
        /// What was asked.
        pub verb: SessionPlaneVerb,
    }

    /// The session-plane verbs whose answer depends on the carrier.
    #[derive(Clone, Debug, PartialEq)]
    pub enum SessionPlaneVerb {
        /// Negotiate version and capabilities on an already-admitted carrier.
        Open(Box<SessionOpen>),
        /// Tear the session down.
        Close,
        /// Going away, but keep the session resumable.
        Suspend,
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use chirograph::{
            ContentHash, MAX_RESOURCE_CHUNK_BYTES, ProjectionSession, ResourceAssembly,
        };

        struct FixtureLiveViewGate {
            answer: Result<(), LiveViewReferenceRefusal>,
            opened: Vec<String>,
        }

        impl LiveViewReferenceGate for FixtureLiveViewGate {
            fn open_live_view_reference(
                &mut self,
                reference: &LiveViewReferenceV1,
            ) -> Result<(), LiveViewReferenceRefusal> {
                self.opened.push(reference.record.clone());
                self.answer.clone()
            }
        }

        #[test]
        fn participant_gate_refuses_unreadable_live_view_without_a_redacted_scene() {
            let payload = LiveViewReferenceV1::new("eidetic:private-view-record")
                .encode()
                .expect("reference serializes");
            let mut gate = FixtureLiveViewGate {
                answer: Err(LiveViewReferenceRefusal::AccessDenied),
                opened: Vec::new(),
            };
            assert_eq!(
                resolve_live_view_reference(&payload, &mut gate),
                IntentResult::Rejected {
                    reason: "the recipient is not authorized to read this live-view source"
                        .to_string()
                }
            );
            assert_eq!(gate.opened, vec!["eidetic:private-view-record"]);
        }

        #[test]
        fn malformed_live_view_reference_is_rejected_before_the_gate() {
            let mut gate = FixtureLiveViewGate {
                answer: Ok(()),
                opened: Vec::new(),
            };
            assert!(matches!(
                resolve_live_view_reference(
                    br#"{"schema":"mere.live-view-reference/v1","record":"file:C:/secret"}"#,
                    &mut gate
                ),
                IntentResult::Rejected { .. }
            ));
            assert!(
                gate.opened.is_empty(),
                "malformed input never reaches source authority"
            );
        }

        /// An endpoint that knows only how to hand over a whole resource, which is
        /// every endpoint written before chunking existed.
        struct WholeResourceOnly {
            bytes: Vec<u8>,
        }

        impl PresentationSource for WholeResourceOnly {
            type Error = String;

            fn resource(
                &mut self,
                request: ResourceRequest,
            ) -> Result<ResourceResponse, Self::Error> {
                let response = ResourceResponse::new(request.session, self.bytes.clone());
                (response.resource == request.resource)
                    .then_some(response)
                    .ok_or_else(|| "unknown resource".to_string())
            }
        }

        /// The default is the whole point of putting chunking on the trait: an
        /// endpoint that never heard of it still serves a resource larger than a
        /// carrier frame, correctly and verifiably, without being rewritten.
        #[test]
        fn an_endpoint_that_only_serves_whole_resources_still_serves_chunks() {
            let bytes: Vec<u8> = (0..(MAX_RESOURCE_CHUNK_BYTES as usize + 1_234))
                .map(|index| (index % 253) as u8)
                .collect();
            let session = ProjectionSession("fixture:legacy".into());
            let resource = ContentHash::of(&bytes);
            let mut endpoint = WholeResourceOnly {
                bytes: bytes.clone(),
            };

            let mut assembly = ResourceAssembly::new();
            let mut frames = 0;
            let assembled = loop {
                let chunk = endpoint
                    .resource_chunk(ResourceChunkRequest {
                        session: session.clone(),
                        resource,
                        offset: assembly.received(),
                        length: 0,
                    })
                    .unwrap();
                frames += 1;
                if let Some(done) = assembly.accept(&chunk).unwrap() {
                    break done;
                }
            };

            assert_eq!(assembled, bytes);
            assert_eq!(frames, 2, "one full chunk and one short tail");
        }

        #[test]
        fn a_chunk_request_for_an_unknown_resource_fails_rather_than_serving_bytes() {
            let mut endpoint = WholeResourceOnly {
                bytes: b"real".to_vec(),
            };
            let refused = endpoint.resource_chunk(ResourceChunkRequest {
                session: ProjectionSession("fixture:legacy".into()),
                resource: ContentHash::of(b"something else"),
                offset: 0,
                length: 16,
            });
            assert!(refused.is_err());
        }
    }

    /// The participant-gate boundary for a producer-owned live-view record. The
    /// reference has crossed Graphshell as opaque bytes; only this source owner can
    /// decide whether its scope and cursor may be read by the recipient.
    pub trait LiveViewReferenceGate {
        fn open_live_view_reference(
            &mut self,
            reference: &LiveViewReferenceV1,
        ) -> Result<(), LiveViewReferenceRefusal>;
    }

    /// A source owner's explicit reason for refusing an opaque live-view record.
    /// These are intentionally not represented as a redacted scene.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum LiveViewReferenceRefusal {
        MissingSource,
        StaleCursor,
        AccessDenied,
        UnsupportedArrangement,
    }

    impl std::fmt::Display for LiveViewReferenceRefusal {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::MissingSource => {
                    write!(formatter, "the requested live-view source is unavailable")
                },
                Self::StaleCursor => {
                    write!(formatter, "the requested live-view cursor is unavailable")
                },
                Self::AccessDenied => write!(
                    formatter,
                    "the recipient is not authorized to read this live-view source"
                ),
                Self::UnsupportedArrangement => write!(
                    formatter,
                    "the requested live-view arrangement is unsupported"
                ),
            }
        }
    }

    impl std::error::Error for LiveViewReferenceRefusal {}

    /// Decode one `mere.live-view-reference/v1` intent payload and ask the
    /// participant gate to open it. Callers still perform their normal
    /// epoch/revision stale check before this function, exactly as for every other
    /// Graphshell intent.
    pub fn resolve_live_view_reference(
        payload: &[u8],
        gate: &mut impl LiveViewReferenceGate,
    ) -> IntentResult {
        let reference = match LiveViewReferenceV1::decode(payload) {
            Ok(reference) => reference,
            Err(error) => {
                return IntentResult::Rejected {
                    reason: error.to_string(),
                };
            },
        };
        match gate.open_live_view_reference(&reference) {
            Ok(()) => IntentResult::Accepted,
            Err(refusal) => IntentResult::Rejected {
                reason: refusal.to_string(),
            },
        }
    }
}
#[cfg(feature = "projection")]
pub use projection_contract::*;
