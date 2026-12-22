use super::*;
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
    tokio::time::timeout(Duration::from_secs(30), async {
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

fn work(root: &Path) -> (PathBuf, PathBuf) {
    let laptop = root.join("laptop");
    fs::create_dir_all(laptop.join("src")).unwrap();
    git(&laptop, &["init", "-q", "-b", "main"]);
    git(&laptop, &["config", "core.autocrlf", "false"]);
    fs::write(laptop.join("src/main.rs"), "one\ntwo\n").unwrap();
    fs::write(laptop.join("src/other.rs"), "other\n").unwrap();
    git(&laptop, &["add", "-A"]);
    git(&laptop, &["commit", "-q", "-m", "first"]);
    let desktop = root.join("desktop");
    let (from, to) = (laptop.to_str().unwrap(), desktop.to_str().unwrap());
    git(
        root,
        &["-c", "core.autocrlf=false", "clone", "-q", from, to],
    );
    git(&desktop, &["config", "core.autocrlf", "false"]);
    (laptop, desktop)
}

pub(crate) async fn exercise_projects(
    dir: &Path,
    hosts: [Arc<PersonalSyncHost>; 2],
    blobs: [ResidentBlobCustody; 2],
) {
    let mut devices = Vec::new();
    for (n, (host, blobs)) in hosts.into_iter().zip(blobs).enumerate() {
        let root = dir.join(format!("projects-reservoir-{n}"));
        let (resident, record, catalog, grants) = opened(&root, "projects", None).await;
        let person = crate::resident_mere::fixture::retained_persona();
        let routes = MereRoutes::new(root, person, catalog.clone(), grants)
            .with_registry(&DomainRegistry::mere_defaults(person))
            .unwrap()
            .with_domain_transport(Some(host), signer([0xc2, 0xc3][n]))
            .with_domain_blobs(blobs);
        assert!(!routes.configures_causal_domains("personal-facts"));
        assert!(routes.configures_causal_domains("projects"));
        routes.load_access(&resident).await.unwrap();
        routes.serve(&record).await.unwrap();
        devices.push((routes, resident, catalog));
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
    let reference = ProjectReference {
        project: Uuid::from_u128(7),
        name: "Notes".into(),
        repository: source.repository().unwrap(),
        scope: Scope::new(None, Members::WholeRoot),
        dependencies: BTreeMap::new(),
        forked_from: None,
        follows: BTreeSet::new(),
    };
    let project = here.save_reference(&reference).await.unwrap();

    let large: Vec<u8> = (0..150_000u32).map(|i| i.wrapping_mul(139) as u8).collect();
    fs::write(laptop.join("src/main.rs"), "one\nTWO\n").unwrap();
    fs::write(laptop.join("src/tile.bin"), &large).unwrap();
    fs::write(laptop.join(".env"), "TOKEN=private\n").unwrap();
    let typing = OpenBuffer {
        path: path("src/other.rs"),
        editor: "knot".into(),
        opened: Some(b"other\n".to_vec()),
        text: b"other, still being typed\n".to_vec(),
    };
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
