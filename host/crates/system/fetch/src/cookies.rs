use super::*;

pub fn session_jar() -> &'static Arc<InMemoryCookieJar> {
    static JAR: OnceLock<Arc<InMemoryCookieJar>> = OnceLock::new();
    JAR.get_or_init(|| Arc::new(InMemoryCookieJar::new()))
}

struct SharedJar(Arc<InMemoryCookieJar>);

impl CookieStore for SharedJar {
    fn cookies_for(&self, url: &url::Url, ctx: SameSiteContext) -> Vec<String> {
        self.0.cookies_for(url, ctx)
    }
    fn records_for(&self, url: &url::Url, ctx: SameSiteContext) -> Vec<CookieRecord> {
        self.0.records_for(url, ctx)
    }
    fn set_cookie(&self, url: &url::Url, set_cookie_header: &str) {
        self.0.set_cookie(url, set_cookie_header);
        mark_cookies_dirty();
    }
    fn forget_site(&self, domain: &str) {
        self.0.forget_site(domain);
        mark_cookies_dirty();
    }
    fn clear(&self) {
        self.0.clear();
        mark_cookies_dirty();
    }
}

pub(crate) static COOKIES_DIRTY: AtomicBool = AtomicBool::new(false);
static COOKIE_CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn mark_cookies_dirty() {
    COOKIE_CHANGES.fetch_add(1, Ordering::Relaxed);
    COOKIES_DIRTY.store(true, Ordering::Relaxed);
}

pub fn cookie_changes() -> u64 {
    COOKIE_CHANGES.load(Ordering::Relaxed)
}

pub fn remove_cookie(cookie: &CookieId) -> bool {
    let removed = session_jar().remove(cookie);
    if removed {
        mark_cookies_dirty();
    }
    removed
}

pub fn session_stores() -> &'static Stores {
    static STORES: OnceLock<Stores> = OnceLock::new();
    STORES.get_or_init(|| Stores {
        cookies: Arc::new(SharedJar(session_jar().clone())),
        third_party_cookies: false,
        cache: Arc::new(netfetcher::NoHttpCache),
        hsts: Arc::new(netfetcher::InMemoryHsts::new()),
        alt_svc: Arc::new(netfetcher::InMemoryAltSvc::new()),
        transport: None,
        filter: Arc::new(netfetcher::NoFilter),
    })
}

#[cfg(feature = "persona-cookies")]
#[path = "cookies_persist.rs"]
mod persist;
#[cfg(feature = "persona-cookies")]
pub use persist::*;
