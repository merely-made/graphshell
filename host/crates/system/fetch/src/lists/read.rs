use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use filter_lists::{included, including, place_beside};
use futures_util::future::LocalBoxFuture;
use netfetcher::{CacheMode, Credentials, FetchContext, NoFilter, NoHttpCache, Request};
use url::Url;

use super::shelf::Held;
use crate::{Stores, read_capped};

const MOST_BYTES: usize = 32 * 1024 * 1024;
const MOST_PARTS: usize = 64;
const DEEPEST: usize = 3;
const PATIENCE: Duration = Duration::from_mins(1);

pub(super) struct Reader {
    context: FetchContext,
}

pub(super) enum Reading {
    Same,
    New(Fresh),
}

pub(super) struct Fresh {
    pub(super) text: String,
    pub(super) etag: Option<String>,
    pub(super) last_modified: Option<String>,
}

impl Reader {
    pub(super) fn new(stores: &Stores) -> Self {
        let stores = Stores {
            cache: Arc::new(NoHttpCache),
            filter: Arc::new(NoFilter),
            ..stores.without_cookies()
        };
        Self {
            context: stores.context(),
        }
    }

    pub(super) async fn read(&self, address: &str, held: Option<&Held>) -> Result<Reading, String> {
        let place = Url::parse(address).map_err(|error| error.to_string())?;
        let read = async {
            let Some(mut fresh) = self.ask(&place, held).await? else {
                return Ok(Reading::Same);
            };
            let parts = Cell::new(0);
            let whole = self.whole(&place, &fresh.text, &parts, 0).await?;
            if parts.get() > 0 {
                fresh.etag = None;
                fresh.last_modified = None;
            }
            fresh.text = whole;
            Ok(Reading::New(fresh))
        };
        tokio::time::timeout(PATIENCE, read)
            .await
            .map_err(|_| "the site took too long".to_owned())?
    }

    fn whole<'a>(
        &'a self,
        place: &'a Url,
        text: &'a str,
        parts: &'a Cell<usize>,
        depth: usize,
    ) -> LocalBoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let mut sublists = HashMap::new();
            for name in included(text) {
                let Some(beside) = place_beside(place, name) else {
                    continue;
                };
                if sublists.contains_key(name) || depth == DEEPEST || parts.get() == MOST_PARTS {
                    continue;
                }
                parts.set(parts.get() + 1);
                let part = self
                    .ask(&beside, None)
                    .await
                    .map_err(|why| format!("{name}: {why}"))?;
                let part = part.map(|fresh| fresh.text).unwrap_or_default();
                let part = self.whole(&beside, &part, parts, depth + 1).await?;
                sublists.insert(name, part);
            }
            Ok(including(text, |name| sublists.get(name).cloned()))
        })
    }

    async fn ask(&self, place: &Url, held: Option<&Held>) -> Result<Option<Fresh>, String> {
        let mut request = Request::get(place.clone());
        request.cache = CacheMode::NoStore;
        request.credentials = Credentials::Omit;
        let conditions = held.into_iter().flat_map(|held| {
            [
                ("if-none-match", &held.etag),
                ("if-modified-since", &held.last_modified),
            ]
        });
        for (name, value) in conditions {
            if let Some(value) = value {
                request.headers.push((name.to_owned(), value.clone()));
            }
        }
        let conditional = !request.headers.is_empty();
        let response = netfetcher::fetch(request, &self.context).await;
        if let Some(why) = response.unreached {
            return Err(why.to_string());
        }
        if response.is_network_error() {
            return Err("the site couldn't be reached".to_owned());
        }
        match response.status {
            304 if conditional => return Ok(None),
            200 => {},
            status => return Err(format!("the site answered with HTTP {status}")),
        }
        let header = |wanted: &str| {
            let mut headers = response.headers.iter();
            headers
                .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.clone())
        };
        let (etag, last_modified) = (header("etag"), header("last-modified"));
        let bytes = read_capped(response.body, MOST_BYTES).await?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let start = text.trim_start_matches('\u{feff}').trim_start();
        if start.is_empty() || start.starts_with('<') {
            return Err("there is no filter list at this address".to_owned());
        }
        Ok(Some(Fresh {
            text,
            etag,
            last_modified,
        }))
    }
}
