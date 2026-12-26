use std::time::Duration;

#[cfg(feature = "smolweb")]
use netfetcher::{Network, WireError};

#[cfg(feature = "smolweb")]
use super::FetchFailure;

pub type SmolwebHopAdmission = dyn Fn(&str) -> Result<(), String> + Send + Sync;

#[cfg(feature = "smolweb")]
#[derive(Clone, Copy)]
pub(super) struct HopGate<'a> {
    pub(super) network: &'a Network,
    pub(super) admission: Option<&'a SmolwebHopAdmission>,
}

#[cfg(feature = "smolweb")]
impl HopGate<'_> {
    pub(super) fn admit(&self, target: &url::Url) -> Result<(), FetchFailure> {
        if !self.network.reaches(target) {
            return Err(FetchFailure::Failed(WireError::Offline.to_string()));
        }
        if let Some(admit) = self.admission {
            admit(target.scheme()).map_err(FetchFailure::Failed)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClientFetchPolicy {
    pub max_page_bytes: usize,
    pub max_subresource_bytes: usize,
    pub max_submission_bytes: usize,
    pub max_submission_response_bytes: usize,
    pub max_request_header_bytes: usize,
    pub max_response_header_line_bytes: usize,
    pub max_redirects: u32,
    pub max_http_redirects: u32,
    pub timeout: Duration,
    pub error_pages: bool,
}

impl Default for ClientFetchPolicy {
    fn default() -> Self {
        Self {
            max_page_bytes: super::PAGE_BODY_CAP,
            max_subresource_bytes: 32 * 1024 * 1024,
            max_submission_bytes: super::PAGE_BODY_CAP,
            max_submission_response_bytes: super::PAGE_BODY_CAP,
            max_request_header_bytes: 4096,
            max_response_header_line_bytes: 4096,
            max_redirects: 4,
            max_http_redirects: 20,
            timeout: Duration::from_secs(30),
            error_pages: false,
        }
    }
}

impl ClientFetchPolicy {
    pub fn validate(&self) -> Result<(), String> {
        if self.timeout.is_zero()
            || self.max_page_bytes == 0
            || self.max_subresource_bytes == 0
            || self.max_submission_bytes == 0
            || self.max_submission_response_bytes == 0
            || self.max_request_header_bytes == 0
            || self.max_response_header_line_bytes == 0
        {
            return Err("client fetch byte limits and timeout must be positive".into());
        }
        Ok(())
    }

    #[cfg(feature = "smolweb")]
    pub(crate) fn smolweb_options(
        self,
        max_body_bytes: usize,
        timeout: Duration,
        submitted_body_bytes: usize,
    ) -> Result<errand::FetchOptions, String> {
        let max_request_bytes = self
            .max_request_header_bytes
            .checked_add(submitted_body_bytes)
            .ok_or_else(|| "client request byte limit overflow".to_string())?;
        Ok(errand::FetchOptions {
            timeout,
            max_request_bytes,
            max_header_line_bytes: self.max_response_header_line_bytes,
            max_body_bytes,
        })
    }
}
