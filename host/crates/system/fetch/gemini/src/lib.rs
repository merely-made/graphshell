//! One blocking load for a native host's worker. The host owns navigation,
//! reachability, trust decisions and which reader, if any, opens the result.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use errand::{FetchOptions, Status, Url};

mod pins;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Allowed,
    Disabled,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub timeout: Duration,
    pub max_bytes: usize,
    pub max_redirects: usize,
}

impl Default for Policy {
    fn default() -> Self {
        let options = FetchOptions::default();
        Self {
            timeout: options.timeout,
            max_bytes: options.max_body_bytes,
            max_redirects: 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub target: String,
    pub pinned: String,
    pub seen: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    MissingTransport,
    Disabled,
    Offline,
    Cancelled,
    Timeout,
    TooManyRedirects,
    BadAddress(String),
    Trust(String),
    Exchange(String),
    Changed(Change),
    Input { prompt: String, sensitive: bool },
    CertificateRequired(String),
    Status { code: u8, meta: String },
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingTransport => f.write_str("This build can only fetch Gemini addresses"),
            Self::Disabled => f.write_str("Gemini is disabled"),
            Self::Offline => f.write_str("Offline"),
            Self::Cancelled => f.write_str("Stopped"),
            Self::Timeout => f.write_str("Gemini request timed out"),
            Self::TooManyRedirects => f.write_str("Too many redirects"),
            Self::BadAddress(reason) => write!(f, "Invalid address. {reason}"),
            Self::Trust(reason) => write!(f, "Could not check or save certificate. {reason}"),
            Self::Exchange(reason) => write!(f, "Gemini request failed. {reason}"),
            Self::Changed(change) => write!(f, "The certificate for {} changed", change.target),
            Self::Input { prompt, .. } => write!(f, "Input required. {prompt}"),
            Self::CertificateRequired(prompt) => write!(f, "Client certificate required. {prompt}"),
            Self::Status { code, meta } => write!(f, "Gemini {code} {meta}"),
        }
    }
}

impl std::error::Error for Failure {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub address: String,
    pub admission: Result<(), Failure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub address: String,
    /// The complete success metadata, including parameters. An empty
    /// success field has Gemini's default media type.
    pub mime: String,
    pub body: Vec<u8>,
    pub code: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub hops: Vec<Hop>,
    pub result: Result<Page, Failure>,
}

/// Run on a worker thread outside a Tokio runtime. Pass a profile-specific
/// file in a private directory for `pins`. Pass back the exact `Changed`
/// value only on explicit acceptance. An acceptance applies to that one
/// change, including when a redirect reaches it.
///
/// The callback receives the full Gemini address before each connection.
/// The host must also discard a superseded report before presenting it.
/// Addresses and input prompts can be private. Avoid logging them.
pub fn load(
    address: &str,
    pins: &Path,
    stop: &AtomicBool,
    accepted: Option<&Change>,
    policy: Policy,
    access: impl FnMut(&str) -> Access,
) -> Report {
    let mut hops = Vec::new();
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Failure::Exchange(error.to_string()))
        .and_then(|runtime| {
            let result = runtime.block_on(follow(
                address, pins, stop, accepted, policy, access, &mut hops,
            ));
            // A blocking system resolver can outlive the cancelled socket future.
            runtime.shutdown_background();
            result
        });
    Report {
        hops,
        result: if stop.load(Ordering::Acquire) {
            Err(Failure::Cancelled)
        } else {
            result
        },
    }
}

fn admit(url: &Url, access: &mut impl FnMut(&str) -> Access) -> Result<(), Failure> {
    if url.scheme() != "gemini" {
        return Err(Failure::MissingTransport);
    }
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err(Failure::BadAddress(
            "Expected a host without credentials".into(),
        ));
    }
    match access(url.as_str()) {
        Access::Allowed => Ok(()),
        Access::Disabled => Err(Failure::Disabled),
        Access::Offline => Err(Failure::Offline),
    }
}

async fn follow(
    address: &str,
    pins: &Path,
    stop: &AtomicBool,
    accepted: Option<&Change>,
    policy: Policy,
    mut access: impl FnMut(&str) -> Access,
    hops: &mut Vec<Hop>,
) -> Result<Page, Failure> {
    let deadline = Instant::now()
        .checked_add(policy.timeout)
        .ok_or(Failure::Timeout)?;
    let mut current =
        Url::parse(address).map_err(|error| Failure::BadAddress(error.to_string()))?;
    for _ in 0..=policy.max_redirects {
        if stop.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let admission = admit(&current, &mut access);
        hops.push(Hop {
            address: current.to_string(),
            admission: admission.clone(),
        });
        admission?;
        let trust = Arc::new(pins::Pins::open(pins, accepted)?);
        let timeout = deadline.saturating_duration_since(Instant::now());
        if timeout.is_zero() {
            return Err(Failure::Timeout);
        }
        let options = FetchOptions {
            timeout,
            max_body_bytes: policy.max_bytes,
            ..FetchOptions::default()
        };
        let mut request = current.clone();
        request.set_fragment(None);
        let response = tokio::select! {
            biased;
            () = cancelled(stop) => return Err(Failure::Cancelled),
            reply = errand::fetch_url_with_trust(&request, None, &options, trust.clone()) => {
                reply.map_err(|error| trust.failure(error))?
            }
        };
        if Instant::now() >= deadline {
            return Err(Failure::Timeout);
        }
        let code = response
            .raw_status
            .ok_or_else(|| Failure::Exchange("Missing Gemini status".into()))?;
        match response.status {
            Status::Success => {
                return Ok(Page {
                    address: current.to_string(),
                    mime: if response.meta.is_empty() {
                        "text/gemini".into()
                    } else {
                        response.meta
                    },
                    body: response.body,
                    code,
                });
            },
            Status::Redirect => {
                current = current
                    .join(&response.meta)
                    .map_err(|error| Failure::BadAddress(error.to_string()))?;
            },
            Status::Input => {
                return Err(Failure::Input {
                    prompt: response.meta,
                    sensitive: code == 11,
                });
            },
            Status::CertRequired => return Err(Failure::CertificateRequired(response.meta)),
            Status::Failure => {
                return Err(Failure::Status {
                    code,
                    meta: response.meta,
                });
            },
        }
    }
    Err(Failure::TooManyRedirects)
}

async fn cancelled(stop: &AtomicBool) {
    while !stop.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
