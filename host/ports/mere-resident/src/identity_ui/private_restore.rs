//! Interactive only. Two disposable custodians, never the installed one.
//! Use the normal dialog path; only public identities return to this test.
use super::{NativeIdentityUi, SystemNativeIdentityUi};
use castellan_client::custody::{CustodyAnswer, CustodyCall};
use djinn_custodian::fixture::{self, Spec};
use dramatis_resident::custodian::InstalledCustodian;
use dramatis_resident::custody_host::{ResidentCustody, remote::RemoteHost};
use dramatis_resident::keeper::Keeper;
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppAuthority, AppDeclaration, AppGrant, CustodyOperation, CustodyUse};
use personae::ProfileId;
use std::sync::Arc;

fn permission() -> AppAuthority {
    let usage = CustodyUse {
        operations: [
            CustodyOperation::Status,
            CustodyOperation::Roster,
            CustodyOperation::CreatePersonaWithWords,
            CustodyOperation::RestorePersonaFromWords,
        ]
        .into(),
        ..Default::default()
    };
    let mut grant = AppGrant::new(AppId::new("djinn"));
    grant.custody.operations = usage.operations.clone();
    AppAuthority::new(
        AppDeclaration {
            custody: usage,
            ..Default::default()
        },
        grant,
    )
}

async fn disposable(
    ui: Arc<SystemNativeIdentityUi>,
    password: &str,
    restore: bool,
) -> ([u8; 32], [u8; 32]) {
    let root = tempfile::tempdir().expect("create disposable vault directory");
    let spec = Spec {
        passphrase: password,
        profiles: &[("test", "Temporary", [7; 32])],
        grants: djinn_custodian::policy::djinn_grants("none", "none"),
        consent: "deny",
        mechanism: None,
    };
    let service =
        fixture::start(root.path(), spec).unwrap_or_else(|_| panic!("fixture unavailable"));
    castellan::custody::os_kek::install_memory_os_kek(&service.wallet);
    let client = InstalledCustodian::from_path(&service.client_file).expect("fixture connection");
    let host = RemoteHost::connect_wanting(client, Some(ProfileId("test".into())))
        .expect("open disposable custodian");
    assert!(
        host.unlock_with_passphrase(password.as_bytes()).is_ok(),
        "vault did not open"
    );
    let keeper = Arc::new(Keeper::new(host as Arc<dyn ResidentCustody>).with_ui(ui));
    let ask =
        |call| Arc::clone(&keeper).answer_custody(AppId::new("djinn"), Some(permission()), call);
    let profile = ProfileId("rehearsal".into());
    let display_name = "Temporary recovery rehearsal".into();
    let call = if restore {
        CustodyCall::RestorePersonaFromWords {
            profile: profile.clone(),
            display_name,
        }
    } else {
        CustodyCall::CreatePersonaWithWords {
            profile: profile.clone(),
            display_name,
        }
    };
    let Ok(CustodyAnswer::PersonaSeated { persona_public_key }) = ask(call).await else {
        panic!("private recovery rehearsal cancelled or refused");
    };
    let Ok(CustodyAnswer::Status(status)) = ask(CustodyCall::Status).await else {
        panic!("disposable vault status unavailable");
    };
    assert!(
        status.profile == Some(profile) && status.persona_public_key == Some(persona_public_key)
    );
    let signing = status.root_public_key.expect("missing signing key");
    assert!(signing != persona_public_key);
    (persona_public_key, signing)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "owner present only: private native windows; never capture or automate"]
async fn owner_restores_a_disposable_persona_in_a_second_vault() {
    assert_eq!(
        std::env::var("DJINN_DISPOSABLE_RESTORE").as_deref(),
        Ok("interactive")
    );
    let ui = Arc::new(SystemNativeIdentityUi::default());
    let Ok(Some(password)) = ui.ask_vault_passphrase(
        "Two disposable vaults. Choose a temporary passphrase, not your real one.",
    ) else {
        panic!("rehearsal cancelled");
    };
    assert!(!password.is_empty());
    let created = disposable(ui.clone(), &password, false).await;
    let restored = disposable(ui, &password, true).await;
    assert!(restored.0 == created.0, "the restored persona differs");
    assert!(
        restored.1 != created.1,
        "restore did not rotate the signing key"
    );
}
