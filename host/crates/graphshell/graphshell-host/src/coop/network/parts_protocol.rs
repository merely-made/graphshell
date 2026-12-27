use super::*;

impl Guest {
    pub(super) fn part_packet(
        &mut self,
        observed_epoch: SceneEpoch,
        observed_revision: Revision,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        let request = IntentInvocation {
            session: self.request.session.clone(),
            target: sceno::InstanceId(0),
            observed_epoch,
            observed_revision,
            intent: parts::INTENT.into(),
            payload,
        };
        match self.request(CarrierRequestBody::Intent(request))? {
            CarrierResponseBody::Intent(IntentResult::Accepted) => Ok(()),
            CarrierResponseBody::Intent(IntentResult::Rejected { reason }) => Err(reason),
            _ => Err("unsupported document parts".into()),
        }
    }
    pub fn parts(&mut self, command: parts::Command) -> Result<(), String> {
        if !self.negotiated {
            return Err("negotiate document parts first".into());
        }
        for packet in parts::packets(&command, self.request.session.clone())? {
            let payload = chirograph::wire::encode(&packet).map_err(|e| e.to_string())?;
            if let Err(e) = self.part_packet(command.epoch, command.revision, payload) {
                let _ = self.refresh();
                return Err(e);
            }
        }
        self.refresh()
    }
    pub fn read_parts(&mut self, key: parts::Key) -> Result<parts::Selection, String> {
        let item = self
            .data
            .as_ref()
            .ok_or("guest disconnected")?
            .parts()?
            .item(key)?;
        let mut download = parts::Download::new(self.request.session.clone(), item)?;
        loop {
            let CarrierResponseBody::ResourceChunk(chunk) =
                self.request(CarrierRequestBody::ResourceChunk(download.next_request()))?
            else {
                return Err("missing reading chunk".into());
            };
            if let Some(selection) = download.accept(&chunk)? {
                return Ok(selection);
            }
        }
    }
}
