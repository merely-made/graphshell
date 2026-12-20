#![allow(dead_code)]

use djinn::door::app_admission::AppRouteGrants;
use ostiary::app_admission::AppId;
use ostiary::declaration::{AppDeclaration, CustodyOperation, CustodyUse, NamePattern};

pub fn declaration(app: &str) -> AppDeclaration {
    use CustodyOperation as Op;
    let operations = match app {
        "dramatis" => vec![
            Op::Status,
            Op::Roster,
            Op::ChooseProfile,
            Op::LockVault,
            Op::UnlockNative,
            Op::ChangePassphraseNative,
        ],
        "personae-vault" => vec![Op::Status, Op::Roster, Op::VaultCommand],
        _ => vec![Op::Status],
    };
    AppDeclaration {
        routes: vec![NamePattern::exact("custody")],
        custody: CustodyUse {
            operations: operations.into_iter().collect(),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}

pub fn grant(grants: &AppRouteGrants, apps: &[&str]) {
    mere_resident::applications::install(
        grants,
        apps.iter()
            .map(|app| mere_resident::applications::grant_for(&AppId::new(app), &declaration(app), None))
            .collect(),
    );
}
