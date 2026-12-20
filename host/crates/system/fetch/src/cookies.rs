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
        COOKIES_DIRTY.store(true, Ordering::Relaxed);
    }
}

pub(crate) static COOKIES_DIRTY: AtomicBool = AtomicBool::new(false);

pub fn mark_cookies_dirty() {
    COOKIES_DIRTY.store(true, Ordering::Relaxed);
}

pub fn session_stores() -> &'static Stores {
    static STORES: OnceLock<Stores> = OnceLock::new();
    STORES.get_or_init(|| Stores {
        cookies: Arc::new(SharedJar(session_jar().clone())),
        cache: Arc::new(netfetcher::NoHttpCache),
        hsts: Arc::new(Forgetful),
        alt_svc: Arc::new(Forgetful),
        transport: None,
    })
}

struct Forgetful;

impl netfetcher::HstsStore for Forgetful {
    fn is_secure(&self, _host: &str) -> bool {
        false
    }
    fn record(&self, _host: &str, _max_age_secs: u64, _include_subdomains: bool) {}
}

impl netfetcher::AltSvcStore for Forgetful {
    fn h3_port(&self, _host: &str) -> Option<u16> {
        None
    }
    fn record_h3(&self, _host: &str, _port: u16, _max_age_secs: u64) {}
    fn clear(&self, _host: &str) {}
}

#[cfg(feature = "persona-cookies")]
#[path = "cookies_persist.rs"]
mod persist;
#[cfg(feature = "persona-cookies")]
pub use persist::*;

#[cfg(feature = "flip")]
#[path = "cookies_flip.rs"]
mod flip;
#[cfg(feature = "flip")]
pub use flip::*;
