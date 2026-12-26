use super::{Asker, PageAnswer, PageAsk, Visit, do_fetch_ua_with_context_observed, http_answer};

#[tokio::test]
async fn http_redirect_reports_final_url_and_complete_body_before_return() {
    let mut server = mockito::Server::new_async().await;
    let redirect = server
        .mock("GET", "/start")
        .with_status(302)
        .with_header("location", "/final")
        .with_header("referrer-policy", "unsafe-url")
        .expect(1)
        .create_async()
        .await;
    let final_response = server
        .mock("GET", "/final")
        .with_status(200)
        .with_header("content-type", "text/html; charset=utf-8")
        .with_header("referrer-policy", "same-origin")
        .with_header("content-security-policy", "frame-src 'self'")
        .with_header("content-security-policy", "object-src 'none'")
        .with_header("content-security-policy-report-only", "frame-src 'none'")
        .with_header("www-authenticate", "Basic realm=\"fixture\"")
        .with_header("set-cookie", "fixture=excluded")
        .with_body("redirected page")
        .expect(1)
        .create_async()
        .await;
    let context = netfetcher::FetchContext::permissive();
    let mut events = Vec::new();
    let mut reported = Vec::new();
    let fetched = do_fetch_ua_with_context_observed(
        &format!("{}/start", server.url()),
        64,
        None,
        &context,
        |response_url, content_type, bytes| {
            events.push("complete-body");
            reported.push((
                response_url.to_string(),
                content_type.map(str::to_owned),
                bytes.to_vec(),
            ));
        },
    )
    .await
    .expect("redirected HTTP page fetch");

    assert_eq!(fetched.bytes, b"redirected page");
    let http_response = fetched.http_response.expect("terminal HTTP metadata");
    assert_eq!(http_response.final_url(), format!("{}/final", server.url()));
    let policy = http_response.policy_headers();
    assert_eq!(policy.len(), 3);
    assert!(policy.iter().any(
        |(name, value)| name.eq_ignore_ascii_case("referrer-policy") && value == "same-origin"
    ));
    assert_eq!(
        policy
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("content-security-policy"))
            .map(|(_, value)| value.as_str())
            .collect::<Vec<_>>(),
        ["frame-src 'self'", "object-src 'none'"]
    );
    assert_eq!(
        reported,
        vec![(
            format!("{}/final", server.url()),
            Some("text/html; charset=utf-8".to_owned()),
            b"redirected page".to_vec(),
        )]
    );
    events.push("terminal-outcome");
    assert_eq!(events, ["complete-body", "terminal-outcome"]);
    redirect.assert_async().await;
    final_response.assert_async().await;
}

#[tokio::test]
async fn http_body_cap_failure_does_not_report_complete_source() {
    let mut server = mockito::Server::new_async().await;
    let response = server
        .mock("GET", "/large")
        .with_status(200)
        .with_body("larger than cap")
        .expect(1)
        .create_async()
        .await;
    let context = netfetcher::FetchContext::permissive();
    let mut progress = Vec::new();
    let result = do_fetch_ua_with_context_observed(
        &format!("{}/large", server.url()),
        4,
        None,
        &context,
        |response_url, content_type, bytes| {
            progress.push((
                response_url.to_string(),
                content_type.map(str::to_owned),
                bytes.to_vec(),
            ));
        },
    )
    .await;

    assert!(result.unwrap_err().contains("4-byte cap"));
    assert!(
        progress.is_empty(),
        "partial bytes are not a completed source"
    );
    response.assert_async().await;
}

#[tokio::test]
async fn html_attachment_is_returned_without_streaming_as_a_document() {
    let mut server = mockito::Server::new_async().await;
    let response = server
        .mock("GET", "/download")
        .with_status(200)
        .with_header("content-type", "text/html")
        .with_header("content-disposition", "attachment; filename=page.html")
        .with_body("downloaded bytes")
        .expect(1)
        .create_async()
        .await;
    let context = netfetcher::FetchContext::permissive();
    let mut progress = Vec::new();
    let fetched = do_fetch_ua_with_context_observed(
        &format!("{}/download", server.url()),
        64,
        None,
        &context,
        |response_url, content_type, bytes| {
            progress.push((
                response_url.to_string(),
                content_type.map(str::to_owned),
                bytes.to_vec(),
            ));
        },
    )
    .await
    .expect("HTTP attachment fetch");

    assert_eq!(fetched.bytes, b"downloaded bytes");
    assert_eq!(
        fetched.content_disposition.as_deref(),
        Some("attachment; filename=page.html")
    );
    assert!(
        progress.is_empty(),
        "attachments are not streamed documents"
    );
    response.assert_async().await;
}

#[tokio::test]
async fn a_server_error_page_is_returned_only_when_it_is_asked_for() {
    let mut server = mockito::Server::new_async().await;
    let mut mocks = Vec::new();
    for (path, content_type, body) in [
        ("/missing", "text/html", "<p>Try the front page"),
        ("/blank", "text/html", " \n"),
        ("/archive", "application/zip", "PK"),
    ] {
        mocks.push(
            server
                .mock("GET", path)
                .with_status(404)
                .with_header("content-type", content_type)
                .with_body(body)
                .expect(2)
                .create_async()
                .await,
        );
    }
    let context = netfetcher::FetchContext::permissive();
    for (path, readable) in [("/missing", true), ("/blank", false), ("/archive", false)] {
        let url = format!("{}{path}", server.url());
        for asked in [false, true] {
            let mut progress = 0;
            let ask = PageAsk {
                url: &url,
                visit: Visit::Open,
                asker: &Asker::default(),
            };
            let answer = http_answer(ask, 64, None, &context, asked, |_, _, _| progress += 1).await;
            assert_eq!(progress, 0, "{path}");
            match answer {
                Ok(PageAnswer::Error { status, page }) if asked && readable => {
                    assert_eq!(status, 404);
                    assert_eq!(page.body, "<p>Try the front page");
                    assert_eq!(page.http_response.unwrap().final_url(), url);
                },
                Err(error) if !(asked && readable) => assert_eq!(error, "HTTP 404"),
                _ => panic!("{path} answered wrongly when asked is {asked}"),
            }
        }
    }
    for mock in mocks {
        mock.assert_async().await;
    }
}

#[tokio::test]
async fn nonredirect_http_success_reports_final_url_and_body_once() {
    let mut server = mockito::Server::new_async().await;
    let response = server
        .mock("GET", "/page")
        .with_status(200)
        .with_header("content-type", "text/plain")
        .with_body("plain page")
        .expect(1)
        .create_async()
        .await;
    let requested_url = format!("{}/page", server.url());
    let context = netfetcher::FetchContext::permissive();
    let mut progress = Vec::new();
    let fetched = do_fetch_ua_with_context_observed(
        &requested_url,
        64,
        None,
        &context,
        |response_url, content_type, bytes| {
            progress.push((
                response_url.to_string(),
                content_type.map(str::to_owned),
                bytes.to_vec(),
            ));
        },
    )
    .await
    .expect("HTTP page fetch");

    assert_eq!(fetched.bytes, b"plain page");
    assert_eq!(progress.len(), 1);
    assert_eq!(progress[0].0, requested_url);
    assert_eq!(progress[0].1.as_deref(), Some("text/plain"));
    assert_eq!(progress[0].2, b"plain page");
    response.assert_async().await;
}
