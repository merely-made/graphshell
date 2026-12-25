use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use netfetcher::{CookieId, CookieRecord, CookieStore, InMemoryCookieJar, SameSiteContext};
use page::do_fetch_ua_with_context;
use page_load::HttpDocumentResponse;
use zeroize::Zeroizing;

#[cfg(feature = "smolweb")]
pub use errand::TofuStore as SmolwebTofuStore;

#[cfg(all(feature = "kept-page", not(target_arch = "wasm32")))]
mod kept_page;
#[cfg(all(feature = "kept-page", not(target_arch = "wasm32")))]
pub use kept_page::capture_kept_page;

mod policy;
pub use policy::{ClientFetchPolicy, SmolwebHopAdmission};
#[cfg(feature = "smolweb")]
use policy::admit_smolweb_hop;

const PAGE_BODY_CAP: usize = 64 * 1024 * 1024;

pub use page_load::{
    FetchFailure, FetchOutcome, FetchRequestId, Fetched, PageProgress, next_fetch_request_id,
};

pub enum SmolwebSubmission {
    Titan {
        url: String,
        body: Vec<u8>,
        mime: String,
        token: Option<String>,
        identity: Option<GeminiClientIdentity>,
    },
    Spartan {
        url: String,
        body: Vec<u8>,
    },
}

impl SmolwebSubmission {
    pub fn url(&self) -> &str {
        match self {
            Self::Titan { url, .. } | Self::Spartan { url, .. } => url,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmissionAnswer {
    Success(Fetched),
    Redirect(String),
}

pub struct SubmissionOutcome {
    pub request: u64,
    pub url: String,
    pub result: Result<SubmissionAnswer, FetchFailure>,
}

pub struct SubresourceOutcome {
    pub url: String,
    pub result: Result<Vec<u8>, String>,
}

#[derive(Clone)]
pub struct GeminiClientIdentity {
    host: String,
    port: u16,
    certificate_der: Arc<[u8]>,
    private_key_pkcs8_der: Arc<Zeroizing<Vec<u8>>>,
}

impl std::fmt::Debug for GeminiClientIdentity {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GeminiClientIdentity")
            .field("origin", &self.origin())
            .field("certificate", &"[redacted]")
            .field("private_key", &"[redacted]")
            .finish()
    }
}

impl PartialEq for GeminiClientIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.host == other.host
            && self.port == other.port
            && self.certificate_der.as_ref() == other.certificate_der.as_ref()
            && self.private_key_pkcs8_der.as_slice() == other.private_key_pkcs8_der.as_slice()
    }
}

impl Eq for GeminiClientIdentity {}

impl GeminiClientIdentity {
    pub fn new(
        capsule_url: &str,
        certificate_der: Vec<u8>,
        private_key_pkcs8_der: Vec<u8>,
    ) -> Result<Self, String> {
        let url = url::Url::parse(capsule_url).map_err(|error| error.to_string())?;
        if !matches!(url.scheme(), "gemini" | "titan") {
            return Err(
                "Gemini-family client identity requires a gemini:// or titan:// capsule"
                    .to_string(),
            );
        }
        let host = url
            .host_str()
            .ok_or_else(|| "Gemini capsule has no host".to_string())?
            .to_ascii_lowercase();
        if certificate_der.is_empty() || private_key_pkcs8_der.is_empty() {
            return Err("Gemini client identity material is empty".to_string());
        }
        Ok(Self {
            host,
            port: url.port().unwrap_or(1965),
            certificate_der: Arc::from(certificate_der),
            private_key_pkcs8_der: Arc::new(Zeroizing::new(private_key_pkcs8_der)),
        })
    }

    pub fn origin(&self) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == 1965 {
            format!("gemini://{host}")
        } else {
            format!("gemini://{host}:{}", self.port)
        }
    }

    pub fn certificate_der(&self) -> &[u8] {
        self.certificate_der.as_ref()
    }

    #[cfg(feature = "smolweb")]
    fn applies_to(&self, url: &url::Url) -> bool {
        matches!(url.scheme(), "gemini" | "titan")
            && url
                .host_str()
                .is_some_and(|host| host.eq_ignore_ascii_case(&self.host))
            && url.port().unwrap_or(1965) == self.port
    }

    #[cfg(feature = "smolweb")]
    fn errand_view(&self) -> errand::GeminiClientIdentity<'_> {
        errand::GeminiClientIdentity {
            certificate_der: self.certificate_der.as_ref(),
            private_key_pkcs8_der: self.private_key_pkcs8_der.as_slice(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ContentState {
    Loading,
    Ready(Fetched),
    Failed(String),
}

impl ContentState {
    pub fn tag(state: Option<&ContentState>) -> u8 {
        match state {
            None => 0,
            Some(ContentState::Loading) => 1,
            Some(ContentState::Ready(_)) => 2,
            Some(ContentState::Failed(_)) => 3,
        }
    }
}

pub fn is_fetchable(url: &str) -> bool {
    #[cfg(feature = "peer-editions")]
    if peer::is_address(url) { return true; }
    match scheme_of(url) {
        Some(scheme) => scheme == "http" || scheme == "https" || is_smolweb(url),
        None => false,
    }
}

fn is_smolweb(url: &str) -> bool {
    #[cfg(feature = "smolweb")]
    return scheme_of(url).and_then(errand::Scheme::parse).is_some();
    #[cfg(not(feature = "smolweb"))]
    return {
        let _ = url;
        false
    };
}

fn scheme_of(url: &str) -> Option<&str> {
    url.split_once("://").map(|(scheme, _)| scheme)
}

#[cfg(feature = "actor")]
pub enum FetchCommand {
    Page {
        request: FetchRequestId,
        url: String,
        identity: Option<GeminiClientIdentity>,
        visit: Visit,
    },
    CancelPage { request: FetchRequestId },
    Subresource {
        url: String,
        page: String,
    },
    Favicon {
        request: FetchRequestId,
        url: String,
        page: String,
    },
    Submit {
        request: u64,
        submission: SmolwebSubmission,
    },
}

#[cfg(feature = "actor")]
pub enum FetchUpdate {
    #[cfg(feature = "peer-editions")]
    PeerAssets { request: FetchRequestId, url: String, assets: std::sync::Arc<peer::PeerAssets> },
    PageProgress(PageProgress),
    Page(FetchOutcome),
    ErrorPage(ErrorPage),
    RefusedPage(RefusedPage),
    Subresource(SubresourceOutcome),
    Favicon(FaviconOutcome),
    Submission(SubmissionOutcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorPage {
    pub request: FetchRequestId,
    pub url: String,
    pub status: u16,
    pub page: Fetched,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedPage {
    pub request: FetchRequestId,
    pub url: String,
    pub refused: String,
}

pub struct FaviconOutcome {
    pub request: FetchRequestId,
    pub result: Result<Vec<u8>, String>,
}

#[cfg(feature = "actor")]
mod actor;
#[cfg(feature = "actor")]
pub use actor::{
    FetchActor, FetchActorPolicy, FetchActorReport, spawn_fetcher, spawn_fetcher_with,
    spawn_fetcher_with_admission, spawn_fetcher_with_hop_admission, spawn_fetcher_with_policy,
};

#[cfg(feature = "smolweb")]
pub fn install_in_memory_smolweb_tofu() {
    install_smolweb_tofu(Arc::new(errand::InMemoryTofu::new()));
}

#[cfg(feature = "smolweb")]
pub fn install_smolweb_tofu(store: Arc<dyn SmolwebTofuStore>) {
    errand::set_trust_store(store);
}

pub async fn fetch_page_crawler(url: &str) -> Result<Fetched, String> {
    fetch_page_crawler_with_policy(url, ClientFetchPolicy::default()).await
}

pub async fn fetch_page_crawler_with_policy(
    url: &str,
    policy: ClientFetchPolicy,
) -> Result<Fetched, String> {
    policy.validate()?;
    preflight_read(url).map_err(|error| error.to_string())?;
    if is_smolweb(url) {
        return fetch_page_with_policy(url, policy).await;
    }
    let cx = session_stores()
        .context()
        .with_redirect_limit(policy.max_http_redirects);
    tokio::time::timeout(
        policy.timeout,
        do_fetch_ua_with_context(url, policy.max_page_bytes, Some(CRAWLER_USER_AGENT), &cx),
    )
    .await
    .map_err(|_| request_timeout_message(policy.timeout))?
}

mod cookies;
pub use cookies::*;

mod visit;
pub use visit::Visit;

#[cfg(not(target_arch = "wasm32"))]
mod page_cache;
#[cfg(not(target_arch = "wasm32"))]
pub use page_cache::PageCache;

#[cfg(all(feature = "filter-lists", not(target_arch = "wasm32")))]
mod lists;
#[cfg(all(feature = "filter-lists", not(target_arch = "wasm32")))]
pub use lists::{
    Blocked, FilterLists, Hit, ListFacts, ListFilter, ListState, PageReport, Purpose, Updates,
    WantedList,
};

#[cfg(all(feature = "network-watch", not(target_arch = "wasm32")))]
mod network_watch;
#[cfg(all(feature = "network-watch", not(target_arch = "wasm32")))]
pub use network_watch::NetworkWatch;

mod handle;
pub use handle::{
    Body, Facts, Fetch, FetchError, NetFetch, NoFallback, Range, RangeReply, Resources, Stores,
};

async fn read_capped(
    mut body: netfetcher::ResponseBody,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = body.next_chunk().await {
        let chunk = chunk.map_err(|e| format!("read error: {e}"))?;
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("response exceeds the {max_bytes}-byte cap"));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

pub const CRAWLER_USER_AGENT: &str =
    "Mozilla/5.0 (compatible; merebot/0.1; +https://mere.computer/bot)";

enum PageAnswer {
    Page(Fetched),
    Error { status: u16, page: Fetched },
    Refused(url::Url),
}

impl PageAnswer {
    fn page(self) -> Result<Fetched, String> {
        match self {
            Self::Page(page) => Ok(page),
            Self::Error { status, .. } => Err(format!("HTTP {status}")),
            Self::Refused(url) => Err(FetchError::Refused(url.into()).to_string()),
        }
    }
}

async fn do_fetch_ua_with_context_observed<F>(
    url: &str,
    max_bytes: usize,
    user_agent: Option<&str>,
    cx: &netfetcher::FetchContext,
    on_complete: F,
) -> Result<Fetched, String>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    let answer = http_answer(
        url,
        Visit::Open,
        max_bytes,
        user_agent,
        cx,
        false,
        on_complete,
    );
    answer.await?.page()
}

async fn http_answer<F>(
    url: &str,
    visit: Visit,
    max_bytes: usize,
    user_agent: Option<&str>,
    cx: &netfetcher::FetchContext,
    error_pages: bool,
    mut on_complete: F,
) -> Result<PageAnswer, String>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    let parsed = url::Url::parse(url).map_err(|e| format!("bad URL: {e}"))?;
    let mut request = visit::page_request(parsed, visit);
    if let Some(ua) = user_agent {
        request
            .headers
            .push(("user-agent".to_owned(), ua.to_owned()));
    }
    let response = netfetcher::fetch(request, cx).await;
    if let Some(refused) = response.filtered {
        return Ok(PageAnswer::Refused(refused));
    }
    if response.is_network_error() {
        return Err("network error".to_string());
    }
    let status = response.status;
    let error = !(200..300).contains(&status);
    if error && !error_pages {
        return Err(format!("HTTP {status}"));
    }
    let content_type = response
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone());
    let content_disposition = response
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-disposition"))
        .map(|(_, v)| v.clone());
    let final_url = response.url_list.last();
    let bytes = read_capped(response.body, max_bytes).await?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    let fetched = Fetched {
        content_type,
        content_disposition,
        bytes,
        body,
        http_response: final_url
            .map(|url| HttpDocumentResponse::new(url.as_str(), response.headers)),
    };
    let download = page_load::is_download_response(&fetched);
    if error {
        if download || fetched.bytes.trim_ascii().is_empty() {
            return Err(format!("HTTP {status}"));
        }
        return Ok(PageAnswer::Error {
            status,
            page: fetched,
        });
    }
    if !download && let Some(final_url) = final_url {
        on_complete(final_url, fetched.content_type.as_deref(), &fetched.bytes);
    }
    Ok(PageAnswer::Page(fetched))
}

#[cfg(feature = "actor")]
async fn fetch_bytes(
    url: &str,
    page: &str,
    stores: &Stores,
    policy: ClientFetchPolicy,
    hop_admission: Option<&SmolwebHopAdmission>,
) -> Result<Vec<u8>, String> {
    policy.validate()?;
    preflight_read(url).map_err(|error| error.to_string())?;
    let operation = async {
        #[cfg(not(feature = "smolweb"))]
        let _ = hop_admission;
        #[cfg(feature = "smolweb")]
        if is_smolweb(url) {
            let (_final_url, response) = smolweb_fetch_response(
                url,
                None,
                policy.max_subresource_bytes,
                policy,
                hop_admission,
                &mut |_, _, _| {},
            )
            .await
            .map_err(|error| error.to_string())?;
            if response.body.len() > policy.max_subresource_bytes {
                return Err(format!(
                    "response exceeds the {}-byte cap",
                    policy.max_subresource_bytes
                ));
            }
            return Ok(response.body);
        }

        let request = visit::image_request(url, page).ok_or_else(|| "bad URL".to_string())?;
        let cx = stores
            .context()
            .with_redirect_limit(policy.max_http_redirects);
        let response = netfetcher::fetch(request, &cx).await;
        let status = response.internal_status();
        if response.is_network_error() || !(200..300).contains(&status) {
            return Err(format!("subresource request failed ({status})"));
        }
        read_capped(response.body, policy.max_subresource_bytes).await
    };
    tokio::time::timeout(policy.timeout, operation)
        .await
        .map_err(|_| request_timeout_message(policy.timeout))?
}

#[cfg(all(test, feature = "smolweb", feature = "actor"))]
mod tests;

#[cfg(all(
    test,
    feature = "smolweb",
    feature = "actor",
    not(target_arch = "wasm32")
))]
mod client_limits_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "http_progress_tests.rs"]
mod http_progress_tests;

#[cfg(all(feature = "https-blobs", not(target_arch = "wasm32")))]
pub mod https_blob;
#[cfg(all(feature = "iroh-blobs", not(target_arch = "wasm32")))]
pub mod iroh_blob;

pub mod crawler;

#[cfg(feature = "engine-profiles")]
pub mod engine_profile;

#[cfg(all(feature = "fleece-crawl", not(target_arch = "wasm32")))]
pub mod fleece_crawl;

#[path = "submission.rs"]
mod submission;

#[cfg(all(feature = "smolweb", feature = "actor"))]
use submission::submit_smolweb;

#[cfg(all(test, feature = "smolweb", feature = "actor"))]
use submission::smolweb_submission_answer;

#[path = "page.rs"]
mod page;

pub use page::fetch_page;

pub use page::fetch_page_capped;

pub use page::fetch_page_with_policy;

#[cfg(feature = "actor")]
use page::fetch_answer;

#[cfg(all(test, feature = "smolweb", feature = "actor"))]
use page::fetch_page_interactive_capped;

use page::request_timeout_message;

use page::preflight_read;

#[cfg(feature = "smolweb")]
use page::admit_smolweb_read;

#[cfg(all(test, feature = "smolweb"))]
use page::url_without_query;

pub use page::fetch_page_anonymous_capped;

pub use page::fetch_page_anonymous_with_policy;

#[path = "smolweb_response.rs"]
mod smolweb_response;

#[cfg(feature = "smolweb")]
use smolweb_response::smolweb_fetch;

#[cfg(feature = "smolweb")]
use smolweb_response::smolweb_fetch_response;

#[cfg(feature = "smolweb")]
use smolweb_response::smolweb_transport_failure;

#[cfg(feature = "smolweb")]
use smolweb_response::smolweb_input_failure;

#[cfg(feature = "smolweb")]
use smolweb_response::smolweb_content_type;

#[cfg(feature = "peer-editions")]
pub mod peer;
