use super::*;
use crate::live::{Material, Owner};
use crate::{Embedded, Resident, SESSION};
use mere_resident::embedded_reservoir::{ReservoirAttachment, ReservoirAttachmentOptions};
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, NamePattern};
use personae::{Ed25519Keypair, PersonaId, carry::PersonaChainRoot};
use std::path::Path;
use std::time::Instant;
const SEED: [u8; 32] = [0x17; 32];
const CUSTODY_APP: &str = "turnstone";
const DOMAIN: &str = "browsing";
fn app_declaration() -> AppDeclaration {
    AppDeclaration {
        routes: vec![
            NamePattern::exact("reservoir"),
            NamePattern::prefix("mere/"),
        ],
        ..Default::default()
    }
}

#[test]
fn relative_edits_cross_the_bridge_without_a_source_identity() {
    let id = Uuid::new_v4();
    let offer = bridge::offer(
        id,
        "Selection".into(),
        Material::Text(vec!["offered".into()]),
    );
    assert_eq!(*offer.target(), id);
    assert!(offer.grant().inputs.is_empty() && offer.grant().outputs.is_empty());
    assert!(matches!(&offer.grant().value, joint::wire::View::Text(v) if v==&["offered"]));
}

#[test]
#[ignore = "build the joint component and set JOINT_COMPONENT, using disposable MERE_ROOT and XDG_DATA_HOME"]
fn component_reviews_two_real_local_offers() {
    let root = std::env::var_os("MERE_ROOT").unwrap();
    let root = Path::new(&root);
    assert!(
        root.ends_with("joint-test-settings") && !root.exists(),
        "use an empty disposable root"
    );
    let dir = tempfile::tempdir().unwrap();
    let resident = resident(dir.path());
    let persona = owner().persona_id();
    let _guard = embed(&resident, persona).unwrap();
    let config = Config {
        together: vec![],
        app: CUSTODY_APP.into(),
        endpoint: resident.endpoint.clone(),
        declaration: app_declaration(),
        workspace: "test".into(),
        active: None,
    };
    let path = std::env::var("JOINT_COMPONENT").unwrap();
    let listing = |label: &str, m| {
        Owner::share(
            config.endpoint.clone(),
            CUSTODY_APP,
            app_declaration(),
            label.into(),
            m,
            Arc::new(|| {}),
        )
        .unwrap()
    };
    let text = listing("Text", Material::Text(vec!["offered ".into()]));
    let music = listing(
        "Music",
        Material::Arrangement {
            ticks: 20,
            spans: vec![(2, 8)],
        },
    );
    let wait = Instant::now() + Duration::from_secs(60);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let mut s = Session::connect(
            &config.endpoint,
            CUSTODY_APP,
            app_declaration(),
            "list".into(),
        )
        .await
        .unwrap();
        while s.offers().await.unwrap().len() != 2 {
            assert!(Instant::now() < wait, "offers missing");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    });
    let run = Run::start(config, path, None).unwrap();
    let mut disclosed = false;
    let mut reviewed = false;
    let mut changed = [false, false];
    let mut checked = [false, false];
    loop {
        assert!(Instant::now() < wait, "controller timed out");
        for (i, owner) in [&text, &music].into_iter().enumerate() {
            if let Some(r) = owner.poll() {
                let reply = match &r.command {
                    Command::Closed(_) => continue,
                    Command::Read => {
                        assert!(!disclosed);
                        Decision::Yes
                    },
                    Command::Review(edits) => {
                        assert!(reviewed);
                        assert!(matches!(
                            (i, edits),
                            (0, Edits::Text(_)) | (1, Edits::Arrangement(_))
                        ));
                        Decision::Yes
                    },
                    Command::Check => {
                        checked[i] = true;
                        Decision::Yes
                    },
                    Command::Apply => {
                        assert_eq!(checked, [true, true]);
                        assert!(!changed[i] && r.is_live());
                        changed[i] = true;
                        Decision::Applied
                    },
                };
                r.reply(reply)
            }
        }
        if let Some(m) = run.poll() {
            if m.finished {
                assert_eq!(changed, [true, true], "{}", m.message);
                assert_eq!(m.message.matches("Changed in the draft").count(), 2);
                break;
            }
            if let Some(next) = m.next {
                if next.contains("together") {
                    assert!(m.message.contains("offered ") && m.message.contains("2, 8"));
                    disclosed = true;
                }
                if m.apply {
                    assert!(disclosed);
                    assert_eq!(m.choices.len(), 2);
                    reviewed = true;
                }
                run.send(ToolAction::Confirm(
                    m.choices.iter().map(|c| c.id).collect(),
                ))
            }
        }
        std::thread::sleep(Duration::from_millis(10))
    }
}

fn owner() -> PersonaChainRoot {
    PersonaChainRoot(Ed25519Keypair::from_seed(SEED).public_key().to_bytes())
}

fn resident(root: &Path) -> Resident {
    let name = root.file_name().unwrap().to_string_lossy();
    #[cfg(windows)]
    let endpoint = format!(r"\\.\pipe\joint-tool-{name}");
    #[cfg(not(windows))]
    let endpoint = format!("/tmp/joint-tool-{name}.sock");
    Resident {
        endpoint,
        shared_root: root.join("shared"),
        vault_dir: root.join("vault"),
    }
}

fn embed(resident: &Resident, persona: PersonaId) -> Result<Embedded, String> {
    let host =
        mere_resident::embedded_reservoir::fixture::temporary_host(&resident.shared_root, SEED)?;
    let options = ReservoirAttachmentOptions {
        endpoint: resident.endpoint.clone(),
        application: AppId::new(CUSTODY_APP),
        declaration: app_declaration(),
        grants: Vec::new(),
        shared_root: resident.shared_root.clone(),
        persona,
        domain: catchment::DomainId::new(DOMAIN).unwrap(),
        session_duration: SESSION,
    };
    Embedded::hold(CUSTODY_APP, async move || {
        ReservoirAttachment::open(options, || async { Ok(host) })
            .await
            .map_err(|error| error.to_string())
    })
}
