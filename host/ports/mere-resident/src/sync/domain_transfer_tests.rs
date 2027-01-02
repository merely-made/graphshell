use super::*;
use mere_records::keyed::{Records, Vocabulary};

pub(super) const MUSIC: &str = "music";
pub(super) const TAKES: Vocabulary = Vocabulary {
    prefix: "mere://music/woodshed/",
    class: "https://mere.computer/ns/music#PracticeRecord",
    body: "https://mere.computer/ns/music#record",
};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn opted_in_body_is_verified_before_carry_and_resolves_after_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let identity = personae::InMemoryProvider::from_seed([0x67; 32]);
    let (a, b) = pair(&identity, tmp.path()).await;
    let left = tmp.path().join("before");
    let right = tmp.path().join("after");
    let first = Side::with_domain(&left, &a, false, MUSIC).await;
    let home = first
        .resident
        .create_home("Local takes".into(), HomeAccess::default())
        .await
        .unwrap();
    let record = first
        .resident
        .ensure_in(
            &first.routes,
            &AppId::new("woodshed"),
            home.id,
            DomainId::new(MUSIC).unwrap(),
        )
        .await
        .unwrap();
    let mut local = first.client(&record).await;
    let bytes = b"selected audio".repeat(35000);
    let held = local.store_body(&bytes).await.unwrap();
    let spare = local.store_body(b"unselected audio").await.unwrap();
    assert_eq!(held.origin_device, [0; 32]);
    let mut items = Records::default();
    let key = format!("recording-media/{}", blake3::hash(&bytes).to_hex());
    items
        .0
        .insert(key.clone(), serde_json::to_value(&held).unwrap());
    // An address in ordinary user material must not promote the file.
    items.0.insert(
        "memo/not-a-take".into(),
        serde_json::to_value(&spare).unwrap(),
    );
    let (line, ()) = local
        .begin("Take", |graph| TAKES.write(graph, &items))
        .await
        .unwrap();
    assert_eq!(local.read_body(&held).await.unwrap(), bytes);
    drop(local);
    first
        .resident
        .configure_home(&home, home.access.clone(), Replication::Personal)
        .await
        .unwrap();
    first.close().await;

    let dir = catchment::mere_dir(&left, record.persona, record.id);
    let file = dir
        .join("device-media-v1")
        .join(blake3::Hash::from(held.transport).to_hex().as_str());
    let original = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let missing = Side::with_domain(&left, &a, true, MUSIC).await;
    assert_eq!(missing.routes.history_mode(&record).await, History::Local);
    assert!(missing.facts(&record).await.incomplete);
    assert!(!dir.join("causal.redb").exists());
    missing.close().await;
    std::fs::write(&file, &original[..original.len() - 1]).unwrap();
    let blocked = Side::with_domain(&left, &a, true, MUSIC).await;
    assert_eq!(blocked.routes.history_mode(&record).await, History::Local);
    let coverage = blocked.facts(&record).await;
    assert!(coverage.incomplete);
    assert!(
        coverage
            .owners
            .iter()
            .any(|o| o.detail.as_deref().is_some_and(|s| s.contains("damaged")))
    );
    assert!(!dir.join("causal.redb").exists());
    blocked.close().await;
    std::fs::write(&file, original).unwrap();

    let far = Side::with_domain(&right, &b, true, MUSIC).await;
    let near = Side::with_domain(&left, &a, true, MUSIC).await;
    assert_eq!(near.routes.history_mode(&record).await, History::Personal);
    wait("the music owner starts", async || {
        far.routes.history_mode(&record).await == History::Personal
    })
    .await;
    let mut remote = far.client(&record).await;
    let seen = |lines: &[Line]| {
        lines.iter().any(|l| {
            l.id == line
                && l.heads.iter().any(|head| {
                    TAKES
                        .read(&head.graph)
                        .is_ok_and(|r| r.0.get(&key) == items.0.get(&key))
                })
        })
    };
    until(&mut remote, "same line and immutable reference", seen).await;
    let places = |reading: Reading| reading.owners[0].detail.clone().unwrap();
    assert!(places(near.facts(&record).await).contains("Stored here: 1"));
    assert!(places(far.facts(&record).await).contains("Remote: 1"));
    assert_eq!(remote.read_body(&held).await.unwrap(), bytes);
    assert!(places(far.facts(&record).await).contains("Cached: 1"));
    assert!(remote.read_body(&spare).await.is_err());
    let mut altered = held.clone();
    altered.bytes += 1;
    assert!(remote.read_body(&altered).await.is_err());
    drop(remote);
    far.close().await;
    near.close().await;

    // Simulate a shutdown after the accepted edit and before clearing the
    // carry marker. The same file and line must survive, without a new pin.
    let marker = dir.join("causal.carrying");
    std::fs::write(&marker, []).unwrap();
    let resumed = Side::with_domain(&left, &a, true, MUSIC).await;
    assert!(!marker.exists());
    let mut local = resumed.client(&record).await;
    let lines = local.lines().await.unwrap();
    assert_eq!(lines.iter().filter(|l| l.id == line).count(), 1);
    assert!(seen(&lines));
    assert_eq!(local.read_body(&held).await.unwrap(), bytes);
    assert!(places(resumed.facts(&record).await).contains("Stored here: 1"));
    drop(local);
    resumed.close().await;

    // Rebuild the locator table from the sealed history, without the origin.
    let far = Side::with_domain(&right, &b, true, MUSIC).await;
    let mut remote = far.client(&record).await;
    assert!(seen(&remote.lines().await.unwrap()));
    assert_eq!(remote.read_body(&held).await.unwrap(), bytes);
    assert!(remote.read_body(&spare).await.is_err());
    drop(remote);
    far.close().await;
    a.stop().await;
    b.stop().await;
}
