use chirograph::{
    CarrierRequestBody, CarrierResponseBody, ContentHash, IntentInvocation, IntentResult,
    MAX_RESOURCE_CHUNK_BYTES, ProjectionSession, ResourceChunkRequest, Revision, SceneEpoch,
};
use muniment::{StoreError, WriteOp};
use ostiary::app_client::AppClientError;
use sceno::InstanceId;

use super::{
    LOG_BUSY, LOG_CALL_INTENT, LogAnswer, LogCall, LogOp, LogReply, LogUse, MAX_BATCH_BYTES,
    MAX_PART_BYTES, encode_writes, split_values, unframe,
};
use crate::projection::AppBrokerClient;

#[derive(Debug)]
pub enum LogDoorError {
    Door(AppClientError),
    Busy,
    Refused(String),
    Unexpected(String),
}

impl std::fmt::Display for LogDoorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Door(error) => write!(f, "the shared store: {error}"),
            Self::Busy => f.write_str(LOG_BUSY),
            Self::Refused(reason) => write!(f, "the shared store refused: {reason}"),
            Self::Unexpected(reason) => {
                write!(f, "the shared store gave an unexpected reply: {reason}")
            },
        }
    }
}

impl std::error::Error for LogDoorError {}

impl From<AppClientError> for LogDoorError {
    fn from(error: AppClientError) -> Self {
        Self::Door(error)
    }
}

impl From<LogDoorError> for StoreError {
    fn from(error: LogDoorError) -> Self {
        Self::Backend(error.to_string())
    }
}

fn unexpected(reason: impl Into<String>) -> LogDoorError {
    LogDoorError::Unexpected(reason.into())
}

pub struct LogDoorClient {
    client: AppBrokerClient,
    session: ProjectionSession,
    next_call: u64,
    generation: u64,
}

impl LogDoorClient {
    pub async fn open(used: &LogUse) -> Result<Self, LogDoorError> {
        Self::open_at(used, used.route()?).await
    }
    pub(super) async fn open_at(
        used: &LogUse,
        route: ostiary::app_admission::AppRouteId,
    ) -> Result<Self, LogDoorError> {
        let mut client = AppBrokerClient::open_declared_route_at(
            &used.endpoint,
            used.app.clone(),
            route,
            used.declaration.clone(),
        )
        .await?;
        let session = client
            .open_session()
            .await?
            .descriptor
            .projections
            .into_iter()
            .next()
            .ok_or_else(|| unexpected("the route offered no projection"))?
            .request
            .session;
        let mut opened = Self {
            client,
            session,
            next_call: 1,
            generation: 0,
        };
        opened.done(LogOp::State).await?;
        Ok(opened)
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    async fn call(&mut self, op: LogOp) -> Result<(LogAnswer, Vec<u8>), LogDoorError> {
        let call = self.next_call;
        self.next_call += 1;
        let payload = chirograph::wire::encode(&LogCall { call, op })
            .map_err(|error| unexpected(error.to_string()))?;
        let answer = ContentHash::of(&payload);
        let body = self
            .client
            .request_body(CarrierRequestBody::Intent(IntentInvocation {
                session: self.session.clone(),
                target: InstanceId(0),
                observed_epoch: SceneEpoch(1),
                observed_revision: Revision(1),
                intent: LOG_CALL_INTENT.into(),
                payload,
            }))
            .await?;
        match body {
            CarrierResponseBody::Intent(IntentResult::Accepted) => {},
            CarrierResponseBody::Intent(IntentResult::Rejected { reason }) => {
                return Err(match reason == LOG_BUSY {
                    true => LogDoorError::Busy,
                    false => LogDoorError::Refused(reason),
                });
            },
            other => return Err(unexpected(format!("a call answered with {other:?}"))),
        }
        let bytes = self.answer(answer).await?;
        let (reply, rest) = unframe::<LogReply>(&bytes).map_err(LogDoorError::Unexpected)?;
        self.generation = reply.generation;
        Ok((reply.answer, rest.to_vec()))
    }

    async fn answer(&mut self, resource: ContentHash) -> Result<Vec<u8>, LogDoorError> {
        let mut bytes = Vec::new();
        loop {
            let offset = bytes.len() as u64;
            let body = self
                .client
                .request_body(CarrierRequestBody::ResourceChunk(ResourceChunkRequest {
                    session: self.session.clone(),
                    resource,
                    offset,
                    length: MAX_RESOURCE_CHUNK_BYTES,
                }))
                .await?;
            let CarrierResponseBody::ResourceChunk(chunk) = body else {
                return Err(unexpected("an answer did not arrive in parts"));
            };
            if chunk.resource != resource || chunk.offset != offset {
                return Err(unexpected("an answer arrived out of order"));
            }
            let part = chunk
                .decode()
                .ok_or_else(|| unexpected("part of an answer failed its hash"))?;
            if part.is_empty() && offset < chunk.total_len {
                return Err(unexpected("an answer stopped early"));
            }
            bytes.extend_from_slice(&part);
            if bytes.len() as u64 >= chunk.total_len {
                return Ok(bytes);
            }
        }
    }

    pub async fn done(&mut self, op: LogOp) -> Result<(), LogDoorError> {
        match self.call(op).await? {
            (LogAnswer::Done, _) => Ok(()),
            (other, _) => Err(unexpected(format!("{other:?}"))),
        }
    }

    pub async fn keys(&mut self, op: LogOp) -> Result<Vec<String>, LogDoorError> {
        match self.call(op).await? {
            (LogAnswer::Keys { keys }, _) => Ok(keys),
            (other, _) => Err(unexpected(format!("{other:?}"))),
        }
    }

    pub async fn values(
        &mut self,
        keys: Vec<String>,
    ) -> Result<Vec<Option<Vec<u8>>>, LogDoorError> {
        let asked = keys.len();
        match self.call(LogOp::Get { keys }).await? {
            (LogAnswer::Values { lengths }, rest) if lengths.len() == asked => {
                split_values(&lengths, &rest).map_err(LogDoorError::Unexpected)
            },
            (other, _) => Err(unexpected(format!("{other:?}"))),
        }
    }

    pub async fn apply(&mut self, writes: &[WriteOp]) -> Result<(), LogDoorError> {
        let batch = encode_writes(writes).map_err(LogDoorError::Unexpected)?;
        let len = batch.len() as u64;
        if len > MAX_BATCH_BYTES {
            return Err(LogDoorError::Refused(format!(
                "one change may hold at most {MAX_BATCH_BYTES} bytes"
            )));
        }
        for (index, part) in batch.chunks(MAX_PART_BYTES).enumerate() {
            self.done(LogOp::Part {
                offset: (index * MAX_PART_BYTES) as u64,
                bytes: part.to_vec(),
            })
            .await?;
        }
        self.done(LogOp::Apply {
            len,
            hash: ContentHash::of(&batch).to_string(),
        })
        .await
    }

    pub async fn close(self) -> Result<(), LogDoorError> {
        Ok(self.client.close().await?)
    }
}
