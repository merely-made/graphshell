//! An HTTP service answers each request from an instance of its own. Requests
//! reach it through the host alone: nothing here listens on a socket.
use std::future::{pending, poll_fn};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::Bytes;
use futures_channel::oneshot;
use guest_sandbox::{Guest, wasmtime};
use http::{HeaderMap, StatusCode};
use http_body_util::{BodyExt as _, Full};
use tokio::sync::watch;
use wasmtime::{AsContextMut as _, Result};
use wasmtime_wasi_http::handler::{Prepared, ProxyPre, Request, Response};
use wasmtime_wasi_http::{p2, p3};

use crate::link::{self, Access};
use crate::output::Pipes;
use crate::program::Program;
use crate::{Artifact, Budget, Identity, Inputs, Role};

/// A checked service. Nothing has been instantiated.
pub struct Service {
    pub(crate) program: Program,
    entry: ProxyPre<Guest<Access>>,
}

/// An answer as far as it has come, also when it stopped short. It is data:
/// nothing here displays it, follows where it points or keeps a cookie it sets.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    pub status: Option<StatusCode>,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
    pub trailers: HeaderMap,
    pub end: Option<End>,
    /// How the guest's own work ended. It may go on after its answer.
    pub handler: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Complete,
    Cancelled,
    Failed(String),
}

#[derive(Clone, Default)]
pub(crate) struct Shared(Arc<Mutex<Answer>>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Answer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn settle(&self, end: End) {
        let mut answer = self.lock();
        answer.end.get_or_insert_with(|| end.clone());
        answer.handler = Some(end);
    }

    async fn fill(&self, response: Response, limit: usize) -> Result<()> {
        let (head, mut body) = response.into_parts();
        {
            let mut answer = self.lock();
            answer.status = Some(head.status);
            answer.headers = head.headers;
        }
        while let Some(frame) = body.frame().await {
            match frame?.into_data() {
                Ok(bytes) => {
                    let answer = &mut self.lock().body;
                    if bytes.len() > limit - answer.len() {
                        wasmtime::bail!("the answer is longer than {limit} bytes");
                    }
                    answer.extend_from_slice(&bytes);
                },
                Err(frame) => {
                    if let Ok(trailers) = frame.into_trailers() {
                        self.lock().trailers = trailers;
                    }
                },
            }
        }
        self.lock().end = Some(End::Complete);
        Ok(())
    }
}

impl Service {
    /// Validate both sides of the contract without executing a start function.
    ///
    /// # Errors
    /// Refuses other roles, malformed types, unsupported imports and oversize components.
    pub fn prepare(artifact: &Artifact) -> Result<Self> {
        if !artifact.role().is_service() {
            wasmtime::bail!("not a supported HTTP service: {:?}", artifact.role());
        }
        let (program, linked) = Program::check(artifact)?;
        let entry = if artifact.role() == Role::Service02 {
            ProxyPre::P2(p2::bindings::ProxyPre::new(linked)?)
        } else {
            ProxyPre::P3(p3::bindings::ServicePre::new(linked)?)
        };
        Ok(Self { program, entry })
    }

    #[must_use]
    pub fn identity(&self) -> &Identity {
        self.program.identity()
    }

    pub(crate) fn respond(
        &self,
        request: http::Request<Bytes>,
        inputs: Inputs,
        budget: Budget,
        pipes: &Pipes,
        answer: &Shared,
        stop: watch::Receiver<bool>,
    ) -> End {
        let limit = budget.transfer_bytes;
        let ran = self
            .program
            .run(inputs, None, budget, pipes, stop, async |store| {
                let proxy = self.entry.instantiate_async(&mut *store).await?;
                let (send, sent) = oneshot::channel();
                let request: Request = request.map(|body| {
                    Full::new(body)
                        .map_err(|never| match never {})
                        .boxed_unsync()
                });
                store
                    .run_concurrent(async |accessor| {
                        let call = accessor.with(|mut store| {
                            Prepared::new(store.as_context_mut(), &proxy, request, link::http, send)
                        });
                        let call = match call {
                            Ok(call) => call,
                            // What is wrong with a request comes in place of its answer.
                            Err(error) => {
                                return Err(sent.await.ok().and_then(Result::err).unwrap_or(error));
                            },
                        };
                        let receive = async { answer.fill(sent.await??, limit).await };
                        tokio::try_join!(call.run(accessor, pending()), receive)?;
                        // A 0.3 handler may go on working after its answer is out.
                        poll_fn(|cx| accessor.poll_no_interesting_tasks(cx)).await;
                        Ok(())
                    })
                    .await?
            });
        match ran {
            Ok(Some(())) => End::Complete,
            Ok(None) => End::Cancelled,
            Err(error) => End::Failed(format!("{error:#}")),
        }
    }
}
