use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use eidetic::Store;
use netfetcher::{CookieRecord, SameSite};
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
}

impl PersistedCookie {
    fn from_record(r: CookieRecord) -> Self {
        Self {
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

type CookieKey = (String, String, String);

pub(crate) fn last_persisted() -> &'static Mutex<HashMap<CookieKey, PersistedCookie>> {
    static LAST: OnceLock<Mutex<HashMap<CookieKey, PersistedCookie>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn cookie_key_of(c: &PersistedCookie) -> CookieKey {
    (c.domain.clone(), c.path.clone(), c.name.clone())
}

pub(crate) fn cookie_blob_key(persona: PersonaId, key: &CookieKey) -> String {
    let identity = format!("{}\u{0}{}\u{0}{}", key.0, key.1, key.2);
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
    let current: HashMap<CookieKey, PersistedCookie> = session_jar()
        .all_records()
        .into_iter()
        .map(PersistedCookie::from_record)
        .map(|c| (cookie_key_of(&c), c))
        .collect();

    let mut shadow = match last_persisted().lock() {
        Ok(shadow) => shadow,
        Err(_) => return,
    };
    let mut any_failed = false;

    for (key, cookie) in &current {
        if shadow.get(key) == Some(cookie) {
            continue;
        }
        match serde_json::to_vec(cookie) {
            Ok(bytes) => {
                match pollster::block_on(store.put(&cookie_blob_key(persona, key), &bytes)) {
                    Ok(()) => {
                        shadow.insert(key.clone(), cookie.clone());
                    },
                    Err(err) => {
                        tracing::warn!(%err, "cookie persist: save failed");
                        any_failed = true;
                    },
                }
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
        match pollster::block_on(store.delete(&cookie_blob_key(persona, &key))) {
            Ok(_) => {
                shadow.remove(&key);
            },
            Err(err) => {
                tracing::warn!(%err, "cookie persist: delete failed");
                any_failed = true;
            },
        }
    }

    if any_failed {
        COOKIES_DIRTY.store(true, Ordering::Relaxed);
    }
}

pub fn load_cookies(store: &mut dyn Store, persona: PersonaId) {
    let keys = match pollster::block_on(store.list(&cookie_prefix(persona))) {
        Ok(keys) => keys,
        Err(err) => {
            tracing::warn!(%err, "cookie load: iter_keys failed");
            return;
        },
    };
    let mut records = Vec::with_capacity(keys.len());
    let mut shadow = match last_persisted().lock() {
        Ok(shadow) => shadow,
        Err(_) => return,
    };
    for key in keys {
        match pollster::block_on(store.get(&key)) {
            Ok(Some(bytes)) => match serde_json::from_slice::<PersistedCookie>(&bytes) {
                Ok(cookie) => {
                    shadow.insert(cookie_key_of(&cookie), cookie.clone());
                    records.push(cookie.into_record());
                },
                Err(err) => tracing::warn!(%err, "cookie load: deserialize failed"),
            },
            Ok(None) => {},
            Err(err) => tracing::warn!(%err, "cookie load: read failed"),
        }
    }
    drop(shadow);
    session_jar().load_records(records);
}
