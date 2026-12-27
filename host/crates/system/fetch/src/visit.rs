use genet_host_api::{Asker, PageContext};
use netfetcher::{CacheMode, Destination, Request};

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

#[derive(Clone, Copy)]
pub(super) struct PageAsk<'a> {
    pub url: &'a str,
    pub visit: Visit,
    pub asker: &'a Asker,
}

impl PageAsk<'_> {
    pub fn request(self) -> Option<Request> {
        let request = self.asker.request(self.url, Destination::Document);
        let mut request = Request::from_host(&request)?;
        request.cache = self.visit.cache();
        Some(request)
    }
}

#[cfg(test)]
#[path = "page_asker_tests.rs"]
mod asker_tests;

pub(super) fn image_request(url: &str, page: &str) -> Option<Request> {
    Request::from_host(&PageContext::visited(page).request(url, Destination::Image))
}
