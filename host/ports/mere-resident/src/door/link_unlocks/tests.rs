use dramatis_resident::keeper::Keeper;
use site_model::clip::{ClipPayloadV1, clip_address};
use site_model::editions::{
    EditionId, EditionLimits, EditionWriter, SigningKey, verify_edition_chain,
};
use site_model::named::{lock_on, name_clip, open_with_key, pack_named_clip};

use super::*;
use crate::sync::listed_device::tests::rooted_custody;

struct Shared {
    address: site_model::address::KnotAddress,
    file: Vec<u8>,
}

fn clip_for(reader: [u8; 32]) -> Shared {
    let key = SigningKey::from_bytes(&[1; 32]);
    let author = *key.verifying_key().as_bytes();
    let clip = ClipPayloadV1::new("https://example.test/", None, None, "Mind the bins.\n");
    let content = name_clip(&author, &[reader], &clip, "test", 7).unwrap();
    let operations = [EditionWriter::new(key).append(&content.body).unwrap()];
    let chain = verify_edition_chain(&author, &operations, EditionLimits::default()).unwrap();
    Shared {
        address: clip_address(author, EditionId(chain.head().id.0)),
        file: pack_named_clip(&operations, &content).unwrap(),
    }
}

async fn asked(keeper: &Arc<Keeper>, shared: &Shared) -> Result<ContentKey, String> {
    let lock = lock_on(&shared.address, &shared.file, None).unwrap();
    let lock = URL_SAFE_NO_PAD.encode(lock.to_bytes());
    match answer(Arc::clone(keeper), 7, lock).await {
        BrowserHostMessage::LinkKey { id: 7, key } => {
            let key = URL_SAFE_NO_PAD.decode(key).unwrap();
            Ok(ContentKey::from_bytes(key.try_into().unwrap()))
        },
        BrowserHostMessage::LinkLocked { id: 7, problem } => Err(problem),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn a_link_naming_this_profile_opens_and_no_other_link_does() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = rooted_custody(root.path());
    host.name_device(Some("test device".into()));
    let persona = PersonaId::for_master(&host.persona_public_key().to_bytes());
    let mine = host
        .device_agreement_key(
            &wallet,
            persona,
            Some("test device"),
            READER_LABEL.as_bytes(),
        )
        .unwrap()
        .public_key;
    let keeper = Arc::new(Keeper::new(host));

    let shared = clip_for(mine);
    let key = asked(&keeper, &shared).await.unwrap();
    let opened = open_with_key(&shared.address, &shared.file, &key, None).unwrap();
    assert_eq!(opened.markdown, "Mind the bins.\n");

    let stranger = personae::DeviceAgreement::from_secret([8; 32]).public_key();
    assert_eq!(
        asked(&keeper, &clip_for(stranger)).await,
        Err("it does not name the profile in use here".into())
    );
    for damaged in ["", "not base64!", "AAAA"] {
        let answer = answer(Arc::clone(&keeper), 7, damaged.into()).await;
        assert!(matches!(answer, BrowserHostMessage::LinkLocked { .. }));
    }
}

#[tokio::test]
async fn a_locked_vault_says_so() {
    let root = tempfile::tempdir().unwrap();
    let (host, _) = rooted_custody(root.path());
    host.lock_vault().unwrap();
    let shared = clip_for(personae::DeviceAgreement::from_secret([8; 32]).public_key());
    let refused = asked(&Arc::new(Keeper::new(host)), &shared)
        .await
        .unwrap_err();
    assert!(
        refused.starts_with("your vault on this computer is locked"),
        "{refused}"
    );
}
