#[cfg(feature = "cross")]
mod cross;
#[cfg(feature = "cross")]
pub use cross::Cross;
#[cfg(feature = "rpc-channel")]
pub mod channel;
#[cfg(feature = "local")]
pub mod local;
#[cfg(all(feature = "network", any(unix, windows), not(target_arch = "wasm32")))]
pub mod network;
#[cfg(feature = "relay")]
pub mod relay;
#[cfg(feature = "stdio")]
pub mod stdio;
#[cfg(feature = "values")]
#[cfg_attr(feature = "wrpc", macro_use)]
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

    pub trait CompleteEndpoint:
        ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink
    {
    }

    impl<T> CompleteEndpoint for T where
        T: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink
    {
    }

    pub trait ProjectionCatalog {
        fn describe(&self) -> EndpointDescriptor;

        fn mounts(&self) -> Vec<String> {
            Vec::new()
        }

        fn describe_mount(&self, _mount: &str) -> Option<EndpointDescriptor> {
            None
        }
    }

    pub trait ProjectionSource {
        type Error;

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

    pub trait PresentationSource {
        type Error;

        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error>;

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

        fn retained_pages(
            &mut self,
            _request: RetainedPagesRequest,
        ) -> Result<Option<RetainedPagesResponse>, Self::Error> {
            Ok(None)
        }

        fn query_delivery(
            &mut self,
            request: QueryRequest,
        ) -> Result<Option<chirograph::QueryDelivery>, Self::Error> {
            if request.fragment_byte().unwrap_or(0) != 0 {
                return Ok(None);
            }
            self.query(request)
                .map(|r| r.map(chirograph::QueryDelivery::Page))
        }
        fn query(&mut self, _request: QueryRequest) -> Result<Option<QueryResponse>, Self::Error> {
            Ok(None)
        }
    }

    pub trait ResumableProjectionSource {
        type Error;

        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, Self::Error>;

        /// Resume carries a cursor, not a protocol version. Session hosts pass
        /// their agreement separately so a fresh keyframe is built for this peer.
        /// Fixed-version sources still have their replies checked by the host.
        fn resume_at(
            &mut self,
            request: ResumeRequest,
            _version: chirograph::ProtocolVersion,
        ) -> Result<ResumeReply, Self::Error> {
            self.resume(request)
        }
    }

    pub trait ProjectionNoticeSource {
        type Error;

        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error>;

        fn poll_notice_for(
            &mut self,
            _session: &ProjectionSession,
        ) -> Result<Option<CarrierNotice>, Self::Error> {
            self.poll_notice()
        }

        fn poll_wait(
            &mut self,
            _session: &ProjectionSession,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Result<Option<CarrierNotice>, Self::Error>> {
            std::task::Poll::Ready(Ok(None))
        }

        fn end_wait(&mut self, _session: &ProjectionSession) {}
    }

    pub trait IntentSink {
        type Error;

        fn failure(error: &Self::Error) -> CarrierFailure
        where
            Self::Error: Display,
        {
            CarrierFailure::refused(error.to_string())
        }

        fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error>;
    }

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
                .query_delivery(request)
                .map_err(|error| <E as PresentationSource>::failure(&error))
                .and_then(|page| {
                    page.ok_or_else(|| CarrierFailure::refused("this endpoint holds no dataset"))
                })
                .map(|page| match page {
                    chirograph::QueryDelivery::Page(p) => CarrierResponseBody::Query(Box::new(p)),
                    chirograph::QueryDelivery::Fragment(f) => {
                        CarrierResponseBody::QueryV3(Box::new(f))
                    },
                }),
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

    #[derive(Clone, Debug, PartialEq)]
    pub struct SessionPlaneRequest {
        pub id: u64,
        pub verb: SessionPlaneVerb,
    }

    #[derive(Clone, Debug, PartialEq)]
    pub enum SessionPlaneVerb {
        Open(Box<SessionOpen>),
        Close,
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

    pub trait LiveViewReferenceGate {
        fn open_live_view_reference(
            &mut self,
            reference: &LiveViewReferenceV1,
        ) -> Result<(), LiveViewReferenceRefusal>;
    }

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
