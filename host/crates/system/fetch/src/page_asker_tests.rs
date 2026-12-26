use mockito::{Matcher, Server};

use crate::{Asker, ClientFetchPolicy, PageAsk, Stores, Visit, fetch_answer};

#[tokio::test]
async fn a_page_hears_who_asked_for_it() {
    let mut server = Server::new_async().await;
    let url = format!("{}/page", server.url());
    let stores = Stores::in_memory();
    let site = url.parse().unwrap();
    stores.cookies.set_cookie(&site, "own=1; SameSite=Strict");
    stores.cookies.set_cookie(&site, "any=1; SameSite=Lax");
    let nobody = Asker::default();
    let person = Asker::person();
    let link = Asker {
        origin: "https://other.test".into(),
        referrer: "https://other.test/list?q".into(),
        referrer_policy: "unsafe-url".into(),
        user_activation: true,
    };
    let list = || Matcher::from("https://other.test/list?q");
    for (asker, site, user, referrer, cookies) in [
        (
            &nobody,
            "none",
            Matcher::Missing,
            Matcher::Missing,
            "own=1; any=1",
        ),
        (
            &person,
            "none",
            "?1".into(),
            Matcher::Missing,
            "own=1; any=1",
        ),
        (&link, "cross-site", "?1".into(), list(), "any=1"),
    ] {
        let answer = server
            .mock("GET", "/page")
            .match_header("sec-fetch-site", site)
            .match_header("sec-fetch-mode", "navigate")
            .match_header("sec-fetch-dest", "document")
            .match_header("sec-fetch-user", user)
            .match_header("referer", referrer)
            .match_header("cookie", cookies)
            .with_header("cache-control", "no-store")
            .with_body("page")
            .create_async()
            .await;
        let ask = PageAsk {
            url: &url,
            visit: Visit::Open,
            asker,
        };
        let policy = ClientFetchPolicy::default();
        let page = fetch_answer(ask, None, &stores, policy, None, |_, _, _| {}).await;
        assert!(page.is_ok_and(|page| page.page().is_ok()), "{asker:?}");
        answer.assert_async().await;
        answer.remove_async().await;
    }
}
