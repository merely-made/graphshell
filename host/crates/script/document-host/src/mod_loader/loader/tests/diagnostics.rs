use super::*;

use ::registry::diagnostics::channels::{
    CHANNEL_MOD_DEPENDENCY_MISSING, CHANNEL_MOD_LOAD_FAILED, CHANNEL_MOD_LOAD_STARTED,
    CHANNEL_MOD_LOAD_SUCCEEDED,
};
use ::registry::diagnostics::{DiagnosticReceiver, EmissionLoss};

fn channels(receiver: &DiagnosticReceiver) -> Vec<&'static str> {
    receiver
        .try_drain(usize::MAX)
        .unwrap()
        .packets
        .into_iter()
        .filter_map(|packet| match packet.event {
            DiagnosticEvent::MessageSent { channel_id, .. } => Some(channel_id),
            _ => None,
        })
        .collect()
}

fn load_one_failing(registry: &mut ModRegistry) {
    registry
        .resolve_dependencies()
        .expect("dependencies should resolve");
    registry.load_all_with_extensions(
        |manifest, _wasm_source| {
            if manifest.mod_id == "mod:failing" {
                Err(ModActivationError::failed("activation failed"))
            } else {
                Ok(Vec::new())
            }
        },
        |_record| Ok(()),
    );
}

fn protocol_and_failing() -> Vec<ModManifest> {
    vec![
        test_manifest("mod:protocol", &["ProtocolRegistry"], &[]),
        test_manifest("mod:failing", &["protocol:test"], &["ProtocolRegistry"]),
    ]
}

#[test]
fn two_loaders_report_to_their_own_hosts() {
    let (first_tx, first_rx) = diagnostic_channel(IngressLimits::default());
    let (second_tx, second_rx) = diagnostic_channel(IngressLimits::default());
    let mut first =
        ModRegistry::from_manifests_for_tests(protocol_and_failing()).with_diagnostics(first_tx);
    let mut second = ModRegistry::from_manifests_for_tests(vec![test_manifest(
        "mod:protocol",
        &["ProtocolRegistry"],
        &[],
    )])
    .with_diagnostics(second_tx);

    load_one_failing(&mut first);
    load_one_failing(&mut second);

    assert_eq!(
        channels(&first_rx),
        vec![
            CHANNEL_MOD_LOAD_STARTED,
            CHANNEL_MOD_LOAD_SUCCEEDED,
            CHANNEL_MOD_LOAD_STARTED,
            CHANNEL_MOD_LOAD_FAILED,
        ],
    );
    assert_eq!(
        channels(&second_rx),
        vec![CHANNEL_MOD_LOAD_STARTED, CHANNEL_MOD_LOAD_SUCCEEDED],
    );
    assert_eq!(first.diagnostic_loss(), EmissionLoss::default());
    assert_eq!(second.diagnostic_loss(), EmissionLoss::default());
}

#[test]
fn a_refused_dependency_reaches_the_bound_host() {
    let (sender, receiver) = diagnostic_channel(IngressLimits::default());
    let mut registry = ModRegistry::from_manifests_for_tests(vec![test_manifest(
        "mod:orphan",
        &[],
        &["capability:absent"],
    )])
    .with_diagnostics(sender);

    registry
        .resolve_dependencies()
        .expect_err("a requirement nobody provides is refused");

    assert_eq!(channels(&receiver), vec![CHANNEL_MOD_DEPENDENCY_MISSING]);
}

#[test]
fn a_full_queue_is_counted_and_reaches_no_other_host() {
    let (other_tx, other_rx) = diagnostic_channel(IngressLimits::default());
    let _other_host = scoped_thread_sender(other_tx);
    let (sender, receiver) = diagnostic_channel(IngressLimits {
        max_records: 1,
        ..IngressLimits::default()
    });
    let mut registry =
        ModRegistry::from_manifests_for_tests(protocol_and_failing()).with_diagnostics(sender);

    load_one_failing(&mut registry);

    assert_eq!(channels(&receiver), vec![CHANNEL_MOD_LOAD_STARTED]);
    assert_eq!(
        registry.diagnostic_loss(),
        EmissionLoss {
            full: 3,
            ..EmissionLoss::default()
        },
    );
    assert!(channels(&other_rx).is_empty());
}

#[test]
fn a_dropped_receiver_is_counted_and_reaches_no_other_host() {
    let (other_tx, other_rx) = diagnostic_channel(IngressLimits::default());
    let _other_host = scoped_thread_sender(other_tx);
    let (sender, receiver) = diagnostic_channel(IngressLimits::default());
    drop(receiver);
    let mut registry =
        ModRegistry::from_manifests_for_tests(protocol_and_failing()).with_diagnostics(sender);

    load_one_failing(&mut registry);

    assert_eq!(
        registry.diagnostic_loss(),
        EmissionLoss {
            disconnected: 4,
            ..EmissionLoss::default()
        },
    );
    assert!(channels(&other_rx).is_empty());
}

#[test]
fn a_loader_without_a_host_counts_what_it_could_not_send() {
    let (other_tx, other_rx) = diagnostic_channel(IngressLimits::default());
    let _other_host = scoped_thread_sender(other_tx);
    let mut registry = ModRegistry::from_manifests_for_tests(protocol_and_failing());

    load_one_failing(&mut registry);

    assert_eq!(
        registry.diagnostic_loss(),
        EmissionLoss {
            no_sink: 4,
            ..EmissionLoss::default()
        },
    );
    assert!(channels(&other_rx).is_empty());
}
