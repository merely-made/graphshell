use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{self, HeaderName, HeaderValue};
use hyper::{Method, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use muniment::Backend;
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use crate::policy::{HttpListenerPolicyV1, Route, Sight};
use crate::shelf::{STYLE, STYLESHEET, Shelf, Shelved, hex};

const HEADER_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECTION_LIFE: Duration = Duration::from_secs(300);
const ACCEPT_RETRY: Duration = Duration::from_millis(50);
const HTML: &str = "text/html; charset=utf-8";
const JSON: &str = "application/json";
const POLICY: &str = "default-src 'none'; style-src 'self'; base-uri 'none'; \
form-action 'none'; frame-ancestors 'none'";
const RELEASE: HeaderName = HeaderName::from_static("mere-release");
const EVIDENCE: &str = "<release.json>; rel=\"describedby\"; type=\"application/json\"";

type Reply = Response<Full<Bytes>>;

#[derive(Serialize)]
struct About {
    route: Route,
    observers: &'static [Sight],
}

pub struct Gateway<B> {
    shelf: Arc<Shelf<B>>,
    route: Route,
    front: Option<[u8; 32]>,
}

impl<B: Backend + Clone + Send + Sync + 'static> Gateway<B> {
    #[must_use]
    pub fn new(shelf: Arc<Shelf<B>>, route: Route, front: Option<[u8; 32]>) -> Self {
        Self {
            shelf,
            route,
            front,
        }
    }

    fn answer(&self, method: &Method, path: &str, known: Option<&HeaderValue>) -> Reply {
        if method != Method::GET && method != Method::HEAD {
            let mut reply = plain(StatusCode::METHOD_NOT_ALLOWED, "this gateway only reads");
            let allowed = HeaderValue::from_static("GET, HEAD");
            reply.headers_mut().insert(header::ALLOW, allowed);
            return reply;
        }
        let path = path.strip_prefix('/').unwrap_or(path);
        if path == "gateway.json" {
            return json(&About {
                route: self.route,
                observers: self.route.observers(),
            });
        }
        if path.is_empty() {
            return self.front.map_or_else(missing, |log| {
                redirect(&format!("/{}/", hex(&log)))
            });
        }
        let (name, page) = path.split_once('/').map_or((path, None), |(name, page)| {
            (name, Some(page))
        });
        let Some(site) = log_key(name).and_then(|log| self.shelf.get(&log)) else {
            return missing();
        };
        let Some(page) = page else {
            return redirect(&format!("/{name}/"));
        };
        from_site(&site, page, known)
    }

    async fn reply<T>(&self, request: hyper::Request<T>) -> Reply {
        let known = request.headers().get(header::IF_NONE_MATCH);
        let mut reply = self.answer(request.method(), request.uri().path(), known);
        for (name, value) in [
            (header::CONTENT_SECURITY_POLICY, POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-cache"),
        ] {
            reply
                .headers_mut()
                .insert(name, HeaderValue::from_static(value));
        }
        reply
    }

    pub async fn connection<S>(self: Arc<Self>, stream: S)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let service = hyper::service::service_fn(move |request| {
            let gateway = self.clone();
            async move { Ok::<_, Infallible>(gateway.reply(request).await) }
        });
        let connection = hyper::server::conn::http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(HEADER_TIMEOUT)
            .max_buf_size(16 * 1024)
            .serve_connection(TokioIo::new(stream), service);
        let _ = tokio::time::timeout(CONNECTION_LIFE, connection).await;
    }

    pub async fn bind(policy: &HttpListenerPolicyV1) -> Result<TcpListener, String> {
        policy.check().map_err(|error| error.to_string())?;
        TcpListener::bind(policy.listen)
            .await
            .map_err(|error| format!("{}: {error}", policy.listen))
    }

    pub async fn serve(self: Arc<Self>, listener: TcpListener, connections: usize) {
        let slots = Arc::new(Semaphore::new(connections));
        let mut open = tokio::task::JoinSet::new();
        loop {
            while open.try_join_next().is_some() {}
            let Ok(slot) = slots.clone().acquire_owned().await else {
                return;
            };
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_RETRY).await;
                continue;
            };
            let gateway = self.clone();
            open.spawn(async move {
                let _slot = slot;
                gateway.connection(stream).await;
            });
        }
    }
}

fn log_key(name: &str) -> Option<[u8; 32]> {
    if name.len() != 64 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0u8; 32];
    for (slot, pair) in key.iter_mut().zip(name.as_bytes().chunks(2)) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}

fn from_site(site: &Shelved, page: &str, known: Option<&HeaderValue>) -> Reply {
    let page = if page.is_empty() { "index.html" } else { page };
    let (kind, body) = match page {
        "release.json" => match serde_json::to_vec_pretty(&site.statement) {
            Ok(statement) => (JSON, Bytes::from(statement)),
            Err(_) => return plain(StatusCode::INTERNAL_SERVER_ERROR, "the gateway failed"),
        },
        "editions.bin" => ("application/octet-stream", site.editions.clone()),
        "snapshot.json" => (JSON, site.snapshot.clone()),
        STYLESHEET => ("text/css", Bytes::from_static(STYLE.as_bytes())),
        page => match site.pages.get(page) {
            Some(body) => (HTML, body.clone()),
            None => return missing(),
        },
    };
    let release = HeaderValue::from_str(&site.statement.release);
    let tag = HeaderValue::from_str(&format!("\"{}/{page}\"", site.statement.release));
    let (Ok(release), Ok(tag)) = (release, tag) else {
        return missing();
    };
    let fresh = page != "release.json" && known == Some(&tag);
    let mut reply = Response::new(Full::new(if fresh { Bytes::new() } else { body }));
    if fresh {
        *reply.status_mut() = StatusCode::NOT_MODIFIED;
    }
    let headers = reply.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::LINK, HeaderValue::from_static(EVIDENCE));
    headers.insert(RELEASE, release);
    if page != "release.json" {
        headers.insert(header::ETAG, tag);
    }
    reply
}

fn json(value: &impl Serialize) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from(
        serde_json::to_vec_pretty(value).unwrap_or_default(),
    )));
    reply
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(JSON));
    reply
}

fn redirect(to: &str) -> Reply {
    let Ok(to) = HeaderValue::from_str(to) else {
        return missing();
    };
    let mut reply = plain(StatusCode::TEMPORARY_REDIRECT, "");
    reply.headers_mut().insert(header::LOCATION, to);
    reply
}

fn missing() -> Reply {
    plain(StatusCode::NOT_FOUND, "this gateway does not hold that page")
}

fn plain(status: StatusCode, message: &'static str) -> Reply {
    let mut reply = Response::new(Full::new(Bytes::from_static(message.as_bytes())));
    *reply.status_mut() = status;
    let kind = HeaderValue::from_static("text/plain; charset=utf-8");
    reply.headers_mut().insert(header::CONTENT_TYPE, kind);
    reply
}
