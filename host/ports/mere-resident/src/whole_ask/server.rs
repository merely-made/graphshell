// SPDX-License-Identifier: MPL-2.0

use super::{ALPN, DEADLINE, Reply, Request, read, write};
use crate::settings::{hex32, parse_hex32};
use crate::sync::personal_sync_host::PersonalSyncHost;
use distillery::inference::{
    AskRequestV1, InferenceLane, InferenceLaneError, RunJournal, durable::PersonaRunJournal,
};
use eidetic::models::inference::InferenceRunStatus;
use muniment::RedbBackend;
use std::{collections::BTreeSet, sync::Arc};
use tokio::io::AsyncWriteExt;
use transport::{Alpn, PeerID};

pub(crate) struct Listener {
    host: Arc<PersonalSyncHost>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Listener {
    pub(crate) async fn open(
        host: Arc<PersonalSyncHost>,
        lane: InferenceLane,
        journal: Arc<PersonaRunJournal<RedbBackend>>,
        keys: &[String],
    ) -> Result<Self, String> {
        let allowed = keys
            .iter()
            .map(|key| parse_hex32(key))
            .collect::<Result<BTreeSet<_>, _>>()
            .map_err(|e| e.to_string())?;
        let network = host.stage_transport();
        network
            .register_bounded_alpn(Alpn::new(ALPN), 8, DEADLINE)
            .await
            .map_err(|e| e.to_string())?;
        let accepting = host.clone();
        let task = tokio::spawn(async move {
            let service = Service {
                target: accepting.node_id(),
                lane,
                journal,
            };
            while let Ok((session, arrived)) = accepting
                .stage_transport()
                .accept_observed(Alpn::new(ALPN))
                .await
            {
                let Some(peer) = session.peer else { continue };
                if !session.is_transport_authenticated() || !allowed.contains(&peer.to_bytes()) {
                    continue;
                }
                let _ = tokio::time::timeout_at(
                    arrived + DEADLINE,
                    service.serve(peer, session.stream),
                )
                .await;
            }
        });
        Ok(Self {
            host,
            task: Some(task),
        })
    }

    pub(crate) async fn close(mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
        self.host.stage_transport().stop_accepting(&Alpn::new(ALPN));
    }
}

struct Service {
    target: [u8; 32],
    lane: InferenceLane,
    journal: Arc<PersonaRunJournal<RedbBackend>>,
}

impl Service {
    async fn serve(
        &self,
        peer: PeerID,
        mut stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    ) -> Result<(), String> {
        let request = read(&mut stream).await?;
        let reply = self
            .handle(peer, request)
            .unwrap_or_else(|reason| Reply::Refused { reason });
        write(&mut stream, &reply).await?;
        stream.shutdown().await.map_err(|e| e.to_string())
    }

    fn handle(&self, peer: PeerID, request: Request) -> Result<Reply, String> {
        if self.lane.is_locked() || !self.journal.execution_permitted() {
            return Err("resident locked or personal graph key unavailable".into());
        }
        let executor = hex32(&self.target);
        let prefix = format!("whole-ask/{executor}/");
        match request {
            Request::Submit {
                request_id,
                question,
            } => {
                if question.is_empty() || question.len() > 16 * 1024 {
                    return Err("question must have 1 to 16384 UTF-8 bytes".into());
                }
                let mut hash = blake3::Hasher::new_derive_key("mere/whole-ask/request/v1");
                hash.update(&peer.to_bytes());
                hash.update(request_id.as_bytes());
                let run = format!("{prefix}{}", hash.finalize().to_hex());
                let expected = eidetic::ManifestId::of_blob(question.as_bytes());
                // The journal remains authoritative even while the resident is
                // rebuilding its in-memory table after a restart or unlock.
                let record = match self.journal.retained_record(&run) {
                    Ok(record) => record,
                    // This is the journal's explicit absence result. Storage,
                    // decryption and reconciliation errors must never dispatch.
                    Err(error) if error == "unknown retained run" => {
                        if self.lane.runs().session.is_none() {
                            return Err("model session unavailable".into());
                        }
                        match self.lane.ask(AskRequestV1 {
                            run: run.clone(),
                            question,
                        }) {
                            Ok(()) | Err(InferenceLaneError::DuplicateRun(_)) => {},
                            Err(error) => return Err(error.to_string()),
                        }
                        self.journal.retained_record(&run)?
                    },
                    Err(error) => return Err(error),
                };
                if record.question_blob != expected {
                    return Err("request ID already accepted with another question".into());
                }
                Ok(Reply::Accepted { executor, run })
            },
            Request::Get { run, offset } => {
                if run
                    .strip_prefix(&prefix)
                    .is_none_or(|id| id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    return Err("invalid whole-ask handle for this device".into());
                }
                let record = self.journal.retained_record(&run)?;
                let state = record.status;
                let text = match state {
                    InferenceRunStatus::Finished
                    | InferenceRunStatus::Cancelled
                    | InferenceRunStatus::Failed => {
                        let bytes = self
                            .journal
                            .resolve_evidence_blob(record.output_blob)?
                            .ok_or("retained output unavailable")?;
                        String::from_utf8(bytes).map_err(|e| e.to_string())?
                    },
                    _ => String::new(),
                };
                if !text.is_char_boundary(offset) {
                    return Err("invalid result byte offset".into());
                }
                let mut end = (offset + 16 * 1024).min(text.len());
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                Ok(Reply::Result {
                    run,
                    state,
                    text: text[offset..end].to_owned(),
                    next_offset: (end < text.len()).then_some(end),
                    error: record.error,
                })
            },
        }
    }
}
