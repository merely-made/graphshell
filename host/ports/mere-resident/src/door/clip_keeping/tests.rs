use std::sync::Mutex;

use personae::Ed25519Keypair;
use site_model::clip::{ClipPayloadV1, clip_address, clip_body};
use site_model::clip_file::pack_clip;
use site_model::editions::EditionWriter;

use super::*;

fn clip(seed: u8) -> (String, String, Vec<u8>) {
    let clip = ClipPayloadV1::new("https://garden.example/", None, None, "Mind the bins.\n");
    let content = clip.encode().unwrap();
    let body = clip_body(&clip, "keeping test", 7).unwrap();
    let key = Ed25519Keypair::from_seed([seed; 32]);
    let public = key.public_key().to_bytes();
    let operation = EditionWriter::elsewhere(Box::new(key))
        .append(&body)
        .unwrap();
    let file = pack_clip(std::slice::from_ref(&operation), &content).unwrap();
    let evidence = stickleback::edition::encode_evidence(&[operation]);
    let chain = merge_evidence(&public, None, &evidence, EditionLimits::default()).unwrap();
    let address = clip_address(public, chain.head().id).to_string();
    (address, URL_SAFE_NO_PAD.encode(file), content)
}

#[derive(Default)]
struct Desk(Mutex<Vec<(EditionChain, Vec<u8>)>>);

impl ClipShelf for Desk {
    fn keep(&self, chain: EditionChain, content: Vec<u8>) -> Result<Vec<String>, String> {
        self.0.lock().unwrap().push((chain, content));
        Ok(vec!["Desk".into()])
    }

    fn read(&self, address: &KnotAddress) -> Result<(EditionChain, Vec<u8>), String> {
        let held = self.0.lock().unwrap();
        let found = held
            .iter()
            .find(|(chain, _)| Some(chain.key()) == address.log_key());
        found.cloned().ok_or("nobody has it".into())
    }

    fn also_here(&self, _: HeldHere) {}
}

#[tokio::test]
async fn a_clip_is_checked_on_its_way_to_another_computer_and_back() {
    let desk = Arc::new(Desk::default());
    let shelf = || Some(desk.clone() as Arc<dyn ClipShelf>);
    let (address, file, content) = clip(1);
    let other = clip(2).0;

    for (address, file) in [
        (&other, &file),
        (&address, &"!".to_owned()),
        (&"no".to_owned(), &file),
    ] {
        let answer = keep(shelf(), 4, address.clone(), file.clone()).await;
        assert!(matches!(
            answer,
            BrowserHostMessage::ClipNotKept { id: 4, .. }
        ));
    }
    assert!(desk.0.lock().unwrap().is_empty());
    let alone = keep(None, 4, address.clone(), file.clone()).await;
    assert!(matches!(alone, BrowserHostMessage::ClipNotKept { problem, .. } if problem == ALONE));

    let kept = keep(shelf(), 4, address.clone(), file.clone()).await;
    assert!(matches!(kept, BrowserHostMessage::ClipKept { id: 4, devices } if devices == ["Desk"]));
    assert_eq!(desk.0.lock().unwrap()[0].1, content);

    let BrowserHostMessage::KeptClip { file: back, .. } = read(shelf(), 5, address.clone()).await
    else {
        panic!("the clip did not come back");
    };
    assert_eq!(back, file);
    let missing = read(shelf(), 5, other).await;
    assert!(matches!(
        missing,
        BrowserHostMessage::ClipNotFound { id: 5, .. }
    ));

    desk.0.lock().unwrap()[0].1.push(b'!');
    let damaged = read(shelf(), 5, address).await;
    assert!(matches!(damaged, BrowserHostMessage::ClipNotFound { .. }));
}
