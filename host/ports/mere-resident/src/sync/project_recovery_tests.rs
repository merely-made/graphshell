use super::*;

#[path = "project_import_tests.rs"]
mod imports;
use crate::domain_client::{DomainClient, DomainDoor};
use crate::projects::ProjectsClient;
use crate::resident_blobs::ResidentBlobCustody;
use chirograph::{
    IntentInvocation, IntentResult, ProjectionRequest, ProjectionSnapshot, ResourceRequest,
};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
use graphshell_host::endpoint_catalog::ResidentEndpointSession;
use mere_checkout::{Bodies, Checkout, Decision, OpenBuffer, Stamp, Standing};
use mere_projects::{
    Content, Members, PrivateDraft, ProjectReference, Projects, Record, RelPath, Revision, Scope,
    Version,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

type Client = ProjectsClient<ResidentEndpointSession>;

impl DomainDoor for ResidentEndpointSession {
    async fn projections(&mut self) -> Result<Vec<ProjectionRequest>, String> {
        Ok(self
            .describe()
            .projections
            .into_iter()
            .map(|p| p.request)
            .collect())
    }
    async fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        ProjectionSource::snapshot(self, request).map_err(|e| e.to_string())
    }
    async fn resource(&mut self, request: ResourceRequest) -> Result<Vec<u8>, String> {
        let response = PresentationSource::resource(self, request).map_err(|e| e.to_string())?;
        Ok(response.bytes)
    }
    async fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        IntentSink::invoke(self, intent).map_err(|e| e.to_string())
    }
}

struct WithoutBodies;

impl Bodies for WithoutBodies {
    fn stage(&mut self, _: &[u8]) -> Result<MereBlobRef, String> {
        Err("nothing is staged here".into())
    }
    fn read(&mut self, _: &MereBlobRef) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

fn git(at: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(at)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn path(text: &str) -> RelPath {
    RelPath::new(text).unwrap()
}

fn everything(at: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![at.to_owned()];
    while let Some(dir) = waiting.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let file = entry.unwrap().path();
            if file.is_dir() {
                waiting.push(file);
            } else {
                found.insert(file.clone(), fs::read(file).unwrap());
            }
        }
    }
    found
}

fn stamp(draft: u128, device: &str) -> Stamp {
    Stamp {
        draft: Uuid::from_u128(draft),
        device: device.into(),
        captured_at_ms: 1,
    }
}

async fn door(catalog: &AppEndpointCatalog) -> Client {
    let context = crate::resident_mere::fixture::context("woodshed");
    let session = catalog
        .update(|catalog| catalog.open("mere/projects", &context))
        .await
        .unwrap();
    ProjectsClient::over(DomainClient::over(session, "projects", "woodshed".into()))
}

async fn until(client: &mut Client, what: &str, ready: impl Fn(&Projects) -> bool) -> Projects {
    tokio::time::timeout(Duration::from_secs(90), async {
        loop {
            let held = client.projects().await.unwrap();
            if ready(&held) {
                return held;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"))
}

fn started(root: &Path, name: &str) -> PathBuf {
    let laptop = root.join(name);
    fs::create_dir_all(laptop.join("src")).unwrap();
    git(&laptop, &["init", "-q", "-b", "main"]);
    git(&laptop, &["config", "core.autocrlf", "false"]);
    fs::write(laptop.join("src/main.rs"), "one\ntwo\n").unwrap();
    fs::write(laptop.join("src/other.rs"), "other\n").unwrap();
    git(&laptop, &["add", "-A"]);
    git(&laptop, &["commit", "-q", "-m", "first"]);
    laptop
}

fn work(root: &Path) -> (PathBuf, PathBuf) {
    let laptop = started(root, "laptop");
    let desktop = root.join("desktop");
    let (from, to) = (laptop.to_str().unwrap(), desktop.to_str().unwrap());
    git(
        root,
        &["-c", "core.autocrlf=false", "clone", "-q", from, to],
    );
    git(&desktop, &["config", "core.autocrlf", "false"]);
    (laptop, desktop)
}

type Transport = (
    Arc<PersonalSyncHost>,
    Arc<dyn ResidentCustody>,
    ResidentBlobCustody,
);

async fn served(
    root: PathBuf,
    (host, writer, blobs): Transport,
) -> (MereRoutes, ResidentReservoir, AppEndpointCatalog) {
    let (resident, record, catalog, grants) = opened(&root, "projects", None).await;
    let person = crate::resident_mere::fixture::retained_persona();
    let routes = MereRoutes::new(root.clone(), person, catalog.clone(), grants)
        .with_coop_custody(writer.clone(), &root)
        .with_registry(&DomainRegistry::mere_defaults(person))
        .unwrap()
        .with_domain_transport(Some(host), writer)
        .with_domain_blobs(blobs);
    assert!(!routes.configures_causal_domains("personal-facts"));
    assert!(routes.configures_causal_domains("projects"));
    routes.load_access(&resident).await.unwrap();
    routes.serve(&record).await.unwrap();
    (routes, resident, catalog)
}

fn notes(source: &Checkout) -> ProjectReference {
    ProjectReference {
        project: Uuid::from_u128(7),
        name: "Notes".into(),
        repository: source.repository().unwrap(),
        scope: Scope::new(None, Members::WholeRoot),
        dependencies: BTreeMap::new(),
        forked_from: None,
        follows: BTreeSet::new(),
    }
}

fn tile() -> Vec<u8> {
    (0..150_000u32).map(|i| i.wrapping_mul(139) as u8).collect()
}

/// A changed file, a new one, one to withhold, and one not saved yet.
fn worked_on(laptop: &Path) -> OpenBuffer {
    fs::write(laptop.join("src/main.rs"), "one\nTWO\n").unwrap();
    fs::write(laptop.join("src/tile.bin"), tile()).unwrap();
    fs::write(laptop.join(".env"), "TOKEN=private\n").unwrap();
    OpenBuffer {
        path: path("src/other.rs"),
        editor: "knot".into(),
        opened: Some(b"other\n".to_vec()),
        text: b"other, still being typed\n".to_vec(),
    }
}

/// One machine's half. The checkouts are made apart, with the same first
/// commit, so only the shared domain carries work between them.
pub(super) async fn between_two_machines(
    owner: bool,
    dir: &Path,
    transport: Transport,
    barrier: fn(&str),
    agree: impl FnOnce(Revision),
) {
    let (routes, _resident, catalog) = served(dir.join("projects-reservoir"), transport).await;
    let mut client = door(&catalog).await;
    let at = started(dir, "work");
    let checkout = Checkout::open(&at).unwrap();
    let reference = notes(&checkout);
    barrier("attached");
    if owner {
        let project = client.save_reference(&reference).await.unwrap();
        let typing = worked_on(&at);
        let untouched = everything(&at);
        let stamp = stamp(8, "owner");
        client
            .capture(&checkout, project, stamp, BTreeSet::new(), vec![typing])
            .await
            .unwrap();
        assert_eq!(everything(&at), untouched);
    }
    let held = until(&mut client, "the first draft arrives", |held| {
        held.drafts.len() == 1
    })
    .await;
    let (&project, arrived) = held.references.first_key_value().unwrap();
    let (&first, draft) = held.drafts.first_key_value().unwrap();
    assert_eq!(*arrived, reference);
    if !owner {
        let state = dir.join("state");
        recover(&mut client, &checkout, &reference, draft, &state, &tile()).await;
    }
    barrier("recovered");

    let device = if owner { "owner" } else { "reader" };
    fs::write(at.join("src/main.rs"), format!("one\nfrom the {device}\n")).unwrap();
    let follows = BTreeSet::from([first]);
    let own = client
        .capture(&checkout, project, stamp(8, device), follows, Vec::new())
        .await
        .unwrap();
    let heads = |held: &Projects| {
        let mut heads = held.draft_heads(Uuid::from_u128(7));
        heads.remove(&Uuid::from_u128(8)).unwrap_or_default()
    };
    let held = until(&mut client, "both drafts arrive", |held| {
        heads(held).len() == 2
    })
    .await;
    let both = heads(&held);
    assert!(both.contains(&own.0) && held.drafts.contains_key(&first));
    barrier("branched");
    if owner {
        let mut later = held.drafts[&first].clone();
        later.follows = both.clone();
        client.save_draft(&later).await.unwrap();
    }
    let held = until(&mut client, "the joined draft arrives", |held| {
        heads(held).len() == 1 && held.drafts.len() == 4
    })
    .await;
    assert!(both.iter().all(|draft| held.drafts.contains_key(draft)));
    agree(*heads(&held).first().unwrap());
    drop(client);
    routes.close_domains().await.unwrap();
}

pub(crate) async fn exercise_projects(
    dir: &Path,
    hosts: [Arc<PersonalSyncHost>; 2],
    blobs: [ResidentBlobCustody; 2],
) {
    let mut devices = Vec::new();
    for (n, (host, blobs)) in hosts.into_iter().zip(blobs).enumerate() {
        let root = dir.join(format!("projects-reservoir-{n}"));
        devices.push(served(root, (host, signer([0xc2, 0xc3][n]), blobs)).await);
    }
    let mut here = door(&devices[0].2).await;
    let mut there = door(&devices[1].2).await;

    let desk = dir.join("project-work");
    fs::create_dir(&desk).unwrap();
    let (laptop, desktop) = work(&desk);
    let (source, target) = (
        Checkout::open(&laptop).unwrap(),
        Checkout::open(&desktop).unwrap(),
    );
    let reference = notes(&source);
    let project = here.save_reference(&reference).await.unwrap();

    let large = tile();
    let typing = worked_on(&laptop);
    let untouched = [everything(&laptop), everything(&desktop)];
    let (first, captured) = here
        .capture(
            &source,
            project,
            stamp(8, "laptop"),
            BTreeSet::new(),
            vec![typing],
        )
        .await
        .unwrap();
    assert!(
        captured.withheld.contains_key(".env"),
        "{:?}",
        captured.withheld
    );

    let held = until(&mut there, "the draft reaches the other device", |held| {
        held.drafts.contains_key(&first)
    })
    .await;
    assert_eq!(held.references[&project], reference);
    assert_eq!(held.drafts[&first], captured.draft);
    assert_eq!(
        [everything(&laptop), everything(&desktop)],
        untouched,
        "capture and sync leave both checkouts, their indexes and their refs alone"
    );

    recover(
        &mut there,
        &target,
        &reference,
        &captured.draft,
        &desk.join("state"),
        &large,
    )
    .await;
    // Recovery just installed tile.bin and the chosen buffer. Compare
    // against the exact post-recovery state, including .git in both trees.
    let before_import = [everything(&laptop), everything(&desktop)];
    // The real review window runs in its own task, outside the sync driver.
    let owner = devices.remove(0);
    let kept = captured.draft.clone();
    let owner = tokio::spawn(async move {
        imports::copy_capture(&owner.0, &owner.1, &reference, &kept).await;
        owner
    })
    .await
    .unwrap();
    devices.push(owner);
    assert!(
        [everything(&laptop), everything(&desktop)] == before_import,
        "import leaves the files, indexes and refs of both checkouts untouched"
    );
    concurrent_drafts(&mut here, &mut there, [&source, &target], project, first).await;

    drop((here, there));
    for (routes, ..) in devices {
        routes.close_domains().await.unwrap();
    }
}

async fn recover(
    there: &mut Client,
    target: &Checkout,
    reference: &ProjectReference,
    draft: &PrivateDraft,
    state: &Path,
    large: &[u8],
) {
    let desktop = target.root().to_owned();
    let before = git(&desktop, &["status", "--porcelain=v2", "--branch"]);
    let none = BTreeMap::new();
    let review = target
        .review(reference, draft, &none, &mut WithoutBodies)
        .unwrap();
    assert_eq!(
        review.steps[&path("src/tile.bin")].standing,
        Standing::BodyUnavailable
    );
    let take = || BTreeMap::from([(path("src/tile.bin"), Decision::Take)]);
    let missing = target.prepare(reference, draft, &review, take(), state, &mut WithoutBodies);
    assert!(missing.is_err());
    assert!(!desktop.join("src/tile.bin").exists());

    let typed = BTreeMap::from([(path("src/other.rs"), Version::Buffer("knot".into()))]);
    let review = target
        .review(reference, draft, &typed, &mut there.bodies())
        .unwrap();
    for changed in ["src/main.rs", "src/tile.bin", "src/other.rs"] {
        assert_eq!(
            review.steps[&path(changed)].standing,
            Standing::Ready,
            "{changed}"
        );
    }
    assert_eq!(
        git(&desktop, &["status", "--porcelain=v2", "--branch"]),
        before
    );

    let chosen = BTreeMap::from([
        (path("src/tile.bin"), Decision::Take),
        (path("src/other.rs"), Decision::Take),
    ]);
    let recovery = target
        .prepare(
            reference,
            draft,
            &review,
            chosen,
            state,
            &mut there.bodies(),
        )
        .unwrap();
    let outcome = recovery.run(target).unwrap();
    assert!(outcome.changed_since.is_empty());
    assert_eq!(fs::read(desktop.join("src/tile.bin")).unwrap(), large);
    assert_eq!(
        fs::read(desktop.join("src/other.rs")).unwrap(),
        b"other, still being typed\n"
    );
    assert_eq!(
        fs::read(desktop.join("src/main.rs")).unwrap(),
        b"one\ntwo\n",
        "a file that was not chosen stays as it was"
    );
    assert_eq!(git(&desktop, &["diff", "--cached", "--name-only"]), "");
}

async fn concurrent_drafts(
    here: &mut Client,
    there: &mut Client,
    [source, target]: [&Checkout; 2],
    project: Revision,
    first: Revision,
) {
    fs::write(source.root().join("src/main.rs"), "one\nfrom the laptop\n").unwrap();
    fs::write(target.root().join("src/main.rs"), "one\nfrom the desktop\n").unwrap();
    let follows = BTreeSet::from([first]);
    let (left, right) = tokio::join!(
        here.capture(
            source,
            project,
            stamp(8, "laptop"),
            follows.clone(),
            Vec::new()
        ),
        there.capture(target, project, stamp(8, "desktop"), follows, Vec::new()),
    );
    let both = BTreeSet::from([left.unwrap().0, right.unwrap().0]);
    assert_eq!(both.len(), 2);
    for client in [&mut *here, &mut *there] {
        let held = until(client, "both drafts reach both devices", |held| {
            both.iter().all(|draft| held.drafts.contains_key(draft))
        })
        .await;
        let heads = held
            .draft_heads(Uuid::from_u128(7))
            .remove(&Uuid::from_u128(8))
            .unwrap();
        assert_eq!(heads, both, "neither concurrent draft replaces the other");
        assert!(held.drafts.contains_key(&first));
        for draft in &both {
            assert!(matches!(
                held.drafts[draft].changes[&path("src/main.rs")].disk,
                Content::File(_)
            ));
        }
    }
    let mut later = here.projects().await.unwrap().drafts[&first].clone();
    later.follows = both.clone();
    let joined = here.save_draft(&later).await.unwrap();
    let held = until(there, "the joined draft arrives", |held| {
        held.drafts.contains_key(&joined)
    })
    .await;
    assert!(both.iter().all(|draft| held.drafts.contains_key(draft)));
    assert_eq!(later.revision().unwrap(), joined);
}
