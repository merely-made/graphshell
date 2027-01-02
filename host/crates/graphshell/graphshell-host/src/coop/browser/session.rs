use super::*;

/// One browser identity, one negotiated projection. It cannot enumerate other
/// app endpoints, edit the source, or access arbitrary resources on the host.
pub(super) struct Bound {
    context: AdmittedEndpointContext,
    participant: Box<dyn Scoped>,
    active: Arc<AtomicBool>,
    expires: u64,
    seen: Option<(Revision, ContentHash)>,
    served: Option<(Revision, ContentHash)>,
    resources: BTreeMap<ContentHash, Vec<u8>>,
    subscribed: bool,
    upload: parts::Upload,
}
impl Bound {
    pub(super) fn new(
        context: AdmittedEndpointContext,
        participant: Box<dyn Scoped>,
        active: Arc<AtomicBool>,
        expires: u64,
    ) -> Self {
        Self {
            context,
            participant,
            active,
            expires,
            seen: None,
            served: None,
            resources: Default::default(),
            subscribed: false,
            upload: Default::default(),
        }
    }
    fn check(&self, session: &ProjectionSession) -> Result<(), String> {
        if session != self.context.session()
            || !self.active.load(Ordering::Acquire)
            || self.expires <= now_ms()
        {
            return Err("Browser projection unavailable".into());
        }
        Ok(())
    }
    fn request(&self) -> ProjectionRequest {
        ProjectionRequest {
            session: self.context.session().clone(),
            version: ProtocolVersion::V1,
            score: sceno::Score::new(sceno::Arrangement::Spiral(Default::default())),
        }
    }
    fn data(&mut self) -> Result<Data, String> {
        self.check(self.context.session())?;
        let mut data = self.participant.data()?;
        data.record_actions.clear();
        if !self.subscribed {
            data.parts = None
        }
        Ok(data)
    }
    fn position(data: &Data) -> Result<(Revision, ContentHash), String> {
        Ok((data.revision, parts::digest(&data.parts)?))
    }
}
impl ProjectionCatalog for Bound {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Invited graph".into(),
            projections: vec![ProjectionOffer {
                label: "Document parts".into(),
                request: self.request(),
            }],
        }
    }
}
impl ProjectionSource for Bound {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        self.check(&request.session)?;
        let data = self.data()?;
        let snapshot =
            super::super::endpoint::snapshot(&data, request, &mut self.resources, false)?;
        self.seen = Some(Self::position(&data)?);
        self.served = self.seen;
        Ok(snapshot)
    }
}
impl PresentationSource for Bound {
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        self.check(&request.session)?;
        let current = Self::position(&self.data()?)?;
        if self.served != Some(current) {
            return Err("Collection changed; refresh".into());
        }
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes: self
                .resources
                .get(&request.resource)
                .ok_or("Undisclosed resource")?
                .clone(),
        })
    }
    fn resource_chunk(
        &mut self,
        req: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, String> {
        self.check(&req.session)?;
        if self.resources.contains_key(&req.resource) {
            return Ok(ResourceChunkResponse::slice(
                &self.resource(ResourceRequest {
                    session: req.session,
                    resource: req.resource,
                })?,
                req.offset,
                req.length,
            ));
        }
        if !self.subscribed {
            return Err("Negotiate document parts first".into());
        }
        self.participant.chunk(req)
    }
}
impl IntentSink for Bound {
    type Error = String;
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        self.check(&intent.session)?;
        let outcome = (|| -> Result<(), String> {
            if intent.intent != parts::INTENT
                || intent.target != sceno::InstanceId(0)
                || intent.payload.len() > 96 * 1024
            {
                return Err("Only disclosed document commands are available".into());
            }
            if intent.payload.is_empty() {
                self.participant.data()?.parts()?;
                self.subscribed = true;
                return Ok(());
            }
            if !self.subscribed {
                return Err("Negotiate document parts first".into());
            }
            let packet = chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            if let Some(command) = self.upload.push(packet, &intent.session)? {
                if command.epoch != intent.observed_epoch
                    || command.revision != intent.observed_revision
                {
                    return Err("Part observation mismatch".into());
                }
                self.participant.act(command)?;
            }
            Ok(())
        })();
        Ok(match outcome {
            Ok(()) => IntentResult::Accepted,
            Err(reason) => IntentResult::Rejected { reason },
        })
    }
}
impl ResumableProjectionSource for Bound {
    type Error = String;
    fn resume(&mut self, req: ResumeRequest) -> Result<ResumeReply, String> {
        self.resume_at(req, ProtocolVersion::V1)
    }
    fn resume_at(
        &mut self,
        req: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, String> {
        self.check(&req.session)?;
        self.snapshot(ProjectionRequest {
            version,
            ..self.request()
        })
        .map(|s| ResumeReply::Snapshot(Box::new(s)))
    }
}
impl ProjectionNoticeSource for Bound {
    type Error = String;
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
        let data = self.data()?;
        let position = Self::position(&data)?;
        if self.seen == Some(position) {
            return Ok(None);
        }
        self.seen = Some(position);
        Ok(Some(CarrierNotice {
            session: self.context.session().clone(),
            epoch: data.epoch,
            revision: data.revision,
        }))
    }
}
