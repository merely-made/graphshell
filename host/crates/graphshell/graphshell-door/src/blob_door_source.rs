use std::io;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::sync::Mutex;
use transport::blob_source::{BaoReader, BlobSource, chunk_ranges_to_intervals};
use transport::{BlobHash, BlobScope};

use crate::blob_door::{BaoRead, BlobDoorClient, BlobDoorError, ChunkInterval};

pub struct DoorBlobSource {
    client: Arc<Mutex<BlobDoorClient>>,
}

impl DoorBlobSource {
    pub fn new(client: BlobDoorClient) -> Arc<Self> {
        Arc::new(Self {
            client: Arc::new(Mutex::new(client)),
        })
    }

    pub async fn bind_scope(&self, scope: BlobScope) -> Result<u64, BlobDoorError> {
        self.client.lock().await.bind_scope(scope.to_bytes()).await
    }
}

fn other(error: BlobDoorError) -> io::Error {
    io::Error::other(error.to_string())
}

struct DoorBao {
    client: Arc<Mutex<BlobDoorClient>>,
    read: BaoRead,
}

#[async_trait]
impl BaoReader for DoorBao {
    async fn next(&mut self) -> io::Result<Option<Bytes>> {
        let mut client = self.client.lock().await;
        match client.bao_next(&mut self.read).await.map_err(other)? {
            Some(piece) => Ok(Some(Bytes::from(piece))),
            None => Ok(None),
        }
    }
}

#[async_trait]
impl BlobSource for DoorBlobSource {
    async fn allows(&self, scope: BlobScope, peer: &[u8; 32], hash: BlobHash) -> bool {
        self.client
            .lock()
            .await
            .allows(scope.to_bytes(), *peer, hash.to_bytes())
            .await
            .unwrap_or(false)
    }

    async fn children(&self, hash: BlobHash) -> io::Result<Vec<BlobHash>> {
        let bytes = self
            .client
            .lock()
            .await
            .read(hash.to_bytes())
            .await
            .map_err(other)?;
        if bytes.len() % 32 != 0 {
            return Err(io::Error::other("not a hash sequence"));
        }
        Ok(bytes
            .chunks_exact(32)
            .map(|child| BlobHash::from_bytes(child.try_into().expect("32 bytes")))
            .collect())
    }

    async fn export_bao(
        &self,
        scope: BlobScope,
        peer: &[u8; 32],
        hash: BlobHash,
        ranges: transport::blob_source::ChunkRanges,
    ) -> io::Result<Box<dyn BaoReader>> {
        let intervals = chunk_ranges_to_intervals(&ranges)
            .into_iter()
            .map(|(start, end)| ChunkInterval { start, end })
            .collect();
        let read = self
            .client
            .lock()
            .await
            .bao_open(scope.to_bytes(), *peer, hash.to_bytes(), intervals)
            .await
            .map_err(other)?;
        Ok(Box::new(DoorBao {
            client: Arc::clone(&self.client),
            read,
        }))
    }
}
