// SPDX-License-Identifier: MPL-2.0

//! Submit and retrieve a bounded inference ask over an authenticated resident connection.
use mere_resident::{
    settings::hex32,
    whole_ask::{Reply, Request, exchange},
};
use personae::{IdentityProvider, InMemoryProvider};
use std::io::Read;
use transport::P2pandaTransport;
use zeroize::Zeroizing;

const USAGE: &str = "djinn-ask KEY_FILE public-key | KEY_FILE submit TARGET_TICKET REQUEST_UUID < question.txt | KEY_FILE get TARGET_TICKET RUN";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, action, rest @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let mut seed = Zeroizing::new([0u8; 32]);
    let mut keyfile = std::fs::File::open(path)?;
    keyfile.read_exact(seed.as_mut())?;
    if keyfile.read(&mut [0u8; 1])? != 0 {
        return Err("agent key must contain exactly 32 binary bytes".into());
    }
    let key = InMemoryProvider::from_seed(*seed).derived_keypair(b"mere/whole-ask/agent/v1")?;
    if action == "public-key" && rest.is_empty() {
        println!("{}", hex32(&key.public_key().to_bytes()));
        return Ok(());
    }
    let [ticket, id] = rest else {
        return Err(USAGE.into());
    };
    let mut request = match action.as_str() {
        "submit" => {
            let request_id = uuid::Uuid::parse_str(id)?;
            let mut question = String::new();
            std::io::stdin().take(16385).read_to_string(&mut question)?;
            if question.is_empty() || question.len() > 16384 {
                return Err("question must have 1 to 16384 UTF-8 bytes".into());
            }
            Request::Submit {
                request_id,
                question,
            }
        },
        "get" => Request::Get {
            run: id.clone(),
            offset: 0,
        },
        _ => return Err(USAGE.into()),
    };
    let mut endpoint = P2pandaTransport::builder_for(&key);
    if let Some(url) = std::env::var_os("DJINN_ASK_RELAY_URL") {
        endpoint = endpoint.relay_url(url.to_str().ok_or("relay URL is not UTF-8")?.parse()?);
    }
    let transport = endpoint.bind().await?;
    let target = transport.add_peer_ticket(ticket).await?;
    let mut collected = String::new();
    loop {
        let mut reply = exchange(&transport, target, &request).await?;
        match &mut reply {
            Reply::Refused { reason } => return Err(reason.clone().into()),
            Reply::Result {
                run,
                text,
                next_offset,
                ..
            } if action == "get" && run == id => {
                collected.push_str(text);
                if let Some(offset) = *next_offset {
                    if offset != collected.len() || text.is_empty() {
                        return Err("invalid result continuation".into());
                    }
                    request = Request::Get {
                        run: run.clone(),
                        offset,
                    };
                    continue;
                }
                *text = collected;
            },
            Reply::Accepted { executor, .. }
                if action == "submit" && *executor == hex32(&target.to_bytes()) => {},
            _ => return Err("unexpected whole-ask reply".into()),
        }
        println!("{}", serde_json::to_string(&reply)?);
        break;
    }
    transport.close().await?;
    Ok(())
}
