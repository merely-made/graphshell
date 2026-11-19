// SPDX-License-Identifier: MPL-2.0

//! A bounded whole-model ask on a selected resident. The client supplies the
//! same request ID on every retry and can pass the resulting run to another reader.

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use transport::{Alpn, P2pandaTransport, PeerID, Transport};

#[cfg(feature = "inference")]
pub(crate) mod server;

pub const ALPN: &str = "mere/whole-ask/v1";
pub const DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);
const FRAME_LIMIT: u32 = 128 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Submit {
        request_id: uuid::Uuid,
        question: String,
    },
    Get {
        run: String,
        offset: usize,
    },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    Accepted {
        executor: String,
        run: String,
    },
    Result {
        run: String,
        state: eidetic::models::inference::InferenceRunStatus,
        text: String,
        next_offset: Option<usize>,
        error: Option<String>,
    },
    Refused {
        reason: String,
    },
}

async fn read<T: serde::de::DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
) -> Result<T, String> {
    let bytes = notochord::read_frame(stream, FRAME_LIMIT)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

async fn write<T: Serialize>(
    stream: &mut (impl AsyncWrite + Unpin),
    value: &T,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    notochord::write_frame(stream, &bytes, FRAME_LIMIT)
        .await
        .map_err(|e| e.to_string())
}

pub async fn exchange(
    transport: &P2pandaTransport,
    peer: PeerID,
    request: &Request,
) -> Result<Reply, String> {
    tokio::time::timeout(DEADLINE, async {
        let mut stream = transport
            .connect(peer, Alpn::new(ALPN))
            .await
            .map_err(|e| e.to_string())?;
        write(&mut stream, request).await?;
        read(&mut stream).await
    })
    .await
    .map_err(|_| "whole ask timed out; retry with the same request ID".to_string())?
}
