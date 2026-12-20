use std::io;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use genet_host_api::{ResourceFetchResponse, ResourceFetcher, ResourceRequest, ResourceResponse};
use netfetcher::{
    AltSvcStore, CacheMode, CookieRecord, CookieStore, FetchContext, HstsStore, HttpCache,
    InMemoryAltSvc, InMemoryCookieJar, InMemoryHsts, InMemoryHttpCache, Request, Response,
    SameSiteContext, StoredResponse, Transport,
};
use tokio::runtime::Runtime;
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: u64,
    pub end: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub final_url: String,
    pub content_type: Option<String>,
    pub content_length: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeReply {
    pub bytes: Vec<u8>,
    pub start: u64,
    pub total: u64,
    pub facts: Facts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub bytes: Vec<u8>,
    pub facts: Facts,
}

#[derive(Debug)]
pub enum FetchError {
    BadAddress(String),
    Unreachable(String),
    Status(u16),
    RangeIgnored,
    Changed,
    BadRange(String),
    TooLarge { limit: u64 },
    Body(io::Error),
    Sink(io::Error),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadAddress(why) => write!(f, "bad address: {why}"),
            Self::Unreachable(why) => write!(f, "unreachable: {why}"),
            Self::Status(status) => write!(f, "HTTP {status}"),
            Self::RangeIgnored => f.write_str("the server does not honour byte ranges"),
            Self::Changed => f.write_str("the representation changed"),
            Self::BadRange(why) => write!(f, "bad range reply: {why}"),
            Self::TooLarge { limit } => write!(f, "body exceeds the {limit}-byte limit"),
            Self::Body(error) => write!(f, "body failed: {error}"),
            Self::Sink(error) => write!(f, "sink failed: {error}"),
        }
    }
}

impl std::error::Error for FetchError {}

pub trait Fetch: Send + Sync {
    fn read_request(
        &self,
        _request: &ResourceRequest,
        _limit: u64,
    ) -> Result<ResourceFetchResponse, FetchError> {
        Err(FetchError::BadAddress(
            "rich requests unsupported by this handle".into(),
        ))
    }

    fn read_range(
        &self,
        url: &str,
        range: Range,
        if_range: Option<&str>,
    ) -> Result<RangeReply, FetchError>;

    fn read_all(&self, url: &str, accept: Option<&str>, limit: u64) -> Result<Body, FetchError>;

    fn read_into(
        &self,
        url: &str,
        sink: &mut dyn io::Write,
        limit: Option<u64>,
    ) -> Result<Facts, FetchError>;
}

#[derive(Clone)]
pub struct Stores {
    pub cookies: Arc<dyn CookieStore>,
    pub cache: Arc<dyn HttpCache>,
    pub hsts: Arc<dyn HstsStore>,
    pub alt_svc: Arc<dyn AltSvcStore>,
    pub transport: Option<Arc<dyn Transport>>,
}

impl Stores {
    pub fn in_memory() -> Self {
        Self {
            cookies: Arc::new(InMemoryCookieJar::new()),
            cache: Arc::new(InMemoryHttpCache::new()),
            hsts: Arc::new(InMemoryHsts::new()),
            alt_svc: Arc::new(InMemoryAltSvc::new()),
            transport: None,
        }
    }

    pub fn context(&self) -> FetchContext {
        let mut context = FetchContext::permissive();
        context.cookies = Box::new(Shared(self.cookies.clone()));
        context.cache = Arc::new(Shared(self.cache.clone()));
        context.hsts = Box::new(Shared(self.hsts.clone()));
        context.alt_svc = Box::new(Shared(self.alt_svc.clone()));
        if let Some(transport) = &self.transport {
            context = context.with_transport(transport.clone());
        }
        context
    }
}

struct Shared<T: ?Sized>(Arc<T>);

impl CookieStore for Shared<dyn CookieStore> {
    fn cookies_for(&self, url: &Url, ctx: SameSiteContext) -> Vec<String> {
        self.0.cookies_for(url, ctx)
    }
    fn records_for(&self, url: &Url, ctx: SameSiteContext) -> Vec<CookieRecord> {
        self.0.records_for(url, ctx)
    }
    fn set_cookie(&self, url: &Url, header: &str) {
        self.0.set_cookie(url, header);
    }
}

impl HttpCache for Shared<dyn HttpCache> {
    fn enabled(&self) -> bool {
        self.0.enabled()
    }
    fn get(&self, key: &str) -> Option<StoredResponse> {
        self.0.get(key)
    }
    fn put(&self, key: &str, entry: StoredResponse) {
        self.0.put(key, entry);
    }
}

impl HstsStore for Shared<dyn HstsStore> {
    fn is_secure(&self, host: &str) -> bool {
        self.0.is_secure(host)
    }
    fn record(&self, host: &str, max_age_secs: u64, include_subdomains: bool) {
        self.0.record(host, max_age_secs, include_subdomains);
    }
}

impl AltSvcStore for Shared<dyn AltSvcStore> {
    fn h3_port(&self, host: &str) -> Option<u16> {
        self.0.h3_port(host)
    }
    fn record_h3(&self, host: &str, port: u16, max_age_secs: u64) {
        self.0.record_h3(host, port, max_age_secs);
    }
    fn clear(&self, host: &str) {
        self.0.clear(host);
    }
}

pub struct NetFetch {
    runtime: Arc<Runtime>,
    context: FetchContext,
    patience: Duration,
}

impl NetFetch {
    pub const DEFAULT_PATIENCE: Duration = Duration::from_secs(30);

    pub fn new(stores: &Stores) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("fetch-handle")
            .enable_all()
            .build()?;
        Ok(Self::on(stores, Arc::new(runtime)))
    }

    pub fn on(stores: &Stores, runtime: Arc<Runtime>) -> Self {
        Self {
            runtime,
            context: stores.context(),
            patience: Self::DEFAULT_PATIENCE,
        }
    }

    pub fn with_patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    fn send(&self, request: Request) -> Result<Response, FetchError> {
        self.send_with_timeout(request, self.patience)
    }

    fn send_with_timeout(
        &self,
        request: Request,
        timeout: Duration,
    ) -> Result<Response, FetchError> {
        let response = self
            .runtime
            .block_on(async {
                tokio::time::timeout(timeout, netfetcher::fetch(request, &self.context)).await
            })
            .map_err(|_| FetchError::Unreachable("timed out waiting for a response".into()))?;
        if response.is_network_error() {
            return Err(FetchError::Unreachable("network error".into()));
        }
        Ok(response)
    }

    fn drain(
        &self,
        response: Response,
        limit: Option<u64>,
        take: impl FnMut(&[u8]) -> Result<(), FetchError>,
    ) -> Result<(), FetchError> {
        self.drain_until(response, limit, None, take)
    }

    fn drain_until(
        &self,
        mut response: Response,
        limit: Option<u64>,
        deadline: Option<Instant>,
        mut take: impl FnMut(&[u8]) -> Result<(), FetchError>,
    ) -> Result<(), FetchError> {
        let mut seen = 0_u64;
        loop {
            let timeout = deadline.map_or(self.patience, |deadline| {
                deadline.saturating_duration_since(Instant::now())
            });
            if timeout.is_zero() {
                return Err(FetchError::Body(io::ErrorKind::TimedOut.into()));
            }
            let chunk = self
                .runtime
                .block_on(async { tokio::time::timeout(timeout, response.body.next_chunk()).await })
                .map_err(|_| FetchError::Body(io::ErrorKind::TimedOut.into()))?;
            let Some(chunk) = chunk else { return Ok(()) };
            let chunk = chunk.map_err(FetchError::Body)?;
            seen += chunk.len() as u64;
            if let Some(limit) = limit
                && seen > limit
            {
                return Err(FetchError::TooLarge { limit });
            }
            take(&chunk)?;
        }
    }
}

impl Fetch for NetFetch {
    fn read_request(
        &self,
        request: &ResourceRequest,
        limit: u64,
    ) -> Result<ResourceFetchResponse, FetchError> {
        let deadline = Instant::now()
            .checked_add(self.patience)
            .ok_or_else(|| FetchError::Unreachable("request deadline out of range".into()))?;
        let wire = Request::from_host(request)
            .ok_or_else(|| FetchError::BadAddress("unsupported host request".into()))?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let response = self.send_with_timeout(wire, remaining)?;
        let final_url = response
            .url_list
            .last()
            .map_or_else(|| request.url.clone(), ToString::to_string);
        let content_type = header(&response, "content-type").map(str::to_owned);
        let status = response.status;
        let headers = response.headers.clone();
        let response_type = match response.response_type {
            netfetcher::ResponseType::Basic => "basic",
            netfetcher::ResponseType::Cors => "cors",
            netfetcher::ResponseType::Opaque => "opaque",
            netfetcher::ResponseType::OpaqueRedirect => "opaqueredirect",
            netfetcher::ResponseType::Error => "error",
        }
        .to_owned();
        let redirected = response.url_list.len() > 1;
        let mut bytes = Vec::new();
        self.drain_until(response, Some(limit), Some(deadline), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(ResourceFetchResponse {
            final_url,
            content_type,
            bytes,
            status,
            status_text: String::new(),
            headers,
            response_type,
            redirected,
        })
    }

    fn read_range(
        &self,
        url: &str,
        range: Range,
        if_range: Option<&str>,
    ) -> Result<RangeReply, FetchError> {
        let requested = parse(url)?;
        let mut request = Request::get(requested.clone());
        let span = match range.end {
            Some(end) => format!("bytes={}-{end}", range.start),
            None => format!("bytes={}-", range.start),
        };
        request.headers.push(("range".to_owned(), span));
        if let Some(validator) = if_range {
            request
                .headers
                .push(("if-range".to_owned(), validator.to_owned()));
        }
        request.cache = CacheMode::NoStore;

        let response = self.send(request)?;
        match response.status {
            206 => {},
            200 if if_range.is_some() => return Err(FetchError::Changed),
            200 => return Err(FetchError::RangeIgnored),
            status => return Err(FetchError::Status(status)),
        }
        let (start, end, total) = header(&response, "content-range")
            .and_then(content_range)
            .ok_or_else(|| FetchError::BadRange("missing or malformed Content-Range".into()))?;
        let wanted_end = range.end.map_or(total - 1, |end| end.min(total - 1));
        if start != range.start || end != wanted_end {
            return Err(FetchError::BadRange(format!(
                "asked for {}-{wanted_end}, got {start}-{end}",
                range.start
            )));
        }
        let facts = facts(&response, &requested);
        let expected = end - start + 1;
        let mut bytes = Vec::with_capacity(expected as usize);
        self.drain(response, Some(expected), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        if bytes.len() as u64 != expected {
            return Err(FetchError::Body(io::ErrorKind::UnexpectedEof.into()));
        }
        Ok(RangeReply {
            bytes,
            start,
            total,
            facts,
        })
    }

    fn read_all(&self, url: &str, accept: Option<&str>, limit: u64) -> Result<Body, FetchError> {
        let requested = parse(url)?;
        let mut request = Request::get(requested.clone());
        if let Some(accept) = accept {
            request
                .headers
                .push(("accept".to_owned(), accept.to_owned()));
        }
        let response = self.send(request)?;
        if !(200..300).contains(&response.status) {
            return Err(FetchError::Status(response.status));
        }
        let facts = facts(&response, &requested);
        if facts.content_length.is_some_and(|length| length > limit) {
            return Err(FetchError::TooLarge { limit });
        }
        let mut bytes = Vec::new();
        self.drain(response, Some(limit), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(Body { bytes, facts })
    }

    fn read_into(
        &self,
        url: &str,
        sink: &mut dyn io::Write,
        limit: Option<u64>,
    ) -> Result<Facts, FetchError> {
        let requested = parse(url)?;
        let mut request = Request::get(requested.clone());
        request
            .headers
            .push(("accept-encoding".to_owned(), "identity".to_owned()));
        request.cache = CacheMode::NoStore;
        let response = self.send(request)?;
        if !(200..300).contains(&response.status) {
            return Err(FetchError::Status(response.status));
        }
        let facts = facts(&response, &requested);
        if let (Some(limit), Some(length)) = (limit, facts.content_length)
            && length > limit
        {
            return Err(FetchError::TooLarge { limit });
        }
        self.drain(response, limit, |chunk| {
            sink.write_all(chunk).map_err(FetchError::Sink)
        })?;
        Ok(facts)
    }
}

pub struct Resources<F = NoFallback> {
    fetch: Arc<dyn Fetch>,
    limit: u64,
    fallback: F,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoFallback;

impl ResourceFetcher for NoFallback {
    fn fetch_request(
        &self,
        _request: &genet_host_api::ResourceRequest,
    ) -> Option<genet_host_api::ResourceFetchResponse> {
        None
    }
    fn fetch(&self, _url: &str) -> Option<Vec<u8>> {
        None
    }
}

impl Resources {
    pub const DEFAULT_LIMIT: u64 = 8 * 1024 * 1024;

    pub fn new(fetch: Arc<dyn Fetch>) -> Self {
        Self {
            fetch,
            limit: Self::DEFAULT_LIMIT,
            fallback: NoFallback,
        }
    }
}

impl<F> Resources<F> {
    pub fn with_limit(mut self, limit: u64) -> Self {
        self.limit = limit;
        self
    }

    pub fn with_fallback<G: ResourceFetcher>(self, fallback: G) -> Resources<G> {
        Resources {
            fetch: self.fetch,
            limit: self.limit,
            fallback,
        }
    }
}

impl<F: ResourceFetcher> ResourceFetcher for Resources<F> {
    fn fetch(&self, url: &str) -> Option<Vec<u8>> {
        self.fetch_response(url).map(|response| response.bytes)
    }

    fn fetch_response(&self, url: &str) -> Option<ResourceResponse> {
        if parse(url).is_err() {
            return self.fallback.fetch_response(url);
        }
        let response = self.fetch_request(&ResourceRequest::plain_get(url))?;
        (200..300).contains(&response.status).then(|| {
            let mut legacy = response.into_legacy_response();
            legacy.content_type = legacy
                .content_type
                .map(|value| value.split(';').next().unwrap_or(&value).trim().to_owned());
            legacy
        })
    }

    fn fetch_request(&self, request: &ResourceRequest) -> Option<ResourceFetchResponse> {
        if parse(&request.url).is_err() {
            return self.fallback.fetch_request(request);
        }
        match self.fetch.read_request(request, self.limit) {
            Ok(response) => Some(response),
            Err(error) => {
                tracing::debug!(url = %request.url, %error, "rich resource fetch failed");
                None
            },
        }
    }
}

#[cfg(test)]
#[path = "handle_tests.rs"]
mod tests;

#[path = "handle/response.rs"]
mod response;

use response::parse;

use response::header;

use response::facts;

use response::content_range;
