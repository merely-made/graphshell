use std::future::Future;
use std::pin::Pin;

pub struct NetResponse {
    pub status: u32,
    pub content_type: Option<String>,
    pub body: String,
}

pub fn url_carries_credentials(url: &str) -> bool {
    let after = url.split_once("://").map_or(url, |(_, r)| r);
    after
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|authority| authority.contains('@'))
}

pub trait NetFetcher: Send + Sync {
    fn fetch(&self, url: String) -> Fetching;
}

pub type Fetching = Pin<Box<dyn Future<Output = Result<NetResponse, String>> + Send>>;

pub(crate) fn net_host_of(url: &str) -> String {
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
