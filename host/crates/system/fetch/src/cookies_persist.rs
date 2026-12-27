use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use eidetic::Store;
use netfetcher::{CookieRecord, InMemoryCookieJar, SameSite};
use pandect::PersonaId;
use serde::{Deserialize, Serialize};

use super::{COOKIES_DIRTY, session_jar};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct PersistedCookie {
    name: String,
    value: String,
    domain: String,
    host_only: bool,
    path: String,
    secure: bool,
    http_only: bool,
    same_site: Option<u8>,
    expires: Option<f64>,
    #[serde(default)]
    place: u64,
}

impl PersistedCookie {
    fn from_record(r: CookieRecord, place: u64) -> Self {
        Self {
            place,
            name: r.name,
            value: r.value,
            domain: r.domain,
            host_only: r.host_only,
            path: r.path,
            secure: r.secure,
            http_only: r.http_only,
            same_site: r.same_site.map(|s| match s {
                SameSite::Strict => 0,
                SameSite::Lax => 1,
                SameSite::None => 2,
            }),
            expires: r.expires,
        }
    }

    fn into_record(self) -> CookieRecord {
        CookieRecord {
            name: self.name,
            value: self.value,
            domain: self.domain,
            host_only: self.host_only,
            path: self.path,
            secure: self.secure,
            http_only: self.http_only,
            same_site: match self.same_site {
                Some(0) => Some(SameSite::Strict),
                Some(1) => Some(SameSite::Lax),
                Some(2) => Some(SameSite::None),
                _ => None,
            },
            expires: self.expires,
        }
    }
}

type CookieKey = (String, String, String, bool);

pub(crate) struct SavedCookie {
    blob_key: String,
    cookie: PersistedCookie,
}

pub(crate) fn last_persisted() -> &'static Mutex<HashMap<CookieKey, SavedCookie>> {
    static LAST: OnceLock<Mutex<HashMap<CookieKey, SavedCookie>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cookie_key_of(c: &PersistedCookie) -> CookieKey {
    (
        c.domain.clone(),
        c.path.clone(),
        c.name.clone(),
        c.host_only,
    )
}

pub(crate) fn cookie_blob_key(persona: PersonaId, key: &CookieKey) -> String {
    let scope = if key.3 { "host" } else { "domain" };
    let identity = format!("{}\u{0}{}\u{0}{}\u{0}{scope}", key.0, key.1, key.2);
    let hex: String = identity.bytes().map(|b| format!("{b:02x}")).collect();
    format!("{}{hex}", cookie_prefix(persona))
}

pub(crate) fn cookie_prefix(persona: PersonaId) -> String {
    format!("cookies/{}/", persona.0)
}

pub fn persist_cookies(store: &mut dyn Store, persona: PersonaId) {
    if !COOKIES_DIRTY.swap(false, Ordering::Relaxed) {
        return;
    }
    let mut shadow = match last_persisted().lock() {
        Ok(shadow) => shadow,
        Err(_) => return,
    };
    if !save_jar(session_jar(), &mut shadow, store, persona) {
        COOKIES_DIRTY.store(true, Ordering::Relaxed);
    }
}

fn save_jar(
    jar: &InMemoryCookieJar,
    shadow: &mut HashMap<CookieKey, SavedCookie>,
    store: &mut dyn Store,
    persona: PersonaId,
) -> bool {
    let mut last_place = 0;
    let current: HashMap<CookieKey, PersistedCookie> = jar
        .all_records()
        .into_iter()
        .map(|record| {
            let mut cookie = PersistedCookie::from_record(record, last_place + 1);
            let key = cookie_key_of(&cookie);
            if let Some(saved) = shadow.get(&key) {
                cookie.place = cookie.place.max(saved.cookie.place);
            }
            last_place = cookie.place;
            (key, cookie)
        })
        .collect();
    let mut any_failed = false;

    for (key, cookie) in &current {
        let saved = shadow.get(key);
        if saved.is_some_and(|saved| saved.cookie == *cookie) {
            continue;
        }
        let blob_key = saved.map_or_else(
            || cookie_blob_key(persona, key),
            |saved| saved.blob_key.clone(),
        );
        match serde_json::to_vec(cookie) {
            Ok(bytes) => match pollster::block_on(store.put(&blob_key, &bytes)) {
                Ok(()) => {
                    let cookie = cookie.clone();
                    shadow.insert(key.clone(), SavedCookie { blob_key, cookie });
                },
                Err(err) => {
                    tracing::warn!(%err, "cookie persist: save failed");
                    any_failed = true;
                },
            },
            Err(err) => {
                tracing::warn!(%err, "cookie persist: serialize failed");
                any_failed = true;
            },
        }
    }

    let removed: Vec<CookieKey> = shadow
        .keys()
        .filter(|k| !current.contains_key(*k))
        .cloned()
        .collect();
    for key in removed {
        match pollster::block_on(store.delete(&shadow[&key].blob_key)) {
            Ok(_) => {
                shadow.remove(&key);
            },
            Err(err) => {
                tracing::warn!(%err, "cookie persist: delete failed");
                any_failed = true;
            },
        }
    }

    !any_failed
}

pub fn load_cookies(store: &mut dyn Store, persona: PersonaId) {
    if let Ok(mut shadow) = last_persisted().lock() {
        load_jar(session_jar(), &mut shadow, store, persona);
    }
}

fn load_jar(
    jar: &InMemoryCookieJar,
    shadow: &mut HashMap<CookieKey, SavedCookie>,
    store: &mut dyn Store,
    persona: PersonaId,
) {
    let keys = match pollster::block_on(store.list(&cookie_prefix(persona))) {
        Ok(keys) => keys,
        Err(err) => {
            tracing::warn!(%err, "cookie load: iter_keys failed");
            return;
        },
    };
    let mut cookies = Vec::with_capacity(keys.len());
    for key in keys {
        match pollster::block_on(store.get(&key)) {
            Ok(Some(bytes)) => match serde_json::from_slice::<PersistedCookie>(&bytes) {
                Ok(cookie) => {
                    cookies.push(cookie.clone());
                    let blob_key = key;
                    shadow.insert(cookie_key_of(&cookie), SavedCookie { blob_key, cookie });
                },
                Err(err) => tracing::warn!(%err, "cookie load: deserialize failed"),
            },
            Ok(None) => {},
            Err(err) => tracing::warn!(%err, "cookie load: read failed"),
        }
    }
    cookies.sort_by_key(|cookie| cookie.place);
    jar.load_records(cookies.into_iter().map(PersistedCookie::into_record));
}

#[cfg(test)]
#[path = "cookies_persist_tests.rs"]
mod tests;
