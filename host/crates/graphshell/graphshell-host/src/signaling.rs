use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use webrtc_carrier::native::{Answerer, AnswererConfig, CarrierConfig};

pub const MAX_OFFER_BYTES: usize = 64 * 1024;
pub const MAX_HEADER_BYTES: usize = 16 * 1024;

#[derive(Clone, Debug)]
pub struct SignalingConfig {
    pub bind: SocketAddr,
    pub advertise: Vec<IpAddr>,
    pub fragment: String,
    pub carrier: CarrierConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: &'static str,
    pub body: String,
}

impl Reply {
    pub fn new(status: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
        }
    }
}

type Joined = dyn Fn(u64, Answerer) + Send + Sync;
type Route = dyn Fn(&str, &str) -> Option<Reply> + Send + Sync;
type Report = dyn Fn(u64, &str) + Send + Sync;

#[derive(Clone)]
pub struct SignalingHooks {
    pub joined: Arc<Joined>,
    pub route: Option<Arc<Route>>,
    pub report: Option<Arc<Report>>,
}

impl SignalingHooks {
    pub fn joined(joined: impl Fn(u64, Answerer) + Send + Sync + 'static) -> Self {
        Self {
            joined: Arc::new(joined),
            route: None,
            report: None,
        }
    }

    pub fn with_route(
        mut self,
        route: impl Fn(&str, &str) -> Option<Reply> + Send + Sync + 'static,
    ) -> Self {
        self.route = Some(Arc::new(route));
        self
    }

    pub fn with_report(mut self, report: impl Fn(u64, &str) + Send + Sync + 'static) -> Self {
        self.report = Some(Arc::new(report));
        self
    }
}

pub async fn serve_signaling(
    listener: TcpListener,
    config: SignalingConfig,
    hooks: SignalingHooks,
) -> std::io::Result<()> {
    let config = Arc::new(config);
    let requests = Arc::new(AtomicU64::new(0));
    loop {
        let (stream, _) = listener.accept().await?;
        let id = requests.fetch_add(1, Ordering::SeqCst) + 1;
        let config = Arc::clone(&config);
        let hooks = hooks.clone();
        tokio::spawn(async move {
            if let Err(error) = serve_request(stream, id, &config, &hooks).await
                && let Some(report) = &hooks.report
            {
                report(id, &error);
            }
        });
    }
}

async fn serve_request(
    mut stream: TcpStream,
    id: u64,
    config: &SignalingConfig,
    hooks: &SignalingHooks,
) -> Result<(), String> {
    let (read, mut write) = stream.split();
    let mut reader = BufReader::new(read).take(MAX_HEADER_BYTES as u64);
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .await
        .map_err(|error| format!("request line: {error}"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut content_length = 0usize;
    loop {
        let mut header = String::new();
        let read = reader
            .read_line(&mut header)
            .await
            .map_err(|error| format!("header: {error}"))?;
        if read == 0 {
            return respond(&mut write, &Reply::new("431 Request Header Fields Too Large", "")).await;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header
            .to_ascii_lowercase()
            .strip_prefix("content-length:")
            .map(str::trim)
            .and_then(|value| value.parse::<usize>().ok())
        {
            content_length = value;
        }
    }
    let reply = match (method.as_str(), path.as_str()) {
        ("OPTIONS", _) => Reply::new("204 No Content", ""),
        ("GET", "/health") => Reply::new("200 OK", "ok"),
        ("GET", "/invite") => Reply::new("200 OK", config.fragment.clone()),
        ("POST", "/offer") if content_length > MAX_OFFER_BYTES => {
            Reply::new("413 Content Too Large", format!("offers are at most {MAX_OFFER_BYTES} bytes"))
        },
        ("POST", "/offer") => {
            let mut body = vec![0u8; content_length];
            let mut reader = reader.into_inner();
            reader
                .read_exact(&mut body)
                .await
                .map_err(|error| format!("body: {error}"))?;
            let offer = String::from_utf8_lossy(&body).into_owned();
            if offer.trim().is_empty() {
                return respond(&mut write, &Reply::new("400 Bad Request", "empty offer")).await;
            }
            let mut answerer = Answerer::bind(AnswererConfig {
                bind: config.bind,
                advertise: config.advertise.clone(),
                carrier: config.carrier.clone(),
            })
            .await
            .map_err(|error| format!("bind: {error}"))?;
            match answerer.answer(&offer) {
                Ok(answer) => {
                    respond(&mut write, &Reply::new("200 OK", answer)).await?;
                    (hooks.joined)(id, answerer);
                    return Ok(());
                },
                Err(error) => Reply::new("400 Bad Request", error.to_string()),
            }
        },
        (method, path) => hooks
            .route
            .as_ref()
            .and_then(|route| route(method, path))
            .unwrap_or_else(|| Reply::new("404 Not Found", "try POST /offer, GET /invite, GET /health")),
    };
    respond(&mut write, &reply).await
}

async fn respond(write: &mut (impl AsyncWriteExt + Unpin), reply: &Reply) -> Result<(), String> {
    let response = format!(
        "HTTP/1.1 {}\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: content-type\r\n\
         Connection: close\r\n\
         \r\n{}",
        reply.status,
        reply.body.len(),
        reply.body
    );
    write
        .write_all(response.as_bytes())
        .await
        .map_err(|error| format!("response: {error}"))?;
    write.flush().await.map_err(|error| format!("flush: {error}"))
}

#[cfg(test)]
#[path = "signaling_tests.rs"]
mod tests;
