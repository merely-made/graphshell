//! A NomadNet node with two pages, for checking a gateway by hand or from a browser test.
//! Prints its address and its Reticulum TCP interface once it can answer.

use std::sync::Arc;

use retinue::endpoint::Endpoint;
use retinue::identity::{IDENTITY_LEN, PrivateIdentity};
use retinue::nomadnet::StaticNode;

const INDEX: &[u8] = b">Tea house\n\nKettle on, door open.\n\n`[The guest book`:/page/guests.mu]\n";
const GUESTS: &[u8] = b">Guest book\n\nNobody has signed yet.\n";

fn identity() -> PrivateIdentity {
    let mut secret = [0; IDENTITY_LEN];
    getrandom::fill(&mut secret).expect("random bytes");
    PrivateIdentity::from_secret_bytes(&secret)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let endpoint = Endpoint::new(identity());
    let network = endpoint.listen_tcp(([127, 0, 0, 1], 0).into()).await?;
    let mut node = StaticNode::new();
    node.insert_page(b"/page/index.mu", INDEX.to_vec())?;
    node.insert_page(b"/page/guests.mu", GUESTS.to_vec())?;
    node.register(&endpoint);
    let address = node.destination(endpoint.identity());

    let visitor = Endpoint::new(identity());
    visitor.attach_tcp_client(network).await?;
    while visitor.resolve(address).is_none() {
        visitor.next_announcement().await?;
    }
    visitor.close();
    println!("{address} {network}");

    let node = Arc::new(node);
    loop {
        let mut accepted = endpoint.accept_resource().await?;
        let node = Arc::clone(&node);
        tokio::spawn(async move {
            if let Err(error) = node.serve_request(&mut accepted.session).await {
                eprintln!("{error}");
            }
        });
    }
}
