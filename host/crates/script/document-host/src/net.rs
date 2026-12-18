// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Net-fetch host seam: response type, fetcher trait, origin helpers.

use std::future::Future;
use std::pin::Pin;

/// A response from [`NetFetcher::fetch`] (a clean public mirror of the WIT
/// `net::response`, so an embedder need not name the generated type).
pub struct NetResponse {
    pub status: u32,
    /// The response media type, if the backend reported one (mirrors WIT `content-type`).
    pub content_type: Option<String>,
    pub body: String,
}

/// Whether `url` carries credentials: userinfo (`user:pass@host`) in its authority.
/// `NetFetcher` takes only a URL, so userinfo is the one way a request can carry
/// credentials to the backend; the host refuses such a URL before the backend runs.
pub fn url_carries_credentials(url: &str) -> bool {
    let after = url.split_once("://").map_or(url, |(_, r)| r);
    after
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|authority| authority.contains('@'))
}

/// The host's network backend for `net.fetch` (§11.7-7). document-host stays
/// dependency-light (no netfetcher/errand), so the embedder injects a concrete
/// fetcher at [`DocumentScript::attach`]. `fetch` returns at once and the turn awaits the
/// [`Fetching`]: it runs under an ambient tokio runtime, a script may have several open, and
/// one past [`Quota::fetch_wait`] is dropped, which must cancel it. Do not block in it: the
/// deadline cannot end a blocked thread. The URL is serialized by the parser the origin check
/// read it with; a redirect to another host is the embedder's to check ([`host_in_origins`]).
/// `Err` surfaces to the guest as `result::err`.
///
/// # Uncredentialed by contract (mod projects D8)
///
/// A request from a script carries no credentials and no cookies, ever. The host
/// refuses a URL with userinfo ([`url_carries_credentials`]) before calling `fetch`,
/// and the trait has no other way to carry any. The embedder's duty is the rest: an
/// implementation must not attach cookies from a jar, `Authorization` or proxy
/// credentials, client certificates or any ambient session state, and must not
/// store cookies a response sets. A test fetcher asserts the first half.
pub trait NetFetcher: Send + Sync {
    fn fetch(&self, url: String) -> Fetching;
}

/// A fetch under way.
pub type Fetching = Pin<Box<dyn Future<Output = Result<NetResponse, String>> + Send>>;

/// The normalized host of a URL for the `net` allowlist check: the authority between
/// `://` and the next `/?#`, with userinfo (`user@`) and `:port` stripped, IPv6
/// brackets removed, lowercased. Mirrors the embedder's `host_of`; kept local so
/// document-host stays embedder-agnostic (a shared crate is the longer-term home).
pub(crate) fn net_host_of(url: &str) -> String {
    // With no `://` there is no authority, and an empty host is in no allowlist.
    let after = url.split_once("://").map_or("", |(_, r)| r);
    let authority = after.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split_once(']')
            .map(|(inner, _)| inner)
            .unwrap_or(host_port)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    host.to_ascii_lowercase()
}

/// Whether `url`'s host is in the granted `net` origin allowlist (§E1): an exact host
/// or a `*.suffix` glob. An empty allowlist denies everything (fail-closed).
///
/// Public because the host checks only the URL the script asked for: an embedder whose
/// backend follows redirects owes every later hop the same check. `url` must be as a URL
/// parser serialized it. Raw text can name one host here and another to the parser the
/// backend uses (`http:/evil.test://example.com/`).
pub fn host_in_origins(url: &str, origins: &[String]) -> bool {
    let host = net_host_of(url);
    origins.iter().any(|pattern| {
        let pattern = pattern.to_ascii_lowercase();
        match pattern.strip_prefix("*.") {
            Some(suffix) => host == suffix || host.ends_with(&format!(".{suffix}")),
            None => host == pattern,
        }
    })
}
