use dramatis_resident::keeper::Keeper;
use personae::Ed25519Keypair;
use site_model::address::KnotAddress;

use super::*;
use crate::sync::listed_device::tests::rooted_custody;

fn clip(body: &str) -> ClipPayloadV1 {
    ClipPayloadV1::new("https://garden.example/", Some("Compost"), None, body)
}

#[test]
fn a_signed_clip_opens_at_its_own_address_and_nowhere_else() {
    let signed = |seed| {
        let key = Box::new(Ed25519Keypair::from_seed([seed; 32]));
        sign_with(key, &clip("Mind the bins.\n"), 7).unwrap()
    };
    let mine = signed(1);
    let address = KnotAddress::parse(&mine.address).unwrap();
    let opened = open_clip_file(&address, &mine.file, None).unwrap();
    assert_eq!(opened.frame.payload, clip("Mind the bins.\n"));
    assert_eq!(opened.frame.edition.body.provenance.created_ms, 7);

    let other = KnotAddress::parse(&signed(2).address).unwrap();
    assert!(open_clip_file(&other, &mine.file, None).is_err());
}

async fn asked(keeper: Arc<Keeper>, clip: ClipPayloadV1) -> String {
    match answer(keeper, 3, clip, 7).await {
        BrowserHostMessage::ClipUnsigned { id: 3, problem } => problem,
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn an_empty_or_long_clip_or_a_locked_vault_signs_nothing() {
    let root = tempfile::tempdir().unwrap();
    let (host, _) = rooted_custody(root.path());
    let keeper = Arc::new(Keeper::new(Arc::clone(&host)));
    let mut nowhere = clip("Mind the bins.\n");
    nowhere.source_url.clear();
    assert!(
        asked(Arc::clone(&keeper), nowhere)
            .await
            .contains("empty source")
    );
    let long = clip(&"a".repeat(MAX_PAYLOAD_BYTES));
    assert_eq!(
        asked(Arc::clone(&keeper), long).await,
        "the clip is too long to sign here"
    );
    host.lock_vault().unwrap();
    let locked = asked(keeper, clip("Mind the bins.\n")).await;
    assert!(locked.starts_with("your vault on this computer is locked"));
}
