use async_trait::async_trait;
use eidetic::{BlobFetcher, BlobSource, Error, Result};
use std::sync::Arc;
use transport::{BlobHash, BlobStore, IrohTransport, PeerID};

pub struct IrohFetcher {
    blobs: Arc<BlobStore>,
    transport: Arc<IrohTransport>,
}

impl IrohFetcher {
    pub fn new(blobs: Arc<BlobStore>, transport: Arc<IrohTransport>) -> Self {
        Self { blobs, transport }
    }

    async fn fetch_iroh(&self, ticket: &str) -> Result<Vec<u8>> {
        let (peer_id, blob_hash) = parse_ticket(ticket)?;
        if netfetcher::Network::shared().is_offline() {
            return Err(Error::new(format!(
                "iroh fetch {ticket}: {}",
                netfetcher::WireError::Offline
            )));
        }

        self.blobs
            .fetch_from(&self.transport, peer_id, blob_hash)
            .await
            .map_err(|e| Error::new(format!("iroh fetch {ticket}: {e:?}")))?;

        let bytes = self
            .blobs
            .get_bytes(blob_hash)
            .await
            .map_err(|e| Error::new(format!("iroh get_bytes {ticket}: {e:?}")))?;
        Ok(bytes.to_vec())
    }
}

#[async_trait(?Send)]
impl BlobFetcher for IrohFetcher {
    async fn fetch(&mut self, source: &BlobSource) -> Result<Option<Vec<u8>>> {
        match source {
            BlobSource::Iroh { ticket } => self.fetch_iroh(ticket).await.map(Some),
            _ => Ok(None),
        }
    }
}

fn parse_ticket(ticket: &str) -> Result<(PeerID, BlobHash)> {
    let (node_part, hash_part) = ticket
        .split_once('/')
        .ok_or_else(|| Error::new(format!("iroh ticket missing '/': {ticket}")))?;
    if node_part.len() != 64 {
        return Err(Error::new(format!(
            "iroh ticket node-id length {} != 64 hex chars",
            node_part.len()
        )));
    }
    if hash_part.len() != 64 {
        return Err(Error::new(format!(
            "iroh ticket blob-hash length {} != 64 hex chars",
            hash_part.len()
        )));
    }
    let node_bytes =
        decode_hex_32(node_part).map_err(|e| Error::new(format!("node-id hex: {e}")))?;
    let hash_bytes =
        decode_hex_32(hash_part).map_err(|e| Error::new(format!("blob-hash hex: {e}")))?;

    let peer_id = PeerID::from_bytes(&node_bytes)
        .map_err(|e| Error::new(format!("invalid node-id: {e:?}")))?;
    let blob_hash = BlobHash::from_bytes(hash_bytes);
    Ok((peer_id, blob_hash))
}

fn decode_hex_32(hex: &str) -> std::result::Result<[u8; 32], String> {
    let mut out = [0u8; 32];
    for (idx, pair) in hex.as_bytes().chunks(2).enumerate() {
        let s = std::str::from_utf8(pair).map_err(|_| "non-utf8 hex".to_string())?;
        out[idx] = u8::from_str_radix(s, 16).map_err(|_| format!("bad hex byte: {s}"))?;
    }
    Ok(out)
}

pub fn build_ticket(peer_id: PeerID, blob_hash: BlobHash) -> String {
    let mut out = String::with_capacity(129);
    for byte in peer_id.to_bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out.push('/');
    for byte in blob_hash.to_bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use identity::{IdentityProvider, InMemoryProvider};

    #[test]
    fn build_then_parse_ticket_round_trips() {
        let node_bytes = [0xAB; 32];
        let hash_bytes = [0xCD; 32];
        let provider = InMemoryProvider::from_seed(node_bytes);
        let peer_id = PeerID::from_public_key(provider.master_public_key());
        let blob_hash = BlobHash::from_bytes(hash_bytes);

        let ticket = build_ticket(peer_id, blob_hash);
        assert_eq!(ticket.len(), 129);
        assert!(ticket.contains('/'));

        let (parsed_node, parsed_hash) = parse_ticket(&ticket).unwrap();
        assert_eq!(parsed_node, peer_id);
        assert_eq!(parsed_hash, blob_hash);
    }

    #[test]
    fn parse_ticket_rejects_missing_slash() {
        let result = parse_ticket(&"a".repeat(128));
        assert!(result.is_err());
        assert!(format!("{}", result.unwrap_err()).contains("missing '/'"));
    }

    #[test]
    fn parse_ticket_rejects_wrong_length() {
        let short = format!("{}/{}", "a".repeat(60), "b".repeat(64));
        let result = parse_ticket(&short);
        assert!(result.is_err());
        assert!(format!("{}", result.unwrap_err()).contains("node-id length"));

        let short_hash = format!("{}/{}", "a".repeat(64), "b".repeat(60));
        let result = parse_ticket(&short_hash);
        assert!(result.is_err());
        assert!(format!("{}", result.unwrap_err()).contains("blob-hash length"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn fetch_returns_bytes_from_remote_peer() {
        let alice_provider = InMemoryProvider::from_seed([10; 32]);
        let bob_provider = InMemoryProvider::from_seed([20; 32]);

        let alice_kp = alice_provider.master_keypair().clone();
        let bob_kp = bob_provider.master_keypair().clone();

        let alice_blobs = Arc::new(BlobStore::new());
        let bob_blobs = Arc::new(BlobStore::new());

        let alice_transport = Arc::new(
            IrohTransport::builder(&alice_kp).blobs(&alice_blobs).loopback().bind()
                .await
                .expect("alice bind"),
        );
        let bob_transport = Arc::new(
            IrohTransport::builder(&bob_kp).blobs(&bob_blobs).loopback().bind()
                .await
                .expect("bob bind"),
        );

        alice_transport
            .add_peer(bob_transport.endpoint_addr().await.unwrap())
            .await
            .unwrap();
        bob_transport
            .add_peer(alice_transport.endpoint_addr().await.unwrap())
            .await
            .unwrap();

        let alice_peer_id = PeerID::from_public_key(alice_provider.master_public_key());

        let payload = Bytes::from_static(b"this blob lives on alice's machine");
        let blob_hash = alice_blobs.put_bytes(payload.clone()).await.unwrap();

        let ticket = build_ticket(alice_peer_id, blob_hash);
        let mut fetcher = IrohFetcher::new(bob_blobs.clone(), bob_transport.clone());
        let result = fetcher
            .fetch(&BlobSource::Iroh { ticket })
            .await
            .expect("fetch ok");
        let bytes = result.expect("Some");
        assert_eq!(bytes.as_slice(), payload.as_ref());
    }

    #[tokio::test]
    async fn falls_through_for_non_iroh_sources() {
        let provider = InMemoryProvider::from_seed([42; 32]);
        let kp = provider.master_keypair().clone();
        let blobs = Arc::new(BlobStore::new());
        let transport = Arc::new(
            IrohTransport::builder(&kp).blobs(&blobs).loopback().bind()
                .await
                .unwrap(),
        );
        let mut fetcher = IrohFetcher::new(blobs, transport);

        assert!(matches!(
            fetcher
                .fetch(&BlobSource::Local {
                    key: "blob:abc".to_string(),
                })
                .await,
            Ok(None)
        ));
        assert!(matches!(
            fetcher
                .fetch(&BlobSource::Https {
                    url: "https://example.test/x".to_string(),
                })
                .await,
            Ok(None)
        ));
        assert!(matches!(
            fetcher
                .fetch(&BlobSource::LocalOnlyRef {
                    local_ref: "host:/x".to_string(),
                })
                .await,
            Ok(None)
        ));
    }
}
