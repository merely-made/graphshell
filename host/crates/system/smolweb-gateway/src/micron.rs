use std::net::SocketAddr;
use std::time::Duration;

use page_load::wire::{Outcome, RefusalReason, nomadnet};
use retinue::endpoint::{Endpoint, ResourceReceiveLimits, ResourceTransferConfig};
use retinue::hash::AddressHash;
use retinue::identity::{IDENTITY_LEN, PrivateIdentity};
use retinue::nomadnet::{FetchPageConfig, fetch_page_with_limits};
use tokio::time::Instant;

use crate::read::refused;

pub const MEDIA_TYPE: &str = "text/micron; charset=utf-8";
const PAGES: &str = "/page/";
/// Room for what the network wraps around a page.
const PACKING_BYTES: usize = 64 * 1024;
const GOODBYE: Duration = Duration::from_secs(2);

pub(crate) struct Address<'a> {
    pub node: &'a str,
    destination: [u8; 16],
    path: &'a str,
}

pub(crate) fn address(text: &str) -> Option<Address<'_>> {
    let (node, path) = nomadnet(text)?;
    let mut destination = [0; 16];
    for (byte, pair) in destination.iter_mut().zip(0..) {
        *byte = u8::from_str_radix(&node[pair * 2..pair * 2 + 2], 16).ok()?;
    }
    Some(Address {
        node,
        destination,
        path,
    })
}

pub(crate) async fn read(
    address: &Address<'_>,
    network: Option<SocketAddr>,
    deadline: Instant,
    limit: usize,
    body: &mut Vec<u8>,
) -> Result<Outcome, Outcome> {
    let Some(network) = network else {
        return Err(refused(
            RefusalReason::Scheme,
            "this gateway has no Reticulum connection for Micron pages",
        ));
    };
    let path = address.path;
    if !path.starts_with(PAGES) || path.contains(['\0', '`', '#']) {
        return Err(refused(
            RefusalReason::Address,
            "this gateway reads a node's pages, and sends no form answers",
        ));
    }
    let failed = |message: String| Outcome::OriginFailed {
        message,
        status: None,
    };
    let mut secret = [0; IDENTITY_LEN];
    getrandom::fill(&mut secret).map_err(|error| Outcome::GatewayFailed {
        message: error.to_string(),
    })?;
    let endpoint = Endpoint::new(PrivateIdentity::from_secret_bytes(&secret));
    secret.fill(0);
    let read = tokio::time::timeout_at(deadline, ask(&endpoint, address, network, deadline, limit))
        .await
        .unwrap_or_else(|_| Err(failed("the node did not answer in time".into())));
    endpoint.shutdown(GOODBYE).await;
    let page = read?;
    if page.is_empty() {
        return Err(failed("the node sent nothing".into()));
    }
    *body = page;
    Ok(Outcome::Document {
        media_type: MEDIA_TYPE.into(),
        status: None,
    })
}

async fn ask(
    endpoint: &Endpoint,
    address: &Address<'_>,
    network: SocketAddr,
    deadline: Instant,
    limit: usize,
) -> Result<Vec<u8>, Outcome> {
    let network_failed = |error: std::io::Error| Outcome::GatewayFailed {
        message: format!("its Reticulum connection failed: {error}"),
    };
    let destination = AddressHash::from_bytes(address.destination);
    endpoint
        .attach_tcp_client(network)
        .await
        .map_err(network_failed)?;
    endpoint.request_path(destination);
    let peer = loop {
        if let Some(peer) = endpoint.resolve(destination) {
            break peer;
        }
        endpoint.next_announcement().await.map_err(network_failed)?;
    };
    let packed = limit.saturating_add(PACKING_BYTES);
    fetch_page_with_limits(
        endpoint,
        destination,
        peer,
        address.path.as_bytes(),
        FetchPageConfig {
            max_page_bytes: limit,
            transfer: ResourceTransferConfig {
                timeout: deadline.saturating_duration_since(Instant::now()),
                ..ResourceTransferConfig::default()
            },
        },
        ResourceReceiveLimits {
            max_encoded_bytes: packed,
            max_decoded_bytes: packed,
        },
    )
    .await
    .map_err(|error| Outcome::OriginFailed {
        message: error.to_string(),
        status: None,
    })
}
