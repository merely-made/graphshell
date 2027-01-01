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
    close
        .recv_timeout(Duration::from_secs(6))
        .expect("guest did not close its projection");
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
