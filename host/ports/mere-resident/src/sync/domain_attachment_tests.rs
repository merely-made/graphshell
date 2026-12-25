use chirograph::{IntentInvocation, IntentResult, ProjectionSnapshot};
use graphshell_endpoint::{
    IntentSink, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
};
use graphshell_host::endpoint_catalog::ResidentEndpointSession;
use mere_overmap::wire::{self, SessionsActionV1};

fn sessions(door: &mut ResidentEndpointSession) -> ProjectionSnapshot {
    let request = door
        .describe()
        .projections
        .into_iter()
        .find(|p| p.request.session.0 == wire::MERE_SESSIONS)
        .unwrap()
        .request;
    door.snapshot(request).unwrap()
}

fn invoke(
    door: &mut ResidentEndpointSession,
    frame: &ProjectionSnapshot,
    target: sceno::InstanceId,
    intent: &str,
    action: SessionsActionV1,
) {
    assert_eq!(
        door.invoke(IntentInvocation {
            session: frame.session.clone(),
            target,
            observed_epoch: frame.scene.epoch,
            observed_revision: frame.scene.revision,
            intent: intent.into(),
            payload: chirograph::wire::encode(&action).unwrap(),
        })
        .unwrap(),
        IntentResult::Accepted
    );
}

pub(super) fn check(door: &mut ResidentEndpointSession, original: catchment::SessionId) {
    let frame = sessions(door);
    invoke(
        door,
        &frame,
        sceno::InstanceId(0),
        wire::MINT_SESSION_INTENT,
        SessionsActionV1::mint(None),
    );
    let before = sessions(door);
    while door.poll_notice().unwrap().is_some() {}
    let target = before
        .presentation
        .bindings
        .iter()
        .find(|binding| binding.key.0 == original.as_uuid().to_string())
        .unwrap()
        .instance;
    invoke(
        door,
        &before,
        target,
        wire::ATTACH_SESSION_INTENT,
        SessionsActionV1::on(original),
    );
    let notice = door
        .poll_notice()
        .unwrap()
        .expect("attachment emits a sessions notice");
    assert_eq!(notice.session, before.session);
    let after = sessions(door);
    assert_ne!(
        (before.scene.epoch, before.scene.revision),
        (after.scene.epoch, after.scene.revision)
    );
    assert_eq!(
        (notice.epoch, notice.revision),
        (after.scene.epoch, after.scene.revision)
    );
}

pub(super) async fn parked<B: muniment::Backend + Clone + Send + Sync + 'static>(
    live: &super::GraphReplica<B>,
    mint: super::RevisionId,
    head: super::RevisionId,
) {
    use catchment::replica::{DomainLog, entry, envelope};
    let log = DomainLog::new(live.protection.record.id, muniment::MemoryBackend::new());
    let ops = live.log.operations().await.unwrap();
    let first = ops.iter().find(|op| op.hash.as_bytes() == &mint).unwrap();
    let second = ops.iter().find(|op| op.hash.as_bytes() == &head).unwrap();
    let alternate = live
        .sign(&log, &[entry(first)], &envelope(first).unwrap())
        .unwrap();
    for later in [second, &alternate] {
        assert!(!super::accept(&live.transport, &log, &live.place, later).await.unwrap());
    }
    let (parked, _) = live.fold(&log, Default::default()).await.unwrap();
    assert!(parked.accepted.is_empty());
    assert_eq!(parked.pending.len(), 2);
    assert!(parked.pending.iter().all(|p| p.missing == vec![mint]));
    assert!(super::accept(&live.transport, &log, &live.place, first).await.unwrap());
    let (drained, _) = live.fold(&log, Default::default()).await.unwrap();
    assert!(drained.pending.is_empty());
    assert!(drained.accepted.contains_key(&mint));
    assert!(!drained.rejected.is_empty());
    assert_eq!(drained.accepted.len() + drained.rejected.len(), 3);
}

/// Leaves a machine as it was before any device's documents reached it.
pub(super) fn forget_lists(host: &super::PersonalSyncHost) {
    host.seals().0.write().unwrap().writers = Default::default();
}

/// Waits for one held edit, brings the documents, and waits for the edit to be taken.
pub(super) async fn held_until_listed<B>(replica: &super::GraphReplica<B>)
where
    B: muniment::Backend + Clone + Send + Sync + 'static,
{
    use crate::sync::paired_devices::wait;
    let standing = async || {
        let waiting = replica.log.pending_operations().await.unwrap().len();
        (replica.log.operations().await.unwrap().len(), waiting)
    };
    wait("an edit ahead of its writer's documents", async || standing().await == (0, 1)).await;
    let before = replica.generation().0;
    replica.transport.key_paired_devices().await.unwrap();
    wait("the held edit once listed", async || standing().await == (1, 0)).await;
    assert!(replica.generation().0 > before, "readers are told of it");
}
