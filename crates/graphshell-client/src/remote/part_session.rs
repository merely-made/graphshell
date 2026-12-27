//! One in-flight exchange on the ordinary discovered session and request ID
//! sequence. Neither a link-level acknowledgement nor an offer is a grant.
use super::*;
use chirograph::{ResourceChunkResponse, SessionStatus};
use parts::{Command, Download, Key, Room, Selection};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct PartSession {
    room: Option<Room>,
    upload: Option<Box<dyn Iterator<Item = ResourceChunkResponse> + Send + Sync>>,
    requested: Option<Uuid>,
    acknowledged: Option<Uuid>,
    download: Option<(Key, Download)>,
    reading: Option<(Key, Selection)>,
    negotiated: bool,
}

impl RemoteSession {
    pub fn part_view(&self) -> Option<&Room> {
        if self.is_closing() || self.mounted()?.status != SessionStatus::Live {
            return None;
        }
        self.parts.room.as_ref()
    }

    pub fn negotiate_parts(&mut self) -> Result<(), String> {
        if self.in_flight() {
            return Err("Wait for the current request".into());
        }
        self.parts = PartSession::default();
        self.part_invoke(Vec::new())
    }

    pub fn send_parts(&mut self, command: Command) -> Result<(), String> {
        if self.in_flight() {
            return Err("Wait for the current request".into());
        }
        let room = self.part_view().ok_or("Negotiate document parts first")?;
        if room.graph != command.graph || room.epoch != command.epoch {
            return Err("Wrong collection or retired session".into());
        }
        let session = self.session.clone().ok_or("No invitation mounted")?;
        let mut payloads = parts::packets(&command, session)?;
        let first = payloads.next().ok_or("empty command")?;
        let payload = chirograph::wire::encode(&first).map_err(|e| e.to_string())?;
        self.parts.upload = Some(Box::new(payloads));
        self.parts.requested = Some(command.request);
        self.parts.acknowledged = None;
        self.part_invoke(payload)
    }

    /// Authorization is consumed once, after a fresh view, and never survives
    /// disconnect. Callers still compare their request ID and current terms.
    pub fn take_part_acknowledgement(&mut self) -> Option<Uuid> {
        if self.in_flight() {
            return None;
        }
        self.part_view()?;
        self.parts.acknowledged.take()
    }

    pub fn read_parts(&mut self, key: Key) -> Result<(), String> {
        if self.in_flight() {
            return Err("Wait for the current request".into());
        }
        let session = self.session.clone().ok_or("No invitation mounted")?;
        let item = self
            .part_view()
            .ok_or("Negotiate document parts first")?
            .parts
            .item(key)?;
        let download = Download::new(session, item)?;
        self.parts.reading = None;
        self.parts.download = Some((key, download));
        self.next_part_chunk()
    }

    pub fn take_part_reading(&mut self) -> Option<(Key, Selection)> {
        if self.in_flight() {
            return None;
        }
        let (key, selection) = self.parts.reading.take()?;
        self.part_view()?
            .parts
            .item(key)
            .ok()?
            .available
            .then_some((key, selection))
    }

    fn next_part_chunk(&mut self) -> Result<(), String> {
        let (_, reading) = self.parts.download.as_ref().ok_or("No reading requested")?;
        let request = reading.next_request();
        let progress = self
            .driver
            .core_mut()
            .ok_or("Not connected")?
            .part_chunk(request)?;
        self.part_progress(progress)
    }

    fn part_invoke(&mut self, payload: Vec<u8>) -> Result<(), String> {
        let session = self.session.clone().ok_or("No invitation mounted")?;
        let core = self.driver.core_mut().ok_or("Not connected")?;
        let target = InstanceId(0);
        let advertised = core
            .current_actions(&session, target)?
            .into_iter()
            .find(|a| a.intent.0 == parts::INTENT && a.payload_schema == parts::SCHEMA)
            .ok_or("This invitation does not offer document parts")?;
        let progress = core.invoke_encoded(&session, target, &advertised, payload)?;
        self.part_progress(progress)
    }

    fn part_progress(&mut self, progress: Progress<Outcome>) -> Result<(), String> {
        let advance = self.driver.begin(progress)?;
        self.start(RemoteOp::Parts, Ok(advance));
        Ok(())
    }

    fn refresh_room(&mut self) -> Result<(), String> {
        let session = self.session.clone().ok_or("No invitation mounted")?;
        let core = self.driver.core_mut().ok_or("Not connected")?;
        let progress = core.resnapshot(&session)?;
        self.part_progress(progress)
    }

    fn resolve_room(&mut self) -> Result<(), String> {
        let session = self.session.clone().ok_or("No invitation mounted")?;
        let core = self.driver.core_mut().ok_or("Not connected")?;
        let progress = core.resolve(&session, InstanceId(0))?;
        self.part_progress(progress)
    }

    pub(super) fn parts_after_notice(&mut self) {
        // Presence, new deposits and permission updates can share the
        // revision of their containing graph. A scene-only resume can
        // therefore be current while its old inventory is retired.
        if self.parts.negotiated
            && let Err(error) = self.refresh_room()
        {
            self.fail(error);
        }
    }
    pub(super) fn finish_parts(&mut self, result: Outcome) -> Result<(), String> {
        match result {
            Outcome::Intent(result) => {
                match *result {
                    IntentResult::Accepted => {
                        if let Some(packet) = self.parts.upload.as_mut().and_then(|it| it.next()) {
                            let payload =
                                chirograph::wire::encode(&packet).map_err(|e| e.to_string())?;
                            return self.part_invoke(payload);
                        }
                        self.parts.negotiated = true;
                        self.form.status = "Accepted by collection".into();
                    },
                    IntentResult::Rejected { reason } => {
                        self.form.status = format!("Refused: {reason}");
                        self.parts.requested = None;
                    },
                    IntentResult::Stale { .. } => {
                        self.form.status = "Collection changed. Review again.".into();
                        self.parts.requested = None;
                    },
                }
                self.parts.upload = None;
                self.refresh_room()
            },
            Outcome::Resnapshotted => self.resolve_room(),
            Outcome::Resolved(resolved) => {
                let crate::ResolvedContent::PortableCard(card) = resolved.content else {
                    return Err("Expected a portable collection card".into());
                };
                let state = card
                    .values
                    .iter()
                    .find(|v| v.label == "graphshell.coop/state/v1")
                    .ok_or("Collection did not disclose a reading")?;
                let room: Room = serde_json::from_str(&state.value).map_err(|e| e.to_string())?;
                room.parts()?;
                let mounted = self.mounted().ok_or("Missing live projection")?;
                if mounted.status != SessionStatus::Live
                    || mounted.scene.epoch != room.epoch
                    || mounted.scene.revision != room.revision
                    || self.parts.room.as_ref().is_some_and(|old| {
                        old.graph != room.graph
                            || old.parts.owner != room.parts.owner
                            || old.parts.actor != room.parts.actor
                    })
                {
                    return Err("Collection, recipient or revision changed".into());
                }
                let member = room
                    .parts
                    .participants
                    .iter()
                    .find(|m| m.person == room.parts.actor)
                    .ok_or("Not admitted to this collection")?;
                room.parts.permissions.check(member.editor)?;
                if room.parts.permissions != member.permissions {
                    return Err("Inconsistent grant".into());
                }
                self.parts.room = Some(room);
                if self.parts.requested.is_some() {
                    self.parts.acknowledged = self.parts.requested.take();
                }
                Ok(())
            },
            Outcome::PartChunk(response) => {
                let (key, reader) = self.parts.download.as_mut().ok_or("No reading requested")?;
                if let Some(selection) = reader.accept(&response)? {
                    self.parts.reading = Some((*key, selection));
                    self.parts.download = None;
                    return self.refresh_room();
                }
                self.next_part_chunk()
            },
            _ => Err("Unexpected document-part reply".into()),
        }
    }
}
