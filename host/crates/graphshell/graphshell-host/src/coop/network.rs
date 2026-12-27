use super::*;

mod parts_protocol;
use crate::{
    carrier::{projection_alpn, projection_policy},
    endpoint_catalog::ResidentEndpointCatalog,
    network_carrier::dial_projection_session,
    projection_host::{ResidentProjectionHost, SelectedRoute},
};
use castellan_client::custody_identity::CustodyIdentity;
use notochord::{NetworkId, ProfileRef, TrustedRoot};
use ostiary::route::ResidentEndpointRoute;
use std::{path::Path, time::Duration};
use transport::{BindIps, IrohTransport, Transport};

pub fn profile() -> ProfileRef {
    ProfileRef {
        id: "mere.base".into(),
        revision: 1,
    }
}
pub fn identity(device_label: Option<String>) -> Result<Arc<CustodyIdentity>, String> {
    CustodyIdentity::connect_declared_timeout(
        graphshell_door::declaration::APP,
        graphshell_door::declaration::declaration(),
        std::time::Duration::from_secs(10),
    )
    .map(|identity| Arc::new(identity.with_device_label(device_label)))
    .map_err(|e| format!("identity pending: {e}"))
}
pub async fn bind(party: &dyn InvitationParty) -> Result<Arc<IrohTransport>, String> {
    bind_with_relays(party, &[], BindIps::WILDCARD).await
}

pub async fn bind_with_relays(
    party: &dyn InvitationParty,
    relays: &[transport::RelayUrl],
    bind: BindIps,
) -> Result<Arc<IrohTransport>, String> {
    let key = party.carrier(TERMS.label)?;
    let mut builder = IrohTransport::builder_for(&key)
        .alpns(vec![projection_alpn()])
        .bind_ips(bind);
    for relay in relays {
        builder = builder.relay_url(relay.clone());
    }
    let transport = builder
        .bind()
        .await
        .map(Arc::new)
        .map_err(|e| e.to_string())?;
    if !relays.is_empty() {
        let ready = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let address = transport.endpoint_addr().await.map_err(|e| e.to_string())?;
                if address.relay_urls().any(|url| relays.contains(url)) {
                    return Ok::<_, String>(());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .map_err(|_| "configured co-op relay did not become reachable".to_string())
        .and_then(|result| result);
        if let Err(error) = ready {
            let _ = transport.close().await;
            return Err(error);
        }
    }
    Ok(transport)
}
pub async fn card(
    party: &dyn InvitationParty,
    graph: SessionId,
    transport: &IrohTransport,
) -> Result<Card, String> {
    Ok(Card {
        version: crate::invitation::VERSION,
        session: *graph.as_uuid(),
        owner: Contact::create(party, &TERMS)?,
        ticket: transport.ticket().await.map_err(|e| e.to_string())?,
    })
}
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    muniment::atomic_file::write_bytes_with_backup(path, &bytes).map_err(|e| e.to_string())
}
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 65536 {
        return Err("handoff artifact is too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

pub fn host<B: pandect::graph_session::LegacyTransactionBackend + Clone + Send + 'static>(
    owner: SharedOwner<B>,
) -> Result<ResidentProjectionHost, String> {
    let root = owner.lock().map_err(|_| "owner lock")?.owner_root();
    host_signed_by(owner, &[root])
}

/// Serves invitations signed by any of `issuers`: the owner's main key and this machine's own.
pub fn host_signed_by<
    B: pandect::graph_session::LegacyTransactionBackend + Clone + Send + 'static,
>(
    owner: SharedOwner<B>,
    issuers: &[[u8; 32]],
) -> Result<ResidentProjectionHost, String> {
    let state = owner.lock().map_err(|_| "owner lock")?;
    let graph = state.graph_id();
    let root = state.owner_root();
    let revoked: Vec<_> = state
        .saved
        .members
        .iter()
        .filter_map(|grant| grant.revocation.clone())
        .collect();
    drop(state);
    let mut catalog = ResidentEndpointCatalog::new();
    let product = owner.clone();
    catalog
        .register_resumable_notifying("coop", "Shared graph", move |context| {
            Endpoint::new(product.clone(), context.clone())
        })
        .map_err(|e| e.to_string())?;
    let policy = projection_policy(
        NetworkId(network(root, graph)),
        issuers
            .iter()
            .map(|issuer| TrustedRoot {
                authority: root,
                issuer: *issuer,
            })
            .collect(),
        vec![profile()],
        Some(4),
    );
    let selector = Arc::new(
        move |principal: &notochord::AdmittedPrincipal, chain: &[SignedDelegationCertificate]| {
            owner
                .lock()
                .map_err(|_| "owner lock")?
                .admits(principal, chain)?;
            Ok(SelectedRoute {
                route: ResidentEndpointRoute::new("coop", Duration::from_millis(100))
                    .map_err(|e| e.to_string())?,
                application: Some("graphshell.coop".into()),
            })
        },
    );
    let host = ResidentProjectionHost::selecting(policy, catalog, selector);
    for revoked in revoked {
        host.revocations()
            .write()
            .map_err(|_| "ledger lock")?
            .fold(revoked.check().map_err(|e| format!("{e:?}"))?);
    }
    Ok(host)
}

pub struct Guest {
    pub invitation: Invitation,
    pump: graphshell_client::pump::ItemPump<<IrohTransport as Transport>::Stream>,
    runtime: tokio::runtime::Handle,
    next_id: u64,
    dirty: bool,
    negotiated: bool,
    request: ProjectionRequest,
    pub data: Option<Data>,
    _transport: Arc<IrohTransport>,
    _closing: CloseEndpoint,
}
mod closing;
use closing::CloseEndpoint;
impl Guest {
    pub fn peer_paths(&self) -> Result<Vec<transport::PeerPath>, String> {
        let peer = transport::PeerID::from_bytes(&self.invitation.owner.peer())
            .map_err(|e| e.to_string())?;
        self.runtime
            .block_on(self._transport.peer_paths(peer))
            .map_err(|e| e.to_string())
    }

    pub fn connect(
        runtime: &tokio::runtime::Runtime,
        party: &dyn InvitationParty,
        invitation: Invitation,
        card: Card,
    ) -> Result<Self, String> {
        card.check(&TERMS, &invitation)?;
        let carrier = party.carrier(TERMS.label)?.public_key().to_bytes();
        if carrier != invitation.guest.peer() {
            return Err("contact or invitation belongs to another graph or person".into());
        }
        let transport = runtime.block_on(bind(party))?;
        let peer = runtime
            .block_on(transport.add_peer_ticket(&card.ticket))
            .map_err(|e| e.to_string())?;
        if peer.to_bytes() != card.owner.peer() {
            return Err("contact ticket names another holder".into());
        }
        let hello = invitation.hello(&TERMS, party, profile(), transport.local_peer_id())?;
        let stream = runtime
            .block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(15),
                    dial_projection_session(&*transport, peer, &hello, &Default::default()),
                )
                .await
            })
            .map_err(|_| "connection timed out")?
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("admission refused: {e:?}"))?;
        let mut pump = graphshell_client::pump::ItemPump::new(stream);
        let opened = runtime
            .block_on(pump.open(CapabilityProfile::new([
                PresentationCapability::PortableCard,
            ])))
            .map_err(|e| e.to_string())?;
        if opened.descriptor.projections.len() != 1 {
            return Err("holder did not disclose exactly one graph".into());
        }
        let request = opened.descriptor.projections[0].request.clone();
        let mut guest = Self {
            invitation,
            pump,
            runtime: runtime.handle().clone(),
            next_id: 1,
            dirty: false,
            negotiated: false,
            request,
            data: None,
            _closing: CloseEndpoint(transport.clone(), runtime.handle().clone()),
            _transport: transport,
        };
        guest.refresh()?;
        Ok(guest)
    }
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, String> {
        let id = self.next_id;
        self.next_id += 1;
        let runtime = self.runtime.clone();
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(15), async {
                let item = chirograph::wire::encode(&CarrierRequest { id, body })
                    .map_err(|e| e.to_string())?;
                self.pump.send(&item).await.map_err(|e| e.to_string())?;
                loop {
                    let item = self
                        .pump
                        .recv()
                        .await
                        .map_err(|e| e.to_string())?
                        .ok_or("holder disconnected")?;
                    match chirograph::wire::decode::<CarrierOutput>(&item)
                        .map_err(|e| e.to_string())?
                    {
                        CarrierOutput::Notice(_) => self.dirty = true,
                        CarrierOutput::Response(response) if response.id == id => {
                            return response.body.map_err(|failure| failure.message);
                        },
                        CarrierOutput::Response(_) => {
                            return Err("holder answered another request".into());
                        },
                    }
                }
            })
            .await
            .map_err(|_| "holder response timed out".to_string())?
        })
    }
    pub fn poll(&mut self) -> Result<(), String> {
        let outcome = (|| {
            if !self.dirty {
                let runtime = self.runtime.clone();
                let item = runtime.block_on(async {
                    tokio::time::timeout(Duration::from_millis(100), self.pump.recv()).await
                });
                match item {
                    Err(_) => return Ok(()),
                    Ok(Err(error)) => return Err(error.to_string()),
                    Ok(Ok(None)) => return Err("holder disconnected".into()),
                    Ok(Ok(Some(item))) => match chirograph::wire::decode::<CarrierOutput>(&item)
                        .map_err(|e| e.to_string())?
                    {
                        CarrierOutput::Notice(notice) if notice.session == self.request.session => {
                            self.dirty = true
                        },
                        _ => return Err("unexpected idle session response".into()),
                    },
                }
            }
            self.refresh()
        })();
        if outcome.is_err() {
            self.data = None;
        }
        outcome
    }
    pub fn refresh(&mut self) -> Result<(), String> {
        // A concurrent Point, contribution or disconnect can retire the
        // presentation between Snapshot and Resource, even at the same
        // graph revision. Never replay a command or reuse the retired offer.
        for _ in 0..2 {
            match self.refresh_once() {
                Err(reason) if reason == "reading changed; refresh" => continue,
                result => return result,
            }
        }
        self.refresh_once()
    }

    fn refresh_once(&mut self) -> Result<(), String> {
        self.dirty = false;
        let outcome = (|| {
            let response = self
                .request(CarrierRequestBody::Snapshot(self.request.clone()))
                .map_err(|e| e.to_string())?;
            let CarrierResponseBody::Snapshot(snapshot) = response else {
                return Err("holder did not return the graph".into());
            };
            let offer = snapshot
                .presentation
                .offers
                .values()
                .next()
                .and_then(|o| o.first())
                .ok_or("graph has no presentation")?;
            if !self.negotiated
                && offer
                    .semantics
                    .actions
                    .iter()
                    .any(|a| a.intent.0 == parts::INTENT && a.payload_schema == parts::SCHEMA)
            {
                self.part_packet(snapshot.scene.epoch, snapshot.scene.revision, Vec::new())?;
                self.negotiated = true;
                return self
                    .refresh()
                    .and_then(|_| self.data.take().ok_or_else(|| "missing parts view".into()));
            }
            let response = self
                .request(CarrierRequestBody::Resource(ResourceRequest {
                    session: self.request.session.clone(),
                    resource: offer.resource,
                }))
                .map_err(|e| e.to_string())?;
            let CarrierResponseBody::Resource(resource) = response else {
                return Err("holder did not return graph content".into());
            };
            if ContentHash::of(&resource.bytes) != offer.resource {
                return Err("graph content hash mismatch".into());
            }
            let card: PortableCardV1 =
                serde_json::from_slice(&resource.bytes).map_err(|e| e.to_string())?;
            let value = card
                .values
                .iter()
                .find(|v| v.label == "graphshell.coop/state/v1")
                .ok_or("unknown graph presentation")?;
            let data: Data = serde_json::from_str(&value.value).map_err(|e| e.to_string())?;
            if *data.graph.as_uuid() != self.invitation.session
                || data.owner != hex(&self.invitation.owner.root())
                || data.epoch != snapshot.scene.epoch
                || data.revision != snapshot.scene.revision
                || data.guest.as_deref() != Some(hex(&self.invitation.guest.root()).as_str())
                || self.negotiated
                    && !data.parts().is_ok_and(|view| {
                        view.actor == self.invitation.guest.root()
                            && view.owner == self.invitation.owner.root()
                            && view.permissions.check(self.invitation.write).is_ok()
                    })
            {
                return Err("holder returned a different graph or revision".into());
            }
            Ok(data)
        })();
        match outcome {
            Ok(data) => {
                self.data = Some(data);
                Ok(())
            },
            Err(reason) => {
                self.data = None;
                Err(reason)
            },
        }
    }
    pub fn edit(&mut self, edit: Edit) -> Result<(), String> {
        let invocation = IntentInvocation {
            session: self.request.session.clone(),
            target: sceno::InstanceId(0),
            intent: EDIT_INTENT.into(),
            observed_epoch: edit.epoch,
            observed_revision: edit.revision,
            payload: chirograph::wire::encode(&edit).map_err(|e| e.to_string())?,
        };
        let response = self
            .request(CarrierRequestBody::Intent(invocation))
            .map_err(|e| e.to_string())?;
        match response {
            CarrierResponseBody::Intent(IntentResult::Accepted) => self.refresh(),
            CarrierResponseBody::Intent(other) => Err(format!("save refused: {other:?}")),
            other => Err(format!("unexpected save response: {other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{admission::open_session_for, network_carrier::projection_binding};
    use notochord::{RequestedAction, TrafficClass};

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_unreachable_configured_relay_cannot_produce_a_lan_only_contact() {
        let identity = personae::InMemoryProvider::from_seed([0x71; 32]);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let relay = format!("http://{address}/").parse().unwrap();
        let result = bind_with_relays(&identity, &[relay], BindIps::LOOPBACK).await;
        assert!(matches!(result, Err(error) if error.contains("configured co-op relay")));
        drop(listener);
    }
    #[test]
    fn real_carrier_binds_the_guest_scope_and_revocation() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (mut owner, a, b, _) =
            runtime.block_on(crate::coop::tests::fixture(muniment::MemoryBackend::new()));
        let invitation = runtime
            .block_on(owner.invite(
                &a,
                Contact::create(&b, &TERMS).unwrap(),
                true,
                now_ms() + 120000,
            ))
            .unwrap();
        let shared = Arc::new(Mutex::new(owner));
        let transport = runtime
            .block_on(bind_with_relays(&a, &[], BindIps::LOOPBACK))
            .unwrap();
        let contact = runtime
            .block_on(card(&a, SessionId(invitation.session), &transport))
            .unwrap();
        let mut host = host(shared.clone()).unwrap();
        let ledger = host.revocations().clone();
        let (ended, close) = std::sync::mpsc::channel();
        let served = runtime.spawn(async move {
            loop {
                match host.accept_one(&*transport, now_ms).await {
                    Ok(Ok(session)) => {
                        let ended = ended.clone();
                        tokio::spawn(async move {
                            let _ = session.finished().await;
                            let _ = ended.send(());
                        });
                    },
                    Ok(Err(_)) => {},
                    Err(_) => break,
                }
            }
        });
        drop(Guest::connect(&runtime, &b, invitation.clone(), contact.clone()).unwrap());
        close.recv_timeout(Duration::from_secs(6)).expect("guest did not close its projection");
        let mut guest = Guest::connect(&runtime, &b, invitation.clone(), contact.clone()).unwrap();
        assert_eq!(guest.data.as_ref().unwrap().nodes.len(), 0);
        let edit = guest.data.as_ref().unwrap().edit(Operation::Add {
            id: Uuid::new_v4(),
            address: "https://network.test/shared".into(),
            title: "Guest over admitted carrier".into(),
        });
        guest.edit(edit).unwrap();
        assert_eq!(guest.data.as_ref().unwrap().nodes.len(), 1);
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .graph()
                .unwrap()
                .changes()
                .last()
                .unwrap()
                .author
                .id,
            format!("personae:{}", hex(&b.master_public_key().to_bytes()))
        );
        let edit = shared.lock().unwrap().owner_data().edit(Operation::Add {
            id: Uuid::new_v4(),
            address: "https://network.test/owner-live".into(),
            title: "Pushed holder edit".into(),
        });
        runtime
            .block_on(shared.lock().unwrap().edit_owner(edit))
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while guest.data.as_ref().unwrap().nodes.len() != 2 && std::time::Instant::now() < deadline
        {
            guest.poll().unwrap();
        }
        assert_eq!(
            guest.data.as_ref().unwrap().nodes.len(),
            2,
            "idle guest consumes the pushed revision without a snapshot poll"
        );
        let mut foreign = guest.request.clone();
        foreign.session = ProjectionSession("another-graph".into());
        assert!(
            guest
                .request(CarrierRequestBody::Snapshot(foreign))
                .is_err()
        );
        let wrong = personae::InMemoryProvider::from_seed([91; 32]);
        let wrong_transport = runtime
            .block_on(bind_with_relays(&wrong, &[], BindIps::LOOPBACK))
            .unwrap();
        let peer = runtime
            .block_on(wrong_transport.add_peer_ticket(&contact.ticket))
            .unwrap();
        let key = wrong.carrier(TERMS.label).unwrap();
        let signing = personae::InMemoryProvider::from_seed(key.to_seed());
        let hello = open_session_for(
            &signing,
            NetworkId(network(
                invitation.owner.root(),
                SessionId(invitation.session),
            )),
            profile(),
            RequestedAction {
                domain: DOMAIN.into(),
                path: path(SessionId(invitation.session)),
                action: "connect".into(),
            },
            TrafficClass::Interactive,
            [71; 32],
            &projection_binding(wrong_transport.local_peer_id()),
            vec![invitation.grant.clone()],
        )
        .unwrap();
        assert!(
            runtime
                .block_on(dial_projection_session(
                    &*wrong_transport,
                    peer,
                    &hello,
                    &Default::default()
                ))
                .unwrap()
                .is_err()
        );
        let key = b.carrier(TERMS.label).unwrap();
        let signing = personae::InMemoryProvider::from_seed(key.to_seed());
        let hello = open_session_for(
            &signing,
            NetworkId(network(
                invitation.owner.root(),
                SessionId(invitation.session),
            )),
            profile(),
            RequestedAction {
                domain: DOMAIN.into(),
                path: path(SessionId::new()),
                action: "connect".into(),
            },
            TrafficClass::Interactive,
            [72; 32],
            &projection_binding(guest._transport.local_peer_id()),
            vec![invitation.grant.clone()],
        )
        .unwrap();
        assert!(
            runtime
                .block_on(dial_projection_session(
                    &*guest._transport,
                    peer,
                    &hello,
                    &Default::default()
                ))
                .unwrap()
                .is_err(),
            "the invited person cannot widen the graph route"
        );
        runtime.block_on(shared.lock().unwrap().revoke(&a)).unwrap();
        let revoked = shared.lock().unwrap().revocation().cloned().unwrap();
        ledger.write().unwrap().fold(revoked.check().unwrap());
        assert!(guest.refresh().is_err());
        assert!(guest.data.is_none());
        drop(guest);
        assert!(Guest::connect(&runtime, &b, invitation, contact).is_err());
        served.abort();
    }
}
