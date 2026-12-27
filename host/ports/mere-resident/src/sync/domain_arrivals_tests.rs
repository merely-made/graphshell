//! An application reads and saves while another's edits to the same domain keep arriving.
use super::*;
use crate::domain_client::DomainDoor;
use chirograph::{
    IntentInvocation, IntentResult, ProjectionRequest, ProjectionSnapshot, ResourceRequest,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::Mutex;

/// Another door's save lands before every `every`th thing asked through this one.
struct Crowded {
    door: ResidentEndpointSession,
    other: Arc<Mutex<(Client, SessionId)>>,
    every: Arc<AtomicUsize>,
    asked: usize,
}

impl Crowded {
    async fn arrive(&mut self) {
        self.asked += 1;
        let every = self.every.load(Ordering::SeqCst);
        if every > 0 && self.asked.is_multiple_of(every) {
            let (other, at) = &mut *self.other.lock().await;
            let value = self.asked.to_string();
            add(other, *at, &[("tick", value.as_str())]).await;
        }
    }
}

impl DomainDoor for Crowded {
    async fn projections(&mut self) -> Result<Vec<ProjectionRequest>, String> {
        DomainDoor::projections(&mut self.door).await
    }
    async fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        self.arrive().await;
        DomainDoor::snapshot(&mut self.door, request).await
    }
    async fn resource(&mut self, request: ResourceRequest) -> Result<Vec<u8>, String> {
        DomainDoor::resource(&mut self.door, request).await
    }
    async fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        self.arrive().await;
        DomainDoor::invoke(&mut self.door, intent).await
    }
}

async fn add(client: &mut Client, id: SessionId, pairs: &[(&str, &str)]) {
    let line = client.line(id).await.unwrap().unwrap();
    client
        .edit_head(&line.heads[0], |graph| write(graph, &kept(pairs)))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn another_applications_edits_do_not_stop_a_read_or_a_save() {
    let root = tempfile::tempdir().unwrap();
    let (routes, _resident, catalog) = super::size::alone(root.path()).await;
    let mut other = door(&catalog).await;
    let begun = other.begin("Elsewhere", |graph| write(graph, &kept(&[("tick", "0")])));
    let (elsewhere, ()) = begun.await.unwrap();
    let other = Arc::new(Mutex::new((other, elsewhere)));

    // An asking again takes four steps, so an edit every four would meet each one.
    for every in [5, 7] {
        let pace = Arc::new(AtomicUsize::new(every));
        let crowded = Crowded {
            door: session(&catalog).await,
            other: other.clone(),
            every: pace.clone(),
            asked: 0,
        };
        let mut here = DomainClient::over(crowded, DOMAIN, "woodshed".into());
        let mut wanted = kept(&[("name", "first")]);
        let begun = here.begin("Here", |graph| write(graph, &wanted)).await;
        let (ours, ()) = begun.unwrap();
        assert_ne!(ours, elsewhere);

        for n in 0..3 {
            wanted.insert(format!("part{n}"), "x".repeat(100_000));
        }
        let line = here.line(ours).await.unwrap().unwrap();
        here.edit_head(&line.heads[0], |graph| write(graph, &wanted))
            .await
            .unwrap();

        let lines = here.lines().await.unwrap();
        let held = |lines: &[Line], id| {
            let line = lines.iter().find(|line| line.id == id).unwrap();
            assert_eq!(line.heads.len(), 1);
            read(&line.heads[0].graph).unwrap()
        };
        assert_eq!(held(&lines, ours), wanted, "a save in parts stays whole");
        let ticks = held(&lines, elsewhere);
        assert_eq!(ticks.len(), 1, "nothing of ours landed in the other session");

        pace.store(0, Ordering::SeqCst);
        let moved = here.moved(here.seen()).await.unwrap();
        let now = held(&here.lines().await.unwrap(), elsewhere);
        assert!(moved || now == ticks, "what came during a read is still to be read");
        assert!(!here.moved(here.seen()).await.unwrap());

        let line = here.line(ours).await.unwrap().unwrap();
        add(&mut other.lock().await.0, ours, &[("theirs", "1")]).await;
        let late = here.edit_head(&line.heads[0], |graph| write(graph, &kept(&[("late", "1")])));
        assert_eq!(late.await.unwrap_err(), MOVED);
        wanted.extend(kept(&[("theirs", "1")]));
        let lines = here.lines().await.unwrap();
        assert_eq!(held(&lines, ours), wanted, "a save made from an older version waits");
    }
    drop(other);
    routes.close_domains().await.unwrap();
}
