use netfetcher::{CookieStore, SameSite, SameSiteContext};

use super::session_jar;

pub fn session_cookies_for(url: &str) -> Vec<inker::flip::api::Cookie> {
    let Ok(parsed) = url::Url::parse(url) else {
        return Vec::new();
    };
    session_jar()
        .records_for(&parsed, SameSiteContext::same_site())
        .into_iter()
        .map(|r| inker::flip::api::Cookie {
            name: r.name,
            value: r.value,
            domain: r.domain,
            path: r.path,
            secure: r.secure,
            http_only: r.http_only,
            same_site: r.same_site.map(map_same_site),
            expires: r.expires,
            partitioned: false,
        })
        .collect()
}

pub(crate) fn map_same_site(same_site: SameSite) -> inker::flip::api::SameSite {
    match same_site {
        SameSite::Strict => inker::flip::api::SameSite::Strict,
        SameSite::Lax => inker::flip::api::SameSite::Lax,
        SameSite::None => inker::flip::api::SameSite::None,
    }
}
