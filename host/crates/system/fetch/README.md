# mere-fetch

Fetches pages and files for an application over HTTP and the small-web protocols. The
library is called `fetch`.

## Gemini-only loads

The sibling [mere-fetch-gemini](gemini/Cargo.toml) exposes
`mere_fetch_gemini::load` for native hosts without an HTTP client. Run it on a worker thread. Supply a private pin file per
profile, the stop flag, a policy and a reachability check. Each redirect
gets a fresh admission decision. A changed certificate stops the load
before the request. After showing the change and receiving approval,
retry with that exact `Change`. The host discards a superseded worker's
report and chooses a reader for a successful response.

The ordinary `mere-fetch` actor and its feature-off HTTP API stay independent.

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

## Filter lists

`Stores::filter` is asked before every request and before every redirect. `FilterLists`
(feature `filter-lists`) is the filter that follows lists such as EasyList. It keeps the lists
in a folder, downloads new ones, and checks the old ones when they are due.

- `FilterLists::open(folder, stores, changed)` starts a thread that reads and downloads
  lists. `filter()` gives the filter to put into `Stores::filter`. `changed` is called when
  `states()` or `is_checking()` has something new.
- `want(lists, updates)` names the lists to follow. Each one has an address, a name and a
  purpose. The purpose says what a match stops: `Content` stops the parts of a page,
  `Badware` also stops whole pages. A list that is left out stops counting at once. Its file
  is removed the next time the application starts.
- `Updates::WhenDue` checks a list when it says so, or after 5 days if it doesn't say, but
  not more than once an hour. `OnlyNew` downloads only lists that were never downloaded.
  `Never` uses only what is on disk.
- A failed download is tried again after 10 minutes, and the older text stays in use.
  `ListState::failed` says what went wrong.
- A list may include sublists from its own folder or below it. The list and its sublists are
  downloaded together.

No list comes with this crate. The first time an application starts, pages load unfiltered
until the lists have arrived. After that, the first requests wait up to 3 seconds for the lists
to be read from disk.

A page that the filter refuses arrives as `FetchUpdate::RefusedPage`, with the refused
address. It can differ from the page's own address after a redirect. On a handle, a refused
request fails with `FetchError::Refused`.

What the rules mean is described in Genet's
[filter lists crate](https://github.com/merely-made/genet/blob/main/components/filter-lists/README.md).

## Network settings

`network_choice` (feature `network-choice`) turns Mere's `NetworkSettings` into the one choice
that every HTTP request of the process follows, web sockets and downloads included:

- `Network::shared().choose(network_choice(&settings))` puts it into force. Do it before the first
  request and after every change. It closes the connections that are open.
- `read_proxy`, `read_proxy_script` and `read_name_service` say whether a typed address can be
  used. An address in the settings that can't be read stops loads and is named in the reason. It
  never leads to a direct connection.
- The feature `proxy-script` adds the script engine that proxy scripts need. `RUNS_SCRIPTS` says
  whether it is there. Without it a script that someone typed stops loads, and one that the
  computer's settings name is skipped.
- `SystemSettings::now()` says what the computer's own settings name, for a line in a settings
  pane.

Offline mode stops every protocol, except on this computer itself. A page that the cache still
holds is shown, however old it is.

These protocols follow offline mode but no proxy, because their clients dial by themselves:
Gemini, Gopher, Finger, Spartan and the other small-web protocols, `https-blobs` and
`iroh-blobs`. The computer looks up names for them.

The rules behind it are in Genet's
[network settings plan](https://github.com/merely-made/genet/blob/main/design_docs/2026-12-24_network_settings_plan.md).

## When a page can't be loaded

A page that no server answered for arrives as `FetchUpdate::UnreachedPage`. Its `WireError` says
why: offline mode, an unknown name, a silent or refusing server, a certificate, a proxy or its
script. `to_string()` gives a sentence for people. On a handle it is the text of
`FetchError::Unreachable`.

## How a page is asked for

`FetchCommand::Page` says what kind of visit it is:

| `Visit` | Kept answers |
| --- | --- |
| `Open` | used while they are fresh |
| `Reload` | checked with the site first |
| `Return` | used at any age, as Back and Forward should |

Its `asker` says who wants the page. An `Asker` holds the origin and address of the page with
the link, that page's referrer policy, and whether a person clicked. The site hears of it in
`Referer` and the `Sec-Fetch-*` headers, and a link on another site leaves
`SameSite=Strict` cookies at home. `Asker::default()` stands for a page that nobody linked
to, such as one opened again at the start, and `Asker::person()` for an address a person
typed.

`Subresource` and `Favicon` name the page they are for. That page's site decides which part
of the cache they use.

`read_all` on a handle treats the address itself as the visited page. Range reads and
`read_into` never use the cache.
