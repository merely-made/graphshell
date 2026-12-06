// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Native local-process carrier for Graphshell endpoints.
//!
//! This crate supplies only the CBOR Sequence framing ([`chirograph::wire`])
//! over a child process's standard streams. Authentication, discovery policy, and remote
//! transport remain later carrier concerns.

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::VecDeque;
    use std::ffi::OsStr;
    use std::fmt::Display;
    use std::io::{self, BufWriter, Read, Write};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::{
        IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource,
        ProjectionSource, ResumableProjectionSource,
    };
    use chirograph::wire::ItemReader;
    use chirograph::{
        CarrierError, CarrierFailure, CarrierNotice, CarrierOutput, CarrierRequest,
        CarrierRequestBody, CarrierResponse, CarrierResponseBody,
    };

    /// Serve discovery, snapshots, resources, and intents until the input
    /// stream closes. Resume requests are reported as unsupported.
    pub fn serve_basic<E, R, W>(endpoint: &mut E, reader: R, writer: W) -> io::Result<()>
    where
        E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        R: Read,
        W: Write,
    {
        serve_with(endpoint, reader, writer, |_, _| {
            Err(String::from("this endpoint does not support resume"))
        })
    }

    /// Serve the complete local protocol, including resume.
    pub fn serve_resumable<E, R, W>(endpoint: &mut E, reader: R, writer: W) -> io::Result<()>
    where
        E: ProjectionCatalog
            + ProjectionSource
            + PresentationSource
            + IntentSink
            + ResumableProjectionSource,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        <E as ResumableProjectionSource>::Error: Display,
        R: Read,
        W: Write,
    {
        serve_with(endpoint, reader, writer, |endpoint, request| {
            endpoint
                .resume(request)
                .map_err(|error| <E as ResumableProjectionSource>::failure(&error))
        })
    }

    /// Serve resume plus endpoint-initiated revision notices.
    ///
    /// Input framing is read on a helper thread so a quiet client cannot
    /// prevent the endpoint from polling its native watcher. Only this
    /// function writes stdout, so response and notice items never interleave.
    pub fn serve_resumable_notifying<E, R, W>(
        endpoint: &mut E,
        reader: R,
        writer: W,
        poll_interval: Duration,
    ) -> io::Result<()>
    where
        E: ProjectionCatalog
            + ProjectionSource
            + PresentationSource
            + IntentSink
            + ResumableProjectionSource
            + ProjectionNoticeSource,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        <E as ResumableProjectionSource>::Error: Display,
        <E as ProjectionNoticeSource>::Error: Display,
        R: Read + Send + 'static,
        W: Write,
    {
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut items = ItemReader::new(reader);
            loop {
                let item = items.next_item().transpose();
                let last = !matches!(item, Some(Ok(_)));
                let Some(item) = item else { return };
                if send.send(item).is_err() || last {
                    return;
                }
            }
        });
        let mut writer = BufWriter::new(writer);
        let mut resume = |endpoint: &mut E, request| {
            endpoint
                .resume(request)
                .map_err(|error| <E as ResumableProjectionSource>::failure(&error))
        };
        loop {
            match receive.recv_timeout(poll_interval) {
                Ok(Ok(item)) => {
                    let request = match parse_request(&item) {
                        Ok(request) => request,
                        Err(response) => {
                            write_response(&mut writer, &response)?;
                            continue;
                        },
                    };
                    let (response, close) = dispatch(endpoint, request, &mut resume);
                    write_response(&mut writer, &response)?;
                    if close {
                        return Ok(());
                    }
                    if let Some(notice) = endpoint
                        .poll_notice()
                        .map_err(|error| io::Error::other(error.to_string()))?
                    {
                        write_notice(&mut writer, &notice)?;
                    }
                },
                Ok(Err(error)) => return Err(error),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if let Some(notice) = endpoint
                        .poll_notice()
                        .map_err(|error| io::Error::other(error.to_string()))?
                    {
                        write_notice(&mut writer, &notice)?;
                    }
                },
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }

    fn serve_with<E, R, W, F, RF>(
        endpoint: &mut E,
        reader: R,
        writer: W,
        mut resume: F,
    ) -> io::Result<()>
    where
        E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        R: Read,
        W: Write,
        F: FnMut(&mut E, chirograph::ResumeRequest) -> Result<chirograph::ResumeReply, RF>,
        RF: Into<chirograph::CarrierFailure>,
    {
        let mut items = ItemReader::new(reader);
        let mut writer = BufWriter::new(writer);
        // A malformed head ends the stream: a sequence cannot find its place
        // again. A well-formed item that is not a request is answered.
        while let Some(item) = items.next_item()? {
            let request = match parse_request(&item) {
                Ok(request) => request,
                Err(response) => {
                    write_response(&mut writer, &response)?;
                    continue;
                },
            };
            let (response, close) = dispatch(endpoint, request, &mut resume);
            write_response(&mut writer, &response)?;
            if close {
                return Ok(());
            }
        }
        Ok(())
    }

    fn parse_request(item: &[u8]) -> Result<CarrierRequest, CarrierResponse> {
        let invalid = |reason: String| CarrierResponse {
            id: 0,
            body: Err(CarrierFailure::refused(format!(
                "invalid carrier request: {reason}"
            ))),
        };
        chirograph::wire::decode::<CarrierRequest>(item).map_err(|error| invalid(error.to_string()))
    }

    /// Stdio's dispatch: the carrier-agnostic verbs come from
    /// `crate::dispatch_common`, and only the session-plane
    /// answers are stdio's own.
    ///
    /// Those two refusals are the whole difference between this carrier and an
    /// authenticated one, which is why they live here rather than in the
    /// shared dispatcher: an inherited pipe performs no key exchange, and no
    /// session survives the process.
    fn dispatch<E, F, RF>(
        endpoint: &mut E,
        request: CarrierRequest,
        resume: &mut F,
    ) -> (CarrierResponse, bool)
    where
        E: ProjectionCatalog + ProjectionSource + PresentationSource + IntentSink,
        <E as ProjectionSource>::Error: Display,
        <E as PresentationSource>::Error: Display,
        <E as IntentSink>::Error: Display,
        F: FnMut(&mut E, chirograph::ResumeRequest) -> Result<chirograph::ResumeReply, RF>,
        RF: Into<chirograph::CarrierFailure>,
    {
        let session_plane = match crate::dispatch_common(endpoint, request, resume) {
            Ok(response) => return (response, false),
            Err(session_plane) => session_plane,
        };
        let id = session_plane.id;
        let mut close = false;
        let body = match session_plane.verb {
            // Inherited pipes perform no key exchange, so stdio cannot make
            // an authenticated session claim.
            crate::SessionPlaneVerb::Open(_) => Err(
                "the stdio carrier does not authenticate; `open` requires a carrier that proves its peer"
                    .to_string(),
            ),
            // Closing this process-scoped session is honest and terminal.
            crate::SessionPlaneVerb::Close => {
                close = true;
                Ok(CarrierResponseBody::Closed)
            }
            // No stdio session survives the endpoint process.
            crate::SessionPlaneVerb::Suspend => Err(
                "the stdio carrier has no session that outlives its process; `suspend` requires a carrier that can reconnect"
                    .to_string(),
            ),
        };
        (
            CarrierResponse {
                id,
                body: body.map_err(CarrierFailure::refused),
            },
            close,
        )
    }

    fn write_response(writer: &mut impl Write, response: &CarrierResponse) -> io::Result<()> {
        write_output(writer, &CarrierOutput::Response(response.clone()))
    }

    fn write_notice(writer: &mut impl Write, notice: &CarrierNotice) -> io::Result<()> {
        write_output(writer, &CarrierOutput::Notice(notice.clone()))
    }

    /// One output as one item ([`chirograph::wire`]), flushed.
    fn write_output(writer: &mut impl Write, output: &CarrierOutput) -> io::Result<()> {
        let item = chirograph::wire::encode(output).map_err(io::Error::other)?;
        writer.write_all(&item)?;
        writer.flush()
    }

    /// A synchronous client for one local endpoint child process.
    pub struct StdioCarrier {
        child: Child,
        input: Option<BufWriter<ChildStdin>>,
        output: ItemReader<ChildStdout>,
        notices: VecDeque<CarrierNotice>,
        next_id: u64,
    }

    impl StdioCarrier {
        pub fn spawn(
            program: impl AsRef<OsStr>,
            args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        ) -> io::Result<Self> {
            let mut child = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()?;
            let input = child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("endpoint stdin was not piped"))?;
            let output = child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("endpoint stdout was not piped"))?;
            Ok(Self {
                child,
                input: Some(BufWriter::new(input)),
                output: ItemReader::new(output),
                notices: VecDeque::new(),
                next_id: 1,
            })
        }

        pub fn request(
            &mut self,
            body: CarrierRequestBody,
        ) -> Result<CarrierResponseBody, CarrierError> {
            let id = self.next_id;
            self.next_id += 1;
            let request = CarrierRequest { id, body };
            let input = self.input.as_mut().ok_or_else(|| {
                CarrierError::Disconnected("endpoint input is closed".to_string())
            })?;
            let item = chirograph::wire::encode(&request).map_err(|error| {
                CarrierError::Disconnected(format!("could not encode carrier request: {error}"))
            })?;
            input
                .write_all(&item)
                .and_then(|()| input.flush())
                .map_err(|error| {
                    CarrierError::Disconnected(format!("could not send carrier request: {error}"))
                })?;
            loop {
                match self.read_output()? {
                    CarrierOutput::Notice(notice) => self.notices.push_back(notice),
                    CarrierOutput::Response(response) => {
                        if response.id != id {
                            // The stream lost its place; asking again cannot
                            // recover it.
                            return Err(CarrierError::Disconnected(format!(
                                "carrier response id {} did not match request {id}",
                                response.id
                            )));
                        }
                        // The endpoint's own answer: the session is intact.
                        return response.body.map_err(CarrierFailure::into_error);
                    },
                }
            }
        }

        /// Return a notice already encountered while waiting for a response.
        pub fn take_notice(&mut self) -> Option<CarrierNotice> {
            self.notices.pop_front()
        }

        /// Wait for the endpoint's next revision bell.
        pub fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
            if let Some(notice) = self.take_notice() {
                return Ok(notice);
            }
            match self.read_output()? {
                CarrierOutput::Notice(notice) => Ok(notice),
                CarrierOutput::Response(response) => Err(CarrierError::Disconnected(format!(
                    "endpoint sent unexpected response {} while Graphshell waited for a notice",
                    response.id
                ))),
            }
        }

        fn read_output(&mut self) -> Result<CarrierOutput, CarrierError> {
            let item = self
                .output
                .next_item()
                .map_err(|error| {
                    CarrierError::Disconnected(format!("could not read carrier output: {error}"))
                })?
                .ok_or_else(|| {
                    CarrierError::Disconnected("endpoint closed without an output frame".into())
                })?;
            chirograph::wire::decode::<CarrierOutput>(&item).map_err(|error| {
                CarrierError::Disconnected(format!("invalid carrier output: {error}"))
            })
        }

        pub fn shutdown(mut self) -> io::Result<()> {
            self.input.take();
            let status = self.child.wait()?;
            if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "endpoint exited with status {status}"
                )))
            }
        }
    }

    impl chirograph::Carrier for StdioCarrier {
        fn request(
            &mut self,
            body: CarrierRequestBody,
        ) -> Result<CarrierResponseBody, CarrierError> {
            StdioCarrier::request(self, body)
        }

        fn take_notice(&mut self) -> Option<CarrierNotice> {
            StdioCarrier::take_notice(self)
        }

        fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
            StdioCarrier::wait_for_notice(self)
        }

        /// The same work as the consuming [`StdioCarrier::shutdown`], by
        /// reference so a boxed carrier can be closed. Dropping the input
        /// twice is harmless; the second `wait` reports the already-reaped
        /// child, which a caller closing twice deserves to hear about.
        fn shutdown(&mut self) -> Result<(), CarrierError> {
            self.input.take();
            let status = self.child.wait().map_err(|error| {
                CarrierError::Disconnected(format!("endpoint did not stop cleanly: {error}"))
            })?;
            if status.success() {
                Ok(())
            } else {
                Err(CarrierError::Disconnected(format!(
                    "endpoint exited with status {status}"
                )))
            }
        }
    }

    impl Drop for StdioCarrier {
        fn drop(&mut self) {
            self.input.take();
            let _ = self.child.wait();
        }
    }

    #[cfg(test)]
    mod tests {
        use std::collections::BTreeMap;
        use std::io::{Cursor, Read};
        use std::time::Duration;

        use crate::{
            IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource,
            ProjectionSource, ResumableProjectionSource,
        };
        use chirograph::{
            CachePolicy, CapabilityProfile, CarrierNotice, CarrierOutput, CarrierRequest,
            CarrierRequestBody, CarrierResponse, CarrierResponseBody, EndpointDescriptor,
            IntentInvocation, IntentResult, ProjectionAck, ProjectionOffer, ProjectionRequest,
            ProjectionSession, ProjectionSnapshot, ProtocolVersion, ResourceRequest,
            ResourceResponse, ResumeReply, ResumeRequest, SessionOpen,
        };
        use sceno::{Arrangement, Scene, Score, Spiral};
        use scenotime::{Revision, SceneEpoch, SceneSnapshot};

        use super::{serve_basic, serve_resumable_notifying};

        struct Fixture {
            session: ProjectionSession,
            resources: BTreeMap<chirograph::ContentHash, Vec<u8>>,
            notice: Option<CarrierNotice>,
        }

        impl ProjectionCatalog for Fixture {
            fn describe(&self) -> EndpointDescriptor {
                EndpointDescriptor {
                    label: "Fixture".into(),
                    projections: vec![ProjectionOffer {
                        label: "Scene".into(),
                        request: ProjectionRequest {
                            version: ProtocolVersion::V1,
                            session: self.session.clone(),
                            score: Score::new(Arrangement::Spiral(Spiral::default())),
                        },
                    }],
                }
            }
        }

        impl ProjectionSource for Fixture {
            type Error = String;

            fn snapshot(
                &mut self,
                request: ProjectionRequest,
            ) -> Result<ProjectionSnapshot, Self::Error> {
                Ok(ProjectionSnapshot {
                    version: ProtocolVersion::V1,
                    session: request.session,
                    scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), Scene::new())
                        .unwrap(),
                    presentation: Default::default(),
                    cache_policy: CachePolicy::default(),
                })
            }
        }

        impl PresentationSource for Fixture {
            type Error = String;

            fn resource(
                &mut self,
                request: ResourceRequest,
            ) -> Result<ResourceResponse, Self::Error> {
                Ok(ResourceResponse {
                    session: request.session,
                    resource: request.resource,
                    bytes: self
                        .resources
                        .get(&request.resource)
                        .cloned()
                        .unwrap_or_default(),
                })
            }
        }

        impl IntentSink for Fixture {
            type Error = String;

            fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, Self::Error> {
                Ok(IntentResult::Accepted)
            }
        }

        impl ResumableProjectionSource for Fixture {
            type Error = String;

            fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, Self::Error> {
                Ok(ResumeReply::Current(ProjectionAck {
                    session: request.session,
                    epoch: request.epoch,
                    revision: request.revision,
                }))
            }
        }

        impl ProjectionNoticeSource for Fixture {
            type Error = String;

            fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error> {
                Ok(self.notice.take())
            }
        }

        /// Drive `serve_basic` over a list of requests and return the replies.
        fn exchange(requests: &[CarrierRequest]) -> Vec<CarrierResponse> {
            let mut fixture = Fixture {
                session: ProjectionSession("fixture:scene".into()),
                resources: BTreeMap::new(),
                notice: None,
            };
            let input: Vec<u8> = requests
                .iter()
                .flat_map(|request| chirograph::wire::encode(request).unwrap())
                .collect();
            let mut output = Vec::new();
            serve_basic(&mut fixture, Cursor::new(input), &mut output).unwrap();
            items(&output)
        }

        /// Every item in `bytes`, decoded.
        fn items<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Vec<T> {
            let mut reader = chirograph::wire::ItemReader::new(bytes);
            std::iter::from_fn(|| reader.next::<T>().unwrap().map(Result::unwrap)).collect()
        }

        #[test]
        fn a_request_that_is_not_one_is_answered_and_the_stream_goes_on() {
            let mut input = chirograph::wire::encode(&"not a request").unwrap();
            input.extend(
                chirograph::wire::encode(&CarrierRequest {
                    id: 4,
                    body: CarrierRequestBody::Discover,
                })
                .unwrap(),
            );
            let mut fixture = Fixture {
                session: ProjectionSession("fixture:scene".into()),
                resources: BTreeMap::new(),
                notice: None,
            };
            let mut output = Vec::new();
            serve_basic(&mut fixture, Cursor::new(input), &mut output).unwrap();
            let responses: Vec<CarrierResponse> = items(&output);
            assert!(responses[0].body.is_err(), "the stray item is refused");
            assert_eq!(responses[1].id, 4, "and the next request is served");
            // A malformed head cannot be stepped over.
            let mut output = Vec::new();
            assert!(serve_basic(&mut fixture, Cursor::new(vec![0x9f]), &mut output).is_err());
        }

        #[test]
        fn stdio_refuses_to_open_because_it_cannot_authenticate() {
            // The far end is a subprocess of the same user over inherited
            // pipes: there is no key exchange anywhere in this profile. A
            // carrier that cannot verify a principal must not answer `Opened`,
            // or every client above it inherits a false belief.
            let responses = exchange(&[CarrierRequest {
                id: 1,
                body: CarrierRequestBody::Open(Box::new(SessionOpen {
                    version: ProtocolVersion::V1,
                    capabilities: CapabilityProfile::default(),
                })),
            }]);
            match &responses[0].body {
                Err(failure) => assert!(
                    failure.message.contains("does not authenticate"),
                    "the refusal says why: {}",
                    failure.message
                ),
                Ok(body) => panic!("stdio must not answer an open: {body:?}"),
            }
        }

        #[test]
        fn stdio_refuses_to_suspend_because_the_session_is_the_process() {
            // Suspend promises a session that outlives its transport. Over
            // stdio the session IS the process and its pipes.
            let responses = exchange(&[CarrierRequest {
                id: 1,
                body: CarrierRequestBody::Suspend,
            }]);
            match &responses[0].body {
                Err(failure) => assert!(
                    failure.message.contains("outlives its process"),
                    "the refusal says why: {}",
                    failure.message
                ),
                Ok(body) => panic!("stdio must not answer a suspend: {body:?}"),
            }
        }

        #[test]
        fn close_is_answered_and_ends_the_session() {
            // Close is the one verb stdio can honour, and honouring it means
            // the loop stops: a request after it is never served.
            let responses = exchange(&[
                CarrierRequest {
                    id: 1,
                    body: CarrierRequestBody::Close,
                },
                CarrierRequest {
                    id: 2,
                    body: CarrierRequestBody::Discover,
                },
            ]);
            assert_eq!(responses.len(), 1, "nothing is served after a close");
            assert_eq!(responses[0].id, 1);
            assert!(matches!(responses[0].body, Ok(CarrierResponseBody::Closed)));
        }

        #[test]
        fn basic_server_discovers_and_serves_a_snapshot() {
            let session = ProjectionSession("fixture:scene".into());
            let mut fixture = Fixture {
                session: session.clone(),
                resources: BTreeMap::new(),
                notice: None,
            };
            let discover = CarrierRequest {
                id: 1,
                body: CarrierRequestBody::Discover,
            };
            let snapshot = CarrierRequest {
                id: 2,
                body: CarrierRequestBody::Snapshot(ProjectionRequest {
                    version: ProtocolVersion::V1,
                    session,
                    score: Score::new(Arrangement::Spiral(Spiral::default())),
                }),
            };
            let input = [
                chirograph::wire::encode(&discover).unwrap(),
                chirograph::wire::encode(&snapshot).unwrap(),
            ]
            .concat();
            let mut output = Vec::new();
            serve_basic(&mut fixture, Cursor::new(input), &mut output).unwrap();
            let responses: Vec<CarrierResponse> = items(&output);
            assert!(matches!(
                responses[0].body,
                Ok(CarrierResponseBody::Descriptor(_))
            ));
            assert!(matches!(
                responses[1].body,
                Ok(CarrierResponseBody::Snapshot(_))
            ));
        }

        #[test]
        fn notifying_server_emits_a_payload_free_frame_while_input_is_quiet() {
            struct DelayedEof;

            impl Read for DelayedEof {
                fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                    std::thread::sleep(Duration::from_millis(30));
                    Ok(0)
                }
            }

            let notice = CarrierNotice {
                session: ProjectionSession("fixture:scene".into()),
                epoch: SceneEpoch(1),
                revision: Revision(2),
            };
            let mut fixture = Fixture {
                session: notice.session.clone(),
                resources: BTreeMap::new(),
                notice: Some(notice.clone()),
            };
            let mut output = Vec::new();
            serve_resumable_notifying(
                &mut fixture,
                DelayedEof,
                &mut output,
                Duration::from_millis(5),
            )
            .unwrap();

            let frames: Vec<CarrierOutput> = items(&output);
            assert_eq!(frames, vec![CarrierOutput::Notice(notice)]);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
