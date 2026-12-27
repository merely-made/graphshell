//! A laptop with a paired desk, for a real browser to use through the native host.
use djinn::door::local_endpoint::LocalListener;
use dramatis_resident::keeper::Keeper;
use tokio::sync::RwLock;

use super::*;
use crate::door::browser_carrier::AllowedExtensions;
use crate::door::clip_keeping::ClipShelf;
use crate::door::device_broker::{DEVICE_ENDPOINT_ENV, DeviceSurface, serve_browser_broker_on};
use crate::resident_holder::PairedShelf;
use crate::settings::hex32;

/// Serves until the file named by `PAIRED_LAPTOP_STOP` exists.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "serves a browser; run by qualify-kept-elsewhere.mjs"]
async fn serves_a_browser_on_a_laptop_with_a_paired_desk() {
    let endpoint = std::env::var(DEVICE_ENDPOINT_ENV).unwrap();
    let stop = std::path::PathBuf::from(std::env::var_os("PAIRED_LAPTOP_STOP").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let person = InMemoryProvider::from_seed([45; 32]);
    let (laptop, desk) = pair(&person, temp.path()).await;
    let holder = open(temp.path(), OwnDeviceSettings::default()).await;
    let receiving = tokio::spawn(holder.receive_from(desk.host.clone()).unwrap());

    let file = temp.path().join("laptop.json");
    let paired = serde_json::json!({ "sync": {
        "graph": "paired", "store_path": null, "roster_roots": [], "relay_urls": [], "lanes": {},
        "paired_devices": [{ "node_id": hex32(&desk.host.node_id()), "label": "Desk" }],
    }});
    std::fs::write(&file, paired.to_string()).unwrap();
    let shelf: Arc<dyn ClipShelf> = Arc::new(PairedShelf::new(laptop.host.clone(), file));
    let surface = DeviceSurface {
        clip_shelf: Some(shelf),
        ..DeviceSurface::default()
    };
    let serving = tokio::spawn(serve_browser_broker_on(
        LocalListener::bind(&endpoint, "browser").await.unwrap(),
        Arc::new(Keeper::new(laptop.custody.clone())),
        AllowedExtensions::default(),
        600_000,
        Some(Arc::new(RwLock::new(surface))),
    ));
    println!("serving");
    while !stop.exists() && !serving.is_finished() {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(!serving.is_finished(), "the browser's door closed early");
    serving.abort();
    let _ = serving.await;
    holder.close().await.unwrap();
    let _ = receiving.await;
}
