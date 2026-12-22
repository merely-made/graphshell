use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use gemini_protocol::TofuStore;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use page_load::wire::{
    ANSWER_MEDIA_TYPE, Answer, AnswerHead, MAX_URL_BYTES, Outcome, READ_PATH, ReadRequest,
    RefusalReason, WIRE_VERSION, WireLimits,
};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use crate::admission::{Admission, Limits};
use crate::read::{ReadPolicy, read};

const MAX_REQUEST_BYTES: usize = MAX_URL_BYTES * 2;
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
const BODY_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECTION_LIFE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default)]
pub struct ServiceConfig {
    pub client_header: Option<String>,
    pub limits: Limits,
    pub connections: usize,
    pub read: ReadPolicy,
}

pub struct Gateway {
    config: ServiceConfig,
    admission: Admission,
    trust: Arc<dyn TofuStore>,
}

type Reply = Response<Full<Bytes>>;

impl Gateway {
    #[must_use]
    pub fn new(config: ServiceConfig, trust: Arc<dyn TofuStore>) -> Self {
        gemini_protocol::set_trust_store(trust.clone());
        Self {
            admission: Admission::new(config.limits),
            config,
            trust,
        }
    }

    fn client(&self, request: &Request<Incoming>, peer: IpAddr) -> String {
        self.config
            .client_header
            .as_deref()
            .and_then(|name| request.headers().get(name))
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .map(str::trim)
            .and_then(|value| value.parse::<IpAddr>().ok())
            .map_or_else(|| group(peer), group)
    }

    async fn answer(&self, request: Request<Incoming>, peer: IpAddr) -> Reply {
        if request.uri().path() != READ_PATH {
            return plain(StatusCode::NOT_FOUND, "not found");
        }
        if request.method() == Method::OPTIONS {
            let mut reply = plain(StatusCode::NO_CONTENT, "");
            let headers = reply.headers_mut();
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("POST"),
            );
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("content-type"),
            );
            headers.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("86400"),
            );
            return reply;
        }
        if request.method() != Method::POST {
            return plain(StatusCode::METHOD_NOT_ALLOWED, "send a POST");
        }
        if !self
            .admission
            .client(&self.client(&request, peer), Instant::now())
        {
            return busy();
        }
        let body = Limited::new(request.into_body(), MAX_REQUEST_BYTES).collect();
        let Ok(Ok(body)) = tokio::time::timeout(BODY_TIMEOUT, body).await else {
            return plain(StatusCode::BAD_REQUEST, "the request could not be read");
        };
        let Ok(read_request) = ReadRequest::decode(&body.to_bytes()) else {
            return plain(StatusCode::BAD_REQUEST, "the request is not valid");
        };
        let origin = url::Url::parse(&read_request.url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .unwrap_or_default();
        let Some(_permit) = self.admission.read(&origin) else {
            return busy();
        };
        let limits = WireLimits::default();
        let answer = read(&read_request, &self.config.read, &self.trust).await;
        let encoded = answer.encode(&limits).or_else(|_| {
            Answer {
                head: AnswerHead {
                    version: WIRE_VERSION,
                    requested_url: read_request.url.clone(),
                    final_url: read_request.url.clone(),
                    redirects: Vec::new(),
                    gateway_saw_certificate: None,
                    outcome: Outcome::GatewayRefused {
                        reason: RefusalReason::TooLarge,
                        message: "the answer is too large".into(),
                    },
                },
                body: Vec::new(),
            }
            .encode(&limits)
        });
        match encoded {
            Ok(bytes) => {
                let mut reply = Response::new(Full::new(Bytes::from(bytes)));
                reply.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(ANSWER_MEDIA_TYPE),
                );
                reply
            },
            Err(_) => plain(StatusCode::INTERNAL_SERVER_ERROR, "the gateway failed"),
        }
    }

    /// Serves until the listener fails.
    ///
    /// # Errors
    ///
    /// Returns the listener's own error.
    pub async fn serve(self: Arc<Self>, listener: TcpListener) -> std::io::Result<()> {
        let connections = Arc::new(Semaphore::new(self.config.connections.max(1)));
        loop {
            let permit = connections.clone().acquire_owned().await;
            let (stream, peer) = match listener.accept().await {
                Ok(accepted) => accepted,
                Err(error) if transient(&error) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                },
                Err(error) => return Err(error),
            };
            let gateway = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let service = hyper::service::service_fn(move |request| {
                    let gateway = gateway.clone();
                    async move {
                        let mut reply = gateway.answer(request, peer.ip()).await;
                        let headers = reply.headers_mut();
                        headers.insert(
                            header::ACCESS_CONTROL_ALLOW_ORIGIN,
                            HeaderValue::from_static("*"),
                        );
                        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                        headers.insert(
                            header::X_CONTENT_TYPE_OPTIONS,
                            HeaderValue::from_static("nosniff"),
                        );
                        Ok::<_, Infallible>(reply)
                    }
                });
                let connection = hyper::server::conn::http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(HEADER_TIMEOUT)
                    .max_buf_size(16 * 1024)
                    .serve_connection(TokioIo::new(stream), service);
                let _ = tokio::time::timeout(CONNECTION_LIFE, connection).await;
            });
        }
    }
}

fn group(address: IpAddr) -> String {
    match address {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => address.to_ipv4_mapped().map_or_else(
            || {
                let [a, b, c, d, ..] = address.segments();
                format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
            },
            |mapped| mapped.to_string(),
        ),
    }
}

fn transient(error: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::ConnectionAborted
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionRefused
            | ErrorKind::Interrupted
            | ErrorKind::WouldBlock
    ) || error
        .raw_os_error()
        .is_some_and(|code| [23, 24].contains(&code))
}

fn plain(status: StatusCode, message: &'static str) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from_static(message.as_bytes())));
    *reply.status_mut() = status;
    reply
}

fn busy() -> Reply {
    let mut reply = plain(StatusCode::TOO_MANY_REQUESTS, "busy; try again later");
    reply
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    reply
}
