use gopher_protocol::{ClientError, FetchOptions, fetch_url_over};
use page_load::wire::{Outcome, RefusalReason};
use tokio::net::TcpStream;
use tokio::time::Instant;
use url::Url;

use crate::read::refused;

fn item_type(url: &Url) -> char {
    url.path().chars().nth(1).unwrap_or('1')
}

/// What can be said about an address without a connection.
pub(crate) fn before_asking(url: &Url) -> Result<Option<Outcome>, Outcome> {
    match item_type(url) {
        '0' | '1' => Ok(None),
        '7' if url.query().is_some() || url.path().contains("%09") => Ok(None),
        '7' => Ok(Some(Outcome::InputRequired {
            prompt: "Search".into(),
            sensitive: false,
            status: None,
        })),
        _ => Err(refused(
            RefusalReason::Scheme,
            "this gateway reads Gopher menus, text and searches",
        )),
    }
}

pub(crate) async fn read(
    url: &Url,
    tcp: TcpStream,
    deadline: Instant,
    limit: usize,
    body: &mut Vec<u8>,
) -> Result<Outcome, Outcome> {
    let options = FetchOptions {
        timeout: deadline.saturating_duration_since(Instant::now()),
        max_body_bytes: limit,
        ..FetchOptions::default()
    };
    let response = fetch_url_over(url, tcp, &options)
        .await
        .map_err(|error| match error {
            ClientError::BadUrl(message) => refused(RefusalReason::Address, message),
            ClientError::Timeout => Outcome::OriginFailed {
                message: "the site took too long".into(),
                status: None,
            },
            error => Outcome::OriginFailed {
                message: error.to_string(),
                status: None,
            },
        })?;
    if response.body.is_empty() {
        return Err(Outcome::OriginFailed {
            message: "the site sent nothing".into(),
            status: None,
        });
    }
    *body = response.body;
    Ok(Outcome::Document {
        media_type: response.mime,
        status: None,
    })
}
