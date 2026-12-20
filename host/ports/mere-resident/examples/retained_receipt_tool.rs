use castellan_client::custody_client::CustodyClient;
use mere_resident::applications::grant_for;
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, CustodyOperation, CustodyUse, NamePattern};

const LOCKER: &str = "receipt-locker";

fn locker() -> AppDeclaration {
    AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        custody: CustodyUse {
            operations: [CustodyOperation::LockVault, CustodyOperation::Status].into(),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

#[tokio::main]
async fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("grants") => {
            let grants = vec![
                grant_for(&AppId::new(graphshell_door::declaration::APP), &graphshell_door::declaration::declaration(), None),
                grant_for(&AppId::new(LOCKER), &locker(), None),
            ];
            println!("{}", serde_json::to_string(&grants).unwrap());
        },
        Some("lock") => {
            let mut client = CustodyClient::open_declared(AppId::new(LOCKER), locker())
                .await
                .expect("the custody door admits the locker");
            client.lock_vault().await.expect("the vault locks");
            println!("locked");
        },
        _ => panic!("usage: retained_receipt_tool grants|lock"),
    }
}
