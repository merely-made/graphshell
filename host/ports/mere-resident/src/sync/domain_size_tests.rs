use super::*;
use crate::sync::personal_sync_host::PersonalSyncHostConfig;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use personae::{IdentityProvider, InMemoryProvider};
use crate::domain_client::DomainDoor;
use chirograph::{
    IntentInvocation, IntentResult, ProjectionRequest, ProjectionSnapshot, ResourceRequest,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn bytes(dir: &Path) -> BTreeMap<String, u64> {
    let mut held = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(next) = dirs.pop() {
        for entry in std::fs::read_dir(next).unwrap().flatten() {
            let meta = entry.metadata().unwrap();
            if meta.is_dir() {
                dirs.push(entry.path());
            } else if meta.len() > 100_000 {
                let path = entry.path();
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                held.insert(name, meta.len());
            }
        }
    }
    held
}

/// A resident with no paired device.
pub(super) async fn alone(dir: &Path) -> (MereRoutes, ResidentReservoir, AppEndpointCatalog) {
    let identity = InMemoryProvider::from_seed([0xd2; 32]);
    let settings = crate::settings::ResidentContentSettings::default();
    let blobs = ResidentBlobCustody::open(&dir.join("content"), &settings)
        .await
        .unwrap();
    let config = PersonalSyncHostConfig {
        graph: [0xd1; 32],
        store_path: dir.join("sync.redb"),
        roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
        selection: SyncSelection::default(),
        peer_tickets: Vec::new(),
        peer_hints: Vec::new(),
        paired_nodes: Vec::new(),
        relay_urls: Vec::new(),
        bind: transport::BindIps::LOOPBACK,
        mdns: None,
    };
    let (held, check) = (blobs.blobs(), blobs.authorizer());
    let host = PersonalSyncHost::open_for_with_blob_custody(&identity, config, held, check);
    let host = Arc::new(host.await.unwrap());
    host.enable_encryption().await.unwrap();
    served(&dir.join("reservoir"), host, 0xd2, blobs).await
}

/// Times one save and its room on disk as a domain grows.
/// `MERE_SIZES` lists the sizes, 1000 and 5000 unless it says otherwise.
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "a measurement, run by hand"]
async fn a_growing_domain_is_timed() {
    let sizes = std::env::var("MERE_SIZES").unwrap_or("1000,5000".into());
    let sizes: Vec<usize> = sizes.split(',').map(|n| n.parse().unwrap()).collect();
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let (routes, _resident, catalog) = alone(dir).await;
    let mut client = door(&catalog).await;

    let mut wanted = Kept::new();
    for size in sizes {
        while wanted.len() < size {
            let first = wanted.len();
            wanted.extend((first..first + 100).map(|n| {
                let body = format!("{{\"at\":{n},\"text\":\"{}\"}}", "word ".repeat(30));
                (format!("message/{n:08}"), body)
            }));
            let lines = client.lines().await.unwrap();
            client
                .settle("Size", &lines, |graph| write(graph, &wanted))
                .await
                .unwrap();
        }
        let before = bytes(dir);
        let mut spent = [Duration::ZERO; 2];
        for n in 0..5 {
            wanted.insert(format!("one/{size}/{n}"), "one more".into());
            let since = Instant::now();
            let lines = client.lines().await.unwrap();
            spent[0] += since.elapsed();
            let since = Instant::now();
            client
                .settle("Size", &lines, |graph| write(graph, &wanted))
                .await
                .unwrap();
            spent[1] += since.elapsed();
        }
        let [read, save] = spent.map(|spent| spent / 5);
        eprintln!("{size}: read {read:?}, save {save:?}");
        for (name, now) in bytes(dir) {
            let was = before.get(&name).copied().unwrap_or_default();
            eprintln!("  {name}: {now}, {} for each of five", (now - was) / 5);
        }
    }
    routes.close_domains().await.unwrap();
}

/// A door that counts what it is sent.
struct Counting {
    door: ResidentEndpointSession,
    sent: Arc<AtomicUsize>,
}

impl DomainDoor for Counting {
    async fn projections(&mut self) -> Result<Vec<ProjectionRequest>, String> {
        self.door.projections().await
    }
    async fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        self.door.snapshot(request).await
    }
    async fn resource(&mut self, request: ResourceRequest) -> Result<Vec<u8>, String> {
        let bytes = self.door.resource(request).await?;
        self.sent.fetch_add(bytes.len(), Ordering::SeqCst);
        Ok(bytes)
    }
    async fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        self.door.invoke(intent).await
    }
}

fn whole(graph: Graph) -> serde_json::Value {
    let snapshot = graph.to_snapshot_at(0);
    serde_json::to_value((snapshot, graph.facets().clone())).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn an_app_is_sent_edits_to_what_it_holds_and_ends_with_the_same_graph() {
    let root = tempfile::tempdir().unwrap();
    let (routes, _resident, catalog) = alone(root.path()).await;
    let mut other = door(&catalog).await;
    let sent = Arc::new(AtomicUsize::new(0));
    let counted = Counting {
        door: session(&catalog).await,
        sent: sent.clone(),
    };
    let mut client = DomainClient::over(counted, DOMAIN, "woodshed".into());

    let words = "word ".repeat(40);
    let first = (0..200).map(|n| (format!("page/{n:03}"), words.clone()));
    let first: Kept = first.collect();
    let lines = client.lines().await.unwrap();
    let saved = client.settle("Held", &lines, |graph| write(graph, &first));
    saved.await.unwrap();
    client.lines().await.unwrap();

    let before = sent.load(Ordering::SeqCst);
    for n in 0..6 {
        change(&mut other, &[(&format!("theirs/{n}"), "there"), ("page/000", &n.to_string())]).await;
        let lines = client.lines().await.unwrap();
        let mut wanted = together(&lines).unwrap().unwrap();
        assert_eq!(wanted["page/000"], n.to_string());
        wanted.insert(format!("ours/{n}"), "here".into());
        let saved = client.settle("Held", &lines, |graph| write(graph, &wanted));
        saved.await.unwrap();
    }
    let since = sent.load(Ordering::SeqCst) - before;
    let one = serde_json::to_vec(&whole(client.graph().unwrap())).unwrap().len();
    assert!(since < one, "six rounds took {since} bytes and one graph is {one}");

    let mut fresh = door(&catalog).await;
    fresh.lines().await.unwrap();
    other.lines().await.unwrap();
    client.lines().await.unwrap();
    let expected = whole(fresh.graph().unwrap());
    assert_eq!(whole(client.graph().unwrap()), expected);
    assert_eq!(whole(other.graph().unwrap()), expected);
    routes.close_domains().await.unwrap();
}
