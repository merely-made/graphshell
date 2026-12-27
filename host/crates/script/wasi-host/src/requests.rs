//! Requests to a running service. Each is a separate piece of work: ending one
//! leaves the service and its other requests alone.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{Builder, JoinHandle};

use bytes::Bytes;
use guest_sandbox::wasmtime::{self, Result};
use http::header::{HOST, HeaderValue};
use tokio::sync::watch;

use crate::output::Pipes;
use crate::runs::Run;
use crate::service::{Answer, End, Service, Shared};
use crate::{Binding, Budget, Identity, Inputs, RunBook, RunId};

/// How many requests one service holds at a time, unless its launch says otherwise.
pub const REQUESTS_AT_ONCE: usize = 16;

static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestId {
    pub run: RunId,
    request: u64,
}

struct Asked {
    stop: watch::Sender<bool>,
    answer: Shared,
    worker: Option<JoinHandle<()>>,
    released: bool,
}

impl Asked {
    fn collect(&mut self, block: bool) -> bool {
        if (block || self.worker.as_ref().is_some_and(JoinHandle::is_finished))
            && let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            self.answer
                .settle(End::Failed("request worker failed".into()));
        }
        self.worker.is_none()
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

/// What a service run holds in place of a command's worker and input. A
/// request keeps its place until its guest has ended and its answer is released.
pub(crate) struct Serving {
    service: Arc<Service>,
    inputs: Inputs,
    budget: Budget,
    at_once: usize,
    requests: BTreeMap<u64, Asked>,
}

impl Serving {
    pub fn halt(&self) {
        for asked in self.requests.values() {
            asked.stop.send_replace(true);
        }
    }

    /// Whether every request has ended.
    pub fn collect(&mut self, block: bool) -> bool {
        let mut ended = true;
        self.requests.retain(|_, asked| {
            let done = asked.collect(block);
            ended &= done;
            !(done && asked.released)
        });
        ended
    }

    fn ask(&mut self, mut request: http::Request<Bytes>, pipes: &Pipes) -> Result<u64> {
        self.collect(false);
        if self.requests.len() >= self.at_once {
            wasmtime::bail!("the service already holds {} requests", self.at_once);
        }
        if request.body().len() > self.budget.transfer_bytes {
            wasmtime::bail!("the request exceeds the transfer budget");
        }
        if let Some(authority) = request.uri().authority() {
            let host = HeaderValue::from_str(authority.as_str())?;
            request.headers_mut().entry(HOST).or_insert(host);
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let (stop, signal) = watch::channel(false);
        let answer = Shared::default();
        let (service, inputs, budget) = (self.service.clone(), self.inputs.clone(), self.budget);
        let (pipes, filled) = (pipes.clone(), answer.clone());
        let worker = Builder::new().name("wasi-request".into()).spawn(move || {
            filled.settle(service.respond(request, inputs, budget, &pipes, &filled, signal));
        })?;
        self.requests.insert(
            id,
            Asked {
                stop,
                answer,
                worker: Some(worker),
                released: false,
            },
        );
        Ok(id)
    }
}

impl RunBook {
    /// Open a service for requests. Like a launch, this needs a current binding
    /// and the authority's consent, and it starts no guest code by itself.
    /// The run lasts until it is stopped.
    ///
    /// # Errors
    /// Refuses changed bindings and denied inputs.
    pub fn serve(
        &mut self,
        service: Service,
        binding: Binding,
        inputs: Inputs,
        budget: Budget,
        at_once: usize,
        authorize: impl FnOnce(&Identity, &Inputs) -> bool,
    ) -> Result<RunId> {
        if inputs.live_stdin {
            wasmtime::bail!("a service has no foreground input");
        }
        Self::admit(&service.program, binding, &inputs, budget, authorize)?;
        let mut run = Run::new(
            service.identity().clone(),
            Pipes::new(budget.transfer_bytes),
        );
        run.serving = Some(Serving {
            service: Arc::new(service),
            inputs,
            budget,
            at_once,
            requests: BTreeMap::new(),
        });
        Ok(self.insert(run))
    }

    /// Send one request to a service. It is never sent again to rebuild a view.
    ///
    /// # Errors
    /// Refuses unknown and stopped runs, commands, oversized requests, and one
    /// more than the service may hold.
    pub fn ask(&mut self, run: RunId, request: http::Request<Bytes>) -> Result<RequestId> {
        let held = self.runs.get_mut(&run).filter(|run| !run.stopping());
        let Some((serving, pipes)) = held.and_then(|run| Some((run.serving.as_mut()?, &run.pipes)))
        else {
            wasmtime::bail!("this is not a running service");
        };
        let request = serving.ask(request, pipes)?;
        Ok(RequestId { run, request })
    }

    fn asked(&mut self, id: RequestId) -> Option<&mut Asked> {
        let serving = self.runs.get_mut(&id.run)?.serving.as_mut()?;
        serving
            .requests
            .get_mut(&id.request)
            .filter(|asked| !asked.released)
    }

    /// The answer so far, with the part of its body that follows `from`.
    pub fn answer(&mut self, id: RequestId, from: usize) -> Option<Answer> {
        let asked = self.asked(id)?;
        asked.collect(false);
        let answer = asked.answer.lock();
        Some(Answer {
            status: answer.status,
            headers: answer.headers.clone(),
            body: answer.body.get(from..).unwrap_or_default().to_vec(),
            trailers: answer.trailers.clone(),
            end: answer.end.clone(),
            handler: answer.handler.clone(),
        })
    }

    /// Ask for one request's work to end. Its answer reports how it did end.
    pub fn cancel(&mut self, id: RequestId) -> bool {
        self.asked(id)
            .is_some_and(|asked| !asked.collect(false) && !asked.stop.send_replace(true))
    }

    /// Give up an answer and the room it takes, ending the request if need be.
    pub fn release(&mut self, id: RequestId) -> bool {
        self.asked(id).is_some_and(|asked| {
            asked.stop.send_replace(true);
            asked.released = true;
            true
        })
    }
}
