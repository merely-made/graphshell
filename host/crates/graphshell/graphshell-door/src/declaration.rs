use ostiary::declaration::{
    AppDeclaration, CustodyOperation, CustodyUse, NamePattern, SaltPattern, SaltUse,
};

pub const APP: &str = "graphshell";

pub fn declaration() -> AppDeclaration {
    use CustodyOperation as Op;
    AppDeclaration {
        routes: vec![
            NamePattern::exact("custody"),
            NamePattern::exact("identity"),
            NamePattern::exact("reservoir"),
            NamePattern::prefix("mere/"),
            NamePattern::prefix("ambient/mere/"),
            NamePattern::prefix("coop/"),
        ],
        custody: CustodyUse {
            operations: [
                Op::Status,
                Op::Roster,
                Op::WatchLock,
                Op::Release,
                Op::Attest,
                Op::Sign,
                Op::Payload,
                Op::DeviceCarrierKey,
                Op::Documents,
                Op::PublishDeviceEntries,
            ]
            .into(),
            device_labels: vec![NamePattern::exact("coop")],
            acts: vec![
                SaltUse::persona(SaltPattern::Prefix("graphshell/endpoint-session/".into())),
                SaltUse::persona(SaltPattern::Prefix("graphshell.personal-graph.writer.v1/".into())),
                SaltUse::persona(SaltPattern::DelegationScope("mere.graphshell".into())),
                SaltUse::persona(SaltPattern::DelegationScope("mere.denizen".into())),
            ],
            payload_scope: Some("graphshell.retained-content/custody-v1".into()),
            ..CustodyUse::default()
        },
        ..AppDeclaration::default()
    }
}
