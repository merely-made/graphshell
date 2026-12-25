use genet_host_api::PageContext;
use netfetcher::{CacheMode, Credentials, Destination, Request, RequestMode};
use url::Url;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visit {
    #[default]
    Open,
    Reload,
    Return,
}

impl Visit {
    fn cache(self) -> CacheMode {
        match self {
            Self::Open => CacheMode::Default,
            Self::Reload => CacheMode::NoCache,
            Self::Return => CacheMode::ForceCache,
        }
    }
}

pub(super) fn page_request(url: Url, visit: Visit) -> Request {
    let mut request = Request::get(url).with_destination(Destination::Document);
    request.mode = RequestMode::Navigate;
    request.credentials = Credentials::Include;
    request.cache = visit.cache();
    request
}

pub(super) fn image_request(url: &str, page: &str) -> Option<Request> {
    Request::from_host(&PageContext::visited(page).request(url, Destination::Image))
}
