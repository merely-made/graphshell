use super::*;

pub(super) enum PageAnswer {
    Page(Fetched),
    Error { status: u16, page: Fetched },
    Refused(url::Url),
    Unreached(WireError),
}

impl PageAnswer {
    pub(super) fn page(self) -> Result<Fetched, String> {
        match self {
            Self::Page(page) => Ok(page),
            Self::Error { status, .. } => Err(format!("HTTP {status}")),
            Self::Refused(url) => Err(FetchError::Refused(url.into()).to_string()),
            Self::Unreached(why) => Err(why.to_string()),
        }
    }
}

pub(super) async fn do_fetch_ua_with_context_observed<F>(
    url: &str,
    max_bytes: usize,
    user_agent: Option<&str>,
    cx: &netfetcher::FetchContext,
    on_complete: F,
) -> Result<Fetched, String>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    let answer = http_answer(
        url,
        Visit::Open,
        max_bytes,
        user_agent,
        cx,
        false,
        on_complete,
    );
    answer.await?.page()
}

pub(super) async fn http_answer<F>(
    url: &str,
    visit: Visit,
    max_bytes: usize,
    user_agent: Option<&str>,
    cx: &netfetcher::FetchContext,
    error_pages: bool,
    mut on_complete: F,
) -> Result<PageAnswer, String>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    let parsed = url::Url::parse(url).map_err(|e| format!("bad URL: {e}"))?;
    let mut request = visit::page_request(parsed, visit);
    if let Some(ua) = user_agent {
        request
            .headers
            .push(("user-agent".to_owned(), ua.to_owned()));
    }
    let response = netfetcher::fetch(request, cx).await;
    if let Some(refused) = response.filtered {
        return Ok(PageAnswer::Refused(refused));
    }
    if let Some(why) = response.unreached {
        return Ok(PageAnswer::Unreached(why));
    }
    if response.is_network_error() {
        return Err("network error".to_string());
    }
    let status = response.status;
    let error = !(200..300).contains(&status);
    if error && !error_pages {
        return Err(format!("HTTP {status}"));
    }
    let content_type = response
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone());
    let content_disposition = response
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-disposition"))
        .map(|(_, v)| v.clone());
    let final_url = response.url_list.last();
    let bytes = read_capped(response.body, max_bytes).await?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    let fetched = Fetched {
        content_type,
        content_disposition,
        bytes,
        body,
        http_response: final_url
            .map(|url| HttpDocumentResponse::new(url.as_str(), response.headers)),
    };
    let download = page_load::is_download_response(&fetched);
    if error {
        if download || fetched.bytes.trim_ascii().is_empty() {
            return Err(format!("HTTP {status}"));
        }
        return Ok(PageAnswer::Error {
            status,
            page: fetched,
        });
    }
    if !download && let Some(final_url) = final_url {
        on_complete(final_url, fetched.content_type.as_deref(), &fetched.bytes);
    }
    Ok(PageAnswer::Page(fetched))
}
