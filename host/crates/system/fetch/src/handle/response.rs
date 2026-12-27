use super::*;

impl NetFetch {
    pub(super) fn answer(
        &self,
        request: &ResourceRequest,
        limit: u64,
        facts: impl FnOnce(&Response) -> (u16, &[(String, String)]),
    ) -> Result<ResourceFetchResponse, FetchError> {
        let deadline = Instant::now()
            .checked_add(self.patience)
            .ok_or_else(|| FetchError::Unreachable("request deadline out of range".into()))?;
        let wire = Request::from_host(request)
            .ok_or_else(|| FetchError::BadAddress("unsupported host request".into()))?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let response = self.send_with_timeout(wire, remaining)?;
        let (status, headers) = facts(&response);
        let headers = headers.to_vec();
        let content_type = value(&headers, "content-type").map(str::to_owned);
        let final_url = response
            .url_list
            .last()
            .map_or_else(|| request.url.clone(), ToString::to_string);
        let response_type = match response.response_type {
            netfetcher::ResponseType::Basic => "basic",
            netfetcher::ResponseType::Cors => "cors",
            netfetcher::ResponseType::Opaque => "opaque",
            netfetcher::ResponseType::OpaqueRedirect => "opaqueredirect",
            netfetcher::ResponseType::Error => "error",
        }
        .to_owned();
        let redirected = response.url_list.len() > 1;
        let referrer = Some(response.shown_referrer());
        let mut bytes = Vec::new();
        self.drain_until(response, Some(limit), Some(deadline), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(ResourceFetchResponse {
            final_url,
            content_type,
            bytes,
            status,
            status_text: String::new(),
            headers,
            response_type,
            redirected,
            referrer,
        })
    }
}

pub(super) fn answered(
    url: &str,
    answer: Result<ResourceFetchResponse, FetchError>,
) -> Option<ResourceFetchResponse> {
    answer
        .inspect_err(|error| tracing::debug!(%url, %error, "resource fetch failed"))
        .ok()
}

pub(super) fn found(response: ResourceFetchResponse) -> Option<ResourceResponse> {
    (200..300).contains(&response.status).then(|| {
        let mut legacy = response.into_legacy_response();
        legacy.content_type = legacy
            .content_type
            .map(|value| value.split(';').next().unwrap_or(&value).trim().to_owned());
        legacy
    })
}

pub(super) fn parse(url: &str) -> Result<Url, FetchError> {
    let parsed = Url::parse(url).map_err(|error| FetchError::BadAddress(error.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(FetchError::BadAddress(format!(
            "unsupported scheme {other}"
        ))),
    }
}

pub(super) fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    value(&response.headers, name)
}

fn value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

pub(super) fn facts(response: &Response, requested: &Url) -> Facts {
    Facts {
        final_url: response.url_list.last().unwrap_or(requested).to_string(),
        content_type: header(response, "content-type")
            .map(|value| value.split(';').next().unwrap_or(value).trim().to_owned()),
        content_length: header(response, "content-length")
            .filter(|_| {
                header(response, "content-encoding")
                    .is_none_or(|coding| coding.trim().eq_ignore_ascii_case("identity"))
            })
            .and_then(|value| value.parse().ok()),
        etag: header(response, "etag").map(str::to_owned),
        last_modified: header(response, "last-modified").map(str::to_owned),
    }
}

pub(super) fn content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = span.split_once('-')?;
    let parsed: (u64, u64, u64) = (start.parse().ok()?, end.parse().ok()?, total.parse().ok()?);
    (parsed.0 <= parsed.1 && parsed.1 < parsed.2).then_some(parsed)
}
