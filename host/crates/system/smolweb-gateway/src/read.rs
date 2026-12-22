use std::sync::Arc;
use std::time::Duration;

use gemini_protocol::client::{FetchOptions, Status, fetch_url_over};
use gemini_protocol::{ClientError, TofuStore};
use page_load::wire::{
    Answer, AnswerHead, MAX_URL_BYTES, Outcome, ReadRequest, RefusalReason, WIRE_VERSION,
};
use tokio::time::Instant;
use url::Url;

use crate::network::{DialError, Reach, dial};

const GEMINI_PORT: u16 = 1965;
const LOWEST_OTHER_PORT: u16 = 1024;

#[derive(Clone, Copy, Debug)]
pub struct ReadPolicy {
    pub reach: Reach,
    pub max_body_bytes: usize,
    pub max_redirects: usize,
    pub timeout: Duration,
}

impl Default for ReadPolicy {
    fn default() -> Self {
        Self {
            reach: Reach::PublicInternet,
            max_body_bytes: 4 * 1024 * 1024,
            max_redirects: 5,
            timeout: Duration::from_secs(20),
        }
    }
}

fn refused(reason: RefusalReason, message: impl Into<String>) -> Outcome {
    Outcome::GatewayRefused {
        reason,
        message: message.into(),
    }
}

fn admit(address: &str) -> Result<Url, Outcome> {
    let url =
        Url::parse(address).map_err(|error| refused(RefusalReason::Address, error.to_string()))?;
    if url.scheme() != "gemini" {
        return Err(refused(
            RefusalReason::Scheme,
            format!("this gateway does not read {} pages", url.scheme()),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() || url.host_str().is_none() {
        return Err(refused(
            RefusalReason::Address,
            "the address needs a host and no sign-in",
        ));
    }
    if url.as_str().len() > MAX_URL_BYTES {
        return Err(refused(RefusalReason::Address, "the address is too long"));
    }
    if url
        .port()
        .is_some_and(|port| port != GEMINI_PORT && port < LOWEST_OTHER_PORT)
    {
        return Err(refused(
            RefusalReason::Port,
            "this gateway does not reach that port",
        ));
    }
    Ok(url)
}

fn target(url: &Url) -> String {
    format!(
        "{}:{}",
        url.host_str().unwrap_or_default(),
        url.port().unwrap_or(GEMINI_PORT)
    )
}

pub async fn read(
    request: &ReadRequest,
    policy: &ReadPolicy,
    trust: &Arc<dyn TofuStore>,
) -> Answer {
    let mut head = AnswerHead {
        version: WIRE_VERSION,
        requested_url: request.url.clone(),
        final_url: request.url.clone(),
        redirects: Vec::new(),
        gateway_saw_certificate: None,
        outcome: Outcome::GatewayFailed {
            message: String::new(),
        },
    };
    let mut body = Vec::new();
    head.outcome = match follow(request, policy, trust, &mut head, &mut body).await {
        Ok(outcome) | Err(outcome) => outcome,
    };
    Answer { head, body }
}

async fn follow(
    request: &ReadRequest,
    policy: &ReadPolicy,
    trust: &Arc<dyn TofuStore>,
    head: &mut AnswerHead,
    body: &mut Vec<u8>,
) -> Result<Outcome, Outcome> {
    let deadline = Instant::now() + policy.timeout;
    let late = || Outcome::OriginFailed {
        message: "the site took too long".into(),
        status: None,
    };
    let limit = request.max_bytes.min(policy.max_body_bytes);
    let mut url = admit(&request.url)?;
    loop {
        url.set_fragment(None);
        let host = url.host_str().unwrap_or_default().to_owned();
        let port = url.port().unwrap_or(GEMINI_PORT);
        let tcp = tokio::time::timeout_at(deadline, dial(&host, port, policy.reach))
            .await
            .map_err(|_| late())?
            .map_err(|error| match error {
                DialError::PrivateNetwork => refused(
                    RefusalReason::PrivateNetwork,
                    "that address is on a private network",
                ),
                DialError::Unreachable(message) => Outcome::OriginFailed {
                    message,
                    status: None,
                },
            })?;
        let options = FetchOptions {
            timeout: deadline.saturating_duration_since(Instant::now()),
            max_body_bytes: limit,
            ..FetchOptions::default()
        };
        let response = fetch_url_over(&url, tcp, &options)
            .await
            .map_err(|error| match error {
                ClientError::CertificateChanged { host, pinned, seen } => {
                    Outcome::CertificateChanged {
                        target: host,
                        pinned,
                        seen,
                    }
                },
                ClientError::Timeout => late(),
                error => Outcome::OriginFailed {
                    message: error.to_string(),
                    status: None,
                },
            })?;
        head.gateway_saw_certificate = trust
            .fingerprint(&target(&url))
            .map(|bytes| bytes.iter().map(|byte| format!("{byte:02x}")).collect());
        let status = Some(response.code);
        match response.status {
            Status::Success => {
                if response.body.len() > limit {
                    return Err(refused(RefusalReason::TooLarge, "the page is too large"));
                }
                *body = response.body;
                let media_type = match response.meta.trim() {
                    "" => "text/gemini; charset=utf-8".to_owned(),
                    meta => meta.to_owned(),
                };
                return Ok(Outcome::Document { media_type, status });
            },
            Status::Input => {
                return Ok(Outcome::InputRequired {
                    prompt: response.meta,
                    sensitive: response.code == 11,
                    status,
                });
            },
            Status::CertificateRequired => {
                return Ok(Outcome::CertificateRequired {
                    prompt: response.meta,
                    status,
                });
            },
            Status::TemporaryFailure | Status::PermanentFailure => {
                return Ok(Outcome::OriginFailed {
                    message: response.meta,
                    status,
                });
            },
            Status::Redirect => {
                if head.redirects.len() >= policy.max_redirects {
                    return Err(refused(RefusalReason::Redirects, "too many redirects"));
                }
                let next = url
                    .join(response.meta.trim())
                    .map_err(|error| refused(RefusalReason::Address, error.to_string()))?;
                url = admit(next.as_str())?;
                head.final_url = url.to_string();
                head.redirects.push(url.to_string());
            },
        }
    }
}
