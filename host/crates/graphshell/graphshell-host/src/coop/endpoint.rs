use super::*;
pub struct Endpoint<B> {
    owner: SharedOwner<B>,
    pub(super) context: AdmittedEndpointContext,
    resources: BTreeMap<ContentHash, Vec<u8>>,
    seen: Option<(Revision, ContentHash)>,
    served: Option<(Revision, ContentHash)>,
    invitation: Invitation,
    subscribed: bool,
    upload: parts::Upload,
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Endpoint<B> {
    pub fn new(owner: SharedOwner<B>, context: AdmittedEndpointContext) -> Result<Self, String> {
        let invitation = {
            let host = owner.lock().map_err(|_| "owner lock")?;
            host.guest(context.subject(), false)?;
            host.member(context.subject())?.invitation.clone()
        };
        Ok(Self {
            owner,
            context,
            resources: BTreeMap::new(),
            seen: None,
            served: None,
            invitation,
            subscribed: false,
            upload: Default::default(),
        })
    }
    fn current(&self, owner: &Owner<B>) -> Result<(), String> {
        if self.invitation != owner.member(self.context.subject())?.invitation {
            return Err("invitation retired".into());
        }
        Ok(())
    }

    fn data(&self) -> Result<Data, String> {
        let owner = self.owner.lock().map_err(|_| "owner lock")?;
        self.current(&owner)?;
        let mut data = owner.guest_data(self.context.subject())?;
        if !self.subscribed {
            data.parts = None;
        }
        Ok(data)
    }
    fn position(data: &Data) -> Result<(Revision, ContentHash), String> {
        let digest = if data.live.empty() {
            parts::digest(&data.parts)?
        } else {
            ContentHash::of(
                &serde_json::to_vec(&(&data.parts, &data.live)).map_err(|e| e.to_string())?,
            )
        };
        Ok((data.revision, digest))
    }
    pub fn request(&self) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: self.context.session().clone(),
            score: sceno::Score::new(sceno::Arrangement::Spiral(Default::default())),
        }
    }
    fn check_session(&self, session: &ProjectionSession) -> Result<(), String> {
        if session != self.context.session() {
            Err("projection names another session".into())
        } else {
            Ok(())
        }
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> ProjectionCatalog
    for Endpoint<B>
{
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Shared graph".into(),
            projections: vec![ProjectionOffer {
                label: "Invited graph".into(),
                request: self.request(),
            }],
        }
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> ProjectionSource for Endpoint<B> {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        self.check_session(&request.session)?;
        let data = self.data()?;
        let snapshot = snapshot(&data, request, &mut self.resources, true)?;
        self.seen = Some(Self::position(&data)?);
        self.served = self.seen;
        Ok(snapshot)
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> PresentationSource
    for Endpoint<B>
{
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        self.check_session(&request.session)?;
        if self.served != Some(Self::position(&self.data()?)?) {
            return Err("reading changed; refresh".into());
        }
        let bytes = self
            .resources
            .get(&request.resource)
            .ok_or("resource was not disclosed")?
            .clone();
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }
    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, String> {
        self.check_session(&request.session)?;
        if self.resources.contains_key(&request.resource) {
            let whole = self.resource(ResourceRequest {
                session: request.session,
                resource: request.resource,
            })?;
            return Ok(ResourceChunkResponse::slice(
                &whole,
                request.offset,
                request.length,
            ));
        }
        if !self.subscribed {
            return Err("negotiate document parts first".into());
        }
        let owner = self.owner.lock().map_err(|_| "owner lock")?;
        self.current(&owner)?;
        let actor = owner.guest(self.context.subject(), false)?;
        if owner.member(self.context.subject())?.items.is_some() {
            return Err("Item share".into());
        }
        owner.part_chunk(actor, request)
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> IntentSink for Endpoint<B> {
    type Error = String;
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        self.check_session(&intent.session)?;
        let mut owner = self.owner.lock().map_err(|_| "owner lock")?;
        self.current(&owner)?;
        let outcome = (|| {
            if intent.intent == shared_view::INTENT && intent.target == sceno::InstanceId(0) {
                if intent.payload.len() > 8192 || intent.observed_epoch != owner.epoch() {
                    return Err("Stale or oversized view update.".into());
                }
                let change =
                    chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
                return pollster::block_on(owner.view_change(
                    Some(self.context.subject()),
                    intent.session,
                    intent.observed_revision,
                    change,
                ));
            }
            if intent.intent == parts::INTENT && intent.target == sceno::InstanceId(0) {
                owner.guest(self.context.subject(), false)?;
                if owner.member(self.context.subject())?.items.is_some() {
                    return Err("Item shares do not include session parts.".into());
                }
                if intent.payload.is_empty() {
                    self.subscribed = true;
                    return Ok(());
                }
                if !self.subscribed || intent.payload.len() > 96 * 1024 {
                    return Err("unsupported part request".into());
                }
                let chunk = chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
                let Some(command) = self.upload.push(chunk, &intent.session)? else {
                    return Ok(());
                };
                if intent.observed_epoch != command.epoch
                    || intent.observed_revision != command.revision
                {
                    return Err("part observation mismatch".into());
                }
                return pollster::block_on(owner.guest_parts(
                    self.context.subject(),
                    intent.session,
                    command,
                ));
            }
            let root = owner.guest(self.context.subject(), true)?;
            if intent.intent != EDIT_INTENT
                || intent.target != sceno::InstanceId(0)
                || intent.payload.len() > 16384
            {
                return Err("action is not offered by this graph".into());
            }
            let edit: Edit =
                chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            if intent.observed_epoch != edit.epoch || intent.observed_revision != edit.revision {
                return Err("edit observation does not match invocation".into());
            }
            pollster::block_on(owner.edit(root, edit))
        })();
        Ok(match outcome {
            Ok(()) => IntentResult::Accepted,
            Err(reason) => IntentResult::Rejected { reason },
        })
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> ResumableProjectionSource
    for Endpoint<B>
{
    type Error = String;
    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, String> {
        self.resume_at(request, ProtocolVersion::V1)
    }
    fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, String> {
        self.check_session(&request.session)?;
        self.snapshot(ProjectionRequest {
            version,
            ..self.request()
        })
        .map(|s| ResumeReply::Snapshot(Box::new(s)))
    }
}
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> ProjectionNoticeSource
    for Endpoint<B>
{
    type Error = String;
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
        let data = self.data()?;
        let position = Self::position(&data)?;
        if self.seen != Some(position) {
            self.seen = Some(position);
            Ok(Some(CarrierNotice {
                session: self.context.session().clone(),
                epoch: data.epoch,
                revision: data.revision,
            }))
        } else {
            Ok(None)
        }
    }
}

impl<B> Drop for Endpoint<B> {
    fn drop(&mut self) {
        if let Ok(mut owner) = self.owner.lock() {
            owner
                .room
                .leave(self.invitation.guest.root(), Some(self.context.session()));
            owner
                .active
                .disconnect(self.invitation.guest.root(), Some(self.context.session()));
        }
    }
}

pub(super) fn snapshot(
    data: &Data,
    request: ProjectionRequest,
    resources: &mut BTreeMap<ContentHash, Vec<u8>>,
    native_edits: bool,
) -> Result<ProjectionSnapshot, String> {
    if request.version.common(ProtocolVersion::V1) != Some(request.version) {
        return Err("unsupported Co-op projection version".into());
    }
    let session = request.session;
    let card = PortableCardV1 {
        title: format!("Shared graph {}", data.graph.as_uuid()),
        values: vec![CardValueV1 {
            label: "graphshell.coop/state/v1".into(),
            value: serde_json::to_string(&data).map_err(|e| e.to_string())?,
        }],
        badges: vec![data.access.clone()],
        media: vec![],
    };
    let bytes = serde_json::to_vec(&card).map_err(|e| e.to_string())?;
    let hash = ContentHash::of(&bytes);
    resources.clear();
    resources.insert(hash, bytes.clone());
    let mut scene = sceno::Scene::new();
    let source = scene.intern_source(sceno::SourceRef::new(
        "graphshell.coop",
        data.graph.as_uuid().to_string(),
    ));
    scene.items.push(sceno::ProjectedItem {
        source,
        space: sceno::Scene::WORLD,
        transform: sceno::Transform2::default(),
        footprint: sceno::Footprint::Rect {
            size: sceno::Size2::new(1000., 700.),
        },
        representation: sceno::Representation::Card,
        layer: 0,
        visible: true,
        hit: None,
        channels: Vec::new(),
    });
    let key = PresentationKey("graph".into());
    let mut presentation = PresentationManifest::default();
    presentation.bindings.push(PresentationBinding {
        instance: sceno::InstanceId(0),
        key: key.clone(),
    });
    presentation.offers.insert(
        key,
        vec![PresentationOffer {
            codec: PresentationCodec::PortableCardV1,
            resource: hash,
            byte_size: bytes.len() as u64,
            requires: PresentationCapability::PortableCard,
            semantics: PresentationSemantics {
                label: format!(
                    "Shared graph {} · {} objects",
                    data.graph.as_uuid(),
                    data.nodes.len()
                ),
                role: SemanticRole::Graphic,
                bounds: BoundsRelationship::FitWithinFootprint,
                actions: vec![
                    AdvertisedAction {
                        intent: IntentReference(EDIT_INTENT.into()),
                        label: "Edit shared graph".into(),
                        explanation: "Save an attributed edit to this invited graph".into(),
                        payload_schema: EDIT_SCHEMA.into(),
                        input_form: None,
                        effect: IntentEffect::DomainTruth,
                        icon: None,
                    },
                    AdvertisedAction {
                        intent: IntentReference(parts::INTENT.into()),
                        label: "Document parts".into(),
                        explanation: "Read or act on disclosed contributions under your grants"
                            .into(),
                        payload_schema: parts::SCHEMA.into(),
                        input_form: None,
                        effect: IntentEffect::Curation,
                        icon: None,
                    },
                ],
            },
        }],
    );
    if data.live.items_only {
        for offer in presentation.offers.values_mut().flatten() {
            offer.semantics.actions.clear();
        }
    }
    if native_edits {
        for offer in presentation.offers.values_mut().flatten() {
            offer.semantics.actions.push(AdvertisedAction {
                intent: IntentReference(shared_view::INTENT.into()),
                label: "Shared view".into(),
                explanation: "Share a temporary position or suggest a change".into(),
                payload_schema: shared_view::INTENT.into(),
                input_form: None,
                effect: IntentEffect::Curation,
                icon: None,
            });
        }
    }
    if !native_edits {
        for offer in presentation.offers.values_mut().flatten() {
            offer
                .semantics
                .actions
                .retain(|a| a.intent.0 == parts::INTENT);
        }
    }
    Ok(ProjectionSnapshot {
        version: request.version,
        session,
        scene: scenotime::SceneSnapshot::from_dense(data.epoch, data.revision, scene)
            .map_err(|e| format!("{e:?}"))?,
        presentation,
        cache_policy: CachePolicy::default(),
    })
}
