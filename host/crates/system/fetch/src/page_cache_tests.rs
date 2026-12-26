use std::sync::Arc;

use mockito::{Mock, Server, ServerGuard};
use netfetcher::{InMemoryCookieJar, InMemoryHsts};
use tempfile::TempDir;

use super::*;
use crate::visit::{PageAsk, image_request};
use crate::{Asker, ClientFetchPolicy, Visit, fetch_page_interactive_capped};

fn stores(cache: &PageCache) -> Stores {
    Stores {
        cookies: Arc::new(InMemoryCookieJar::new()),
        hsts: Arc::new(InMemoryHsts::new()),
        ..cache.stores()
    }
}

fn open(folder: &TempDir) -> PageCache {
    PageCache::open(folder.path(), PageCache::DEFAULT_LIMIT).unwrap()
}

async fn served(server: &mut ServerGuard, path: &str, kept: &str, times: usize) -> Mock {
    server
        .mock("GET", path)
        .with_header("content-type", "text/html")
        .with_header("cache-control", kept)
        .with_header("etag", "\"one\"")
        .with_body("kept page")
        .expect(times)
        .create_async()
        .await
}

async fn unchanged(server: &mut ServerGuard, path: &str, times: usize) -> Mock {
    server
        .mock("GET", path)
        .match_header("if-none-match", "\"one\"")
        .with_status(304)
        .expect(times)
        .create_async()
        .await
}

async fn visit(url: &str, visit: Visit, stores: &Stores) -> String {
    let asker = &Asker::default();
    let request = PageAsk { url, visit, asker }.request().unwrap();
    let response = netfetcher::fetch(request, &stores.context()).await;
    assert_eq!(response.status, 200);
    String::from_utf8(response.bytes().await.unwrap().to_vec()).unwrap()
}

#[tokio::test]
async fn a_page_opened_again_after_a_restart_comes_from_the_disk() {
    let mut server = Server::new_async().await;
    let first = served(&mut server, "/page", "max-age=600", 1).await;
    let url = format!("{}/page", server.url());
    let folder = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let cache = open(&folder);
        let page = fetch_page_interactive_capped(
            &url,
            1024,
            None,
            &stores(&cache),
            ClientFetchPolicy::default(),
            None,
            |_, _, _| {},
        )
        .await
        .unwrap();
        assert_eq!(page.body, "kept page");
        cache.save().unwrap();
    }
    first.assert_async().await;
}

#[tokio::test]
async fn a_reload_asks_the_site_and_a_return_does_not() {
    let mut server = Server::new_async().await;
    let first = served(&mut server, "/fresh", "max-age=600", 1).await;
    let stale = served(&mut server, "/stale", "max-age=0", 1).await;
    let folder = tempfile::tempdir().unwrap();
    let stores = stores(&open(&folder));
    let [fresh_url, stale_url] = ["/fresh", "/stale"].map(|path| server.url() + path);
    for url in [&fresh_url, &stale_url] {
        visit(url, Visit::Open, &stores).await;
        assert_eq!(visit(url, Visit::Return, &stores).await, "kept page");
    }
    first.assert_async().await;
    stale.assert_async().await;

    let asked = unchanged(&mut server, "/fresh", 1).await;
    let asked_about_stale = unchanged(&mut server, "/stale", 1).await;
    assert_eq!(visit(&fresh_url, Visit::Open, &stores).await, "kept page");
    assert_eq!(visit(&fresh_url, Visit::Reload, &stores).await, "kept page");
    assert_eq!(visit(&stale_url, Visit::Open, &stores).await, "kept page");
    asked.assert_async().await;
    asked_about_stale.assert_async().await;
}

#[tokio::test]
async fn an_icon_is_fetched_once_for_each_visited_site() {
    let mut server = Server::new_async().await;
    let icon = served(&mut server, "/icon", "max-age=600", 2).await;
    let url = format!("{}/icon", server.url());
    let folder = tempfile::tempdir().unwrap();
    let context = stores(&open(&folder)).context();
    for page in [
        "http://one.example/",
        "http://two.example/",
        "http://www.one.example/other",
    ] {
        let request = image_request(&url, page).unwrap();
        let response = netfetcher::fetch(request, &context).await;
        assert_eq!(response.internal_status(), 200, "{page}");
        assert_eq!(response.bytes().await.unwrap().as_ref(), b"kept page");
    }
    icon.assert_async().await;
}

#[tokio::test]
async fn one_site_is_forgotten_and_the_others_stay() {
    let mut server = Server::new_async().await;
    let icon = served(&mut server, "/icon", "max-age=600", 3).await;
    let url = format!("{}/icon", server.url());
    let folder = tempfile::tempdir().unwrap();
    let cache = open(&folder);
    let stores = stores(&cache);
    let pages = ["https://one.example/", "https://two.example/"];
    let context = stores.context();
    let see = async |page: &str| {
        let request = image_request(&url, page).unwrap();
        let response = netfetcher::fetch(request, &context).await;
        assert_eq!(response.bytes().await.unwrap().as_ref(), b"kept page");
    };
    for page in pages {
        see(page).await;
        let page = page.parse::<url::Url>().unwrap();
        stores.cookies.set_cookie(&page, "session=1");
        stores.hsts.record(page.host_str().unwrap(), 600, false);
    }

    stores.forget_site("one.example");
    let held = |page: &str| {
        let page = page.parse::<url::Url>().unwrap();
        let same_site = netfetcher::SameSiteContext::same_site();
        let cookies = stores.cookies.cookies_for(&page, same_site).len();
        (cookies, stores.hsts.is_secure(page.host_str().unwrap()))
    };
    assert_eq!(pages.map(held), [(0, false), (1, true)]);
    for page in pages {
        see(page).await;
    }
    icon.assert_async().await;
}

#[tokio::test]
async fn clearing_empties_the_disk_and_the_cookies() {
    let mut server = Server::new_async().await;
    let asked = served(&mut server, "/page", "max-age=600", 2).await;
    let url = format!("{}/page", server.url());
    let folder = tempfile::tempdir().unwrap();
    let cache = open(&folder);
    let stores = stores(&cache);
    let site = url.parse().unwrap();
    stores.cookies.set_cookie(&site, "session=1");
    stores.hsts.record("one.example", 600, false);
    visit(&url, Visit::Open, &stores).await;
    cache.save().unwrap();
    assert!(cache.bytes() > 0);

    stores.clear();
    assert_eq!(cache.bytes(), 0);
    assert!(!stores.hsts.is_secure("one.example"));
    let same_site = netfetcher::SameSiteContext {
        same_site: true,
        top_level_navigation: true,
    };
    assert!(stores.cookies.cookies_for(&site, same_site).is_empty());
    visit(&url, Visit::Open, &stores).await;
    asked.assert_async().await;
}
