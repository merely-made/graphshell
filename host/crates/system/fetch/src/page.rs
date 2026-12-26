use super::*;

pub(super) async fn do_fetch_ua_with_context(
    url: &str,
    max_bytes: usize,
    user_agent: Option<&str>,
    cx: &netfetcher::FetchContext,
) -> Result<Fetched, String> {
    do_fetch_ua_with_context_observed(url, max_bytes, user_agent, cx, |_, _, _| {}).await
}

pub async fn fetch_page(url: &str) -> Result<Fetched, String> {
    fetch_page_capped(url, PAGE_BODY_CAP).await
}

pub async fn fetch_page_capped(url: &str, max_bytes: usize) -> Result<Fetched, String> {
    fetch_page_with_policy(
        url,
        ClientFetchPolicy {
            max_page_bytes: max_bytes,
            ..ClientFetchPolicy::default()
        },
    )
    .await
}

pub async fn fetch_page_with_policy(
    url: &str,
    policy: ClientFetchPolicy,
) -> Result<Fetched, String> {
    fetch_page_interactive_capped(
        url,
        policy.max_page_bytes,
        None,
        session_stores(),
        policy,
        None,
        |_, _, _| {},
    )
    .await
    .map_err(|error| error.to_string())
}

pub(super) async fn fetch_page_interactive_capped<F>(
    url: &str,
    max_bytes: usize,
    identity: Option<&GeminiClientIdentity>,
    stores: &Stores,
    policy: ClientFetchPolicy,
    hop_admission: Option<&SmolwebHopAdmission>,
    on_progress: F,
) -> Result<Fetched, FetchFailure>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    let policy = ClientFetchPolicy {
        max_page_bytes: max_bytes,
        error_pages: false,
        ..policy
    };
    let ask = PageAsk {
        url,
        visit: Visit::Open,
        asker: &Asker::default(),
    };
    let answer = fetch_answer(
        ask,
        identity,
        stores,
        policy,
        hop_admission,
        on_progress,
    );
    answer.await?.page().map_err(FetchFailure::Failed)
}

pub(super) async fn fetch_answer<F>(
    ask: PageAsk<'_>,
    identity: Option<&GeminiClientIdentity>,
    stores: &Stores,
    policy: ClientFetchPolicy,
    hop_admission: Option<&SmolwebHopAdmission>,
    mut on_progress: F,
) -> Result<PageAnswer, FetchFailure>
where
    F: FnMut(&url::Url, Option<&str>, &[u8]),
{
    policy.validate().map_err(FetchFailure::Failed)?;
    let url = ask.url;
    preflight_read(url)?;
    let max_bytes = policy.max_page_bytes;
    let operation = async {
        #[cfg(not(feature = "smolweb"))]
        let _ = (identity, hop_admission, &mut on_progress);
        #[cfg(feature = "smolweb")]
        if let Some(scheme) = scheme_of(url).and_then(errand::Scheme::parse) {
            {
                let network = stores.network();
                if url::Url::parse(url).is_ok_and(|url| !network.reaches(&url)) {
                    return Ok(PageAnswer::Unreached(WireError::Offline));
                }
                let gate = HopGate {
                    network: &network,
                    admission: hop_admission,
                };
                let log_url = url_without_query(url);
                tracing::info!(url = %log_url, ?scheme, "smolweb fetch");
                let mut streamed_bytes = 0_usize;
                let result = smolweb_fetch(
                    url,
                    identity,
                    max_bytes,
                    policy,
                    gate,
                    |response_url, content_type, bytes| {
                        streamed_bytes = streamed_bytes.saturating_add(bytes.len());
                        if streamed_bytes <= max_bytes {
                            on_progress(response_url, content_type, bytes);
                        }
                    },
                )
                .await
                .and_then(|fetched| {
                    if fetched.bytes.len() > max_bytes {
                        Err(FetchFailure::Failed(format!(
                            "response exceeds the {max_bytes}-byte cap"
                        )))
                    } else {
                        Ok(fetched)
                    }
                });
                match &result {
                    Ok(fetched) => tracing::info!(
                        url = %log_url,
                        content_type = ?fetched.content_type,
                        bytes = fetched.bytes.len(),
                        "smolweb ok",
                    ),
                    Err(error) => tracing::warn!(url = %log_url, %error, "smolweb failed"),
                }
                return result.map(PageAnswer::Page);
            }
        }
        http_answer(
            ask,
            max_bytes,
            None,
            &stores
                .context()
                .with_redirect_limit(policy.max_http_redirects),
            policy.error_pages,
            |response_url, content_type, bytes| {
                on_progress(response_url, content_type, bytes);
            },
        )
        .await
        .map_err(FetchFailure::Failed)
    };
    tokio::time::timeout(policy.timeout, operation)
        .await
        .map_err(|_| FetchFailure::Failed(request_timeout_message(policy.timeout)))?
}

pub(super) fn request_timeout_message(timeout: Duration) -> String {
    format!("request timed out after {}ms", timeout.as_millis())
}

pub(super) fn preflight_read(url: &str) -> Result<(), FetchFailure> {
    let parsed =
        url::Url::parse(url).map_err(|error| FetchFailure::Failed(format!("bad URL: {error}")))?;
    #[cfg(feature = "smolweb")]
    if is_smolweb(url) {
        if let Err(error) = admit_smolweb_read(&parsed) {
            let log_url = url_without_query(url);
            tracing::info!(url = %log_url, scheme = %parsed.scheme(), "smolweb fetch");
            tracing::warn!(url = %log_url, %error, "smolweb failed");
            return Err(error);
        }
        return Ok(());
    }
    if matches!(parsed.scheme(), "http" | "https") {
        Ok(())
    } else {
        Err(FetchFailure::Failed(format!(
            "unsupported fetch scheme: {}",
            parsed.scheme()
        )))
    }
}

#[cfg(feature = "smolweb")]
pub(super) fn admit_smolweb_read(current: &url::Url) -> Result<(), FetchFailure> {
    match current.scheme() {
        "titan" => Err(FetchFailure::Failed(
            "Titan uploads require explicit Submit".into(),
        )),
        "spartan" if current.query().is_some() => Err(FetchFailure::Failed(
            "Spartan submissions require explicit Submit".into(),
        )),
        _ => Ok(()),
    }
}

#[cfg(feature = "smolweb")]
pub(super) fn url_without_query(raw: &str) -> String {
    url::Url::parse(raw)
        .map(|mut parsed| {
            let _ = parsed.set_password(None);
            let _ = parsed.set_username("");
            if parsed.scheme() == "titan"
                && let Some((path, _)) = parsed.path().split_once(';')
            {
                let path = path.to_string();
                parsed.set_path(&path);
            }
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        })
        .unwrap_or_else(|_| "<invalid-url>".to_string())
}

pub async fn fetch_page_anonymous_capped(url: &str, max_bytes: usize) -> Result<Fetched, String> {
    fetch_page_anonymous_with_policy(
        url,
        ClientFetchPolicy {
            max_page_bytes: max_bytes,
            ..ClientFetchPolicy::default()
        },
    )
    .await
}

pub async fn fetch_page_anonymous_with_policy(
    url: &str,
    policy: ClientFetchPolicy,
) -> Result<Fetched, String> {
    policy.validate()?;
    preflight_read(url).map_err(|error| error.to_string())?;
    if is_smolweb(url) {
        return fetch_page_with_policy(url, policy).await;
    }
    let cx = netfetcher::FetchContext::permissive().with_redirect_limit(policy.max_http_redirects);
    tokio::time::timeout(
        policy.timeout,
        do_fetch_ua_with_context(url, policy.max_page_bytes, None, &cx),
    )
    .await
    .map_err(|_| request_timeout_message(policy.timeout))?
}
