# mere-fetch

Fetches pages and files for an application over HTTP and the small-web protocols. The
library is called `fetch`.

## What requests share

`Stores` holds the cookies, the page cache, the list of HTTPS-only sites and the HTTP/3
offers. Every request made with the same `Stores` uses the same ones, the page engines'
requests included: they take `Stores::context()`.

- `session_stores()` belongs to the running session. It has the session's cookies, which
  `persist_cookies` saves for a persona, and it keeps no page cache.
- `PageCache::open(folder, limit)` keeps pages and HTTP/3 offers in a folder.
  `PageCache::stores()` gives the session's stores with both. A limit of 0 turns the cache off
  and empties it. Call `save()` before the application ends.
- `Stores::clear()` empties all four. `Stores::forget_site(domain)` removes what belongs to
  one site and its subdomains.
- `NetworkWatch` (feature `network-watch`) reports when the computer moves to another
  network. Tell `Stores::network_changed()`, so that HTTP/3 offers made on the old network
  are dropped.

`third_party_cookies` is off: a picture or style from another site than the one being
visited gets no cookies and can't set any.

The cache follows RFC 9111 and is split by the site being visited. The rules are in Genet's
[page cache plan](https://github.com/merely-made/genet/blob/main/design_docs/2026-12-23_page_cache_plan.md).

## How a page is asked for

`FetchCommand::Page` says what kind of visit it is:

| `Visit` | Kept answers |
| --- | --- |
| `Open` | used while they are fresh |
| `Reload` | checked with the site first |
| `Return` | used at any age, as Back and Forward should |

`Subresource` and `Favicon` name the page they are for. That page's site decides which part
of the cache they use.

`read_all` on a handle treats the address itself as the visited page. Range reads and
`read_into` never use the cache.
