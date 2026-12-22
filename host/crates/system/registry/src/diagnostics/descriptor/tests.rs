use super::*;
use crate::diagnostics::channels::*;

#[test]
fn descriptor_policy_seeds_the_effective_config_without_overwriting_explicit_choices() {
    let mut registry = DiagnosticsRegistry::default();
    let mut descriptor = RuntimeChannelDescriptor::info(
        "runtime.test.sampled",
        1,
        DiagnosticsChannelOwner::runtime(),
        None,
    );
    descriptor.sampling = SamplingPolicy::SampleRate(0.5);
    descriptor.retention = RetentionPolicy::KeepRecent(7);
    registry
        .register_runtime_channel(
            descriptor.clone(),
            ChannelRegistrationPolicy::RejectConflict,
        )
        .unwrap();
    assert_eq!(registry.get_config(&descriptor.channel_id).sample_rate, 0.5);
    assert_eq!(
        registry.get_config(&descriptor.channel_id).retention_count,
        7
    );

    registry.set_config(
        &descriptor.channel_id,
        ChannelConfig {
            enabled: false,
            sample_rate: 0.75,
            retention_count: 3,
        },
    );
    descriptor.sampling = SamplingPolicy::All;
    registry
        .register_runtime_channel(
            descriptor.clone(),
            ChannelRegistrationPolicy::ReplaceExisting,
        )
        .unwrap();
    let config = registry.get_config(&descriptor.channel_id);
    assert!(!config.enabled);
    assert_eq!(config.sample_rate, 0.75);
    assert_eq!(config.retention_count, 3);

    registry.set_config(
        "runtime.test.preconfigured",
        ChannelConfig {
            sample_rate: 0.0,
            ..ChannelConfig::default()
        },
    );
    registry
        .register_runtime_channel(
            RuntimeChannelDescriptor::info(
                "runtime.test.preconfigured",
                1,
                DiagnosticsChannelOwner::runtime(),
                None,
            ),
            ChannelRegistrationPolicy::RejectConflict,
        )
        .unwrap();
    assert!(!registry.should_emit_channel("runtime.test.preconfigured"));
}

#[test]
fn nonfinite_sample_config_never_silently_admits_every_event() {
    let mut registry = DiagnosticsRegistry::default();
    for rate in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        registry.set_config(
            CHANNEL_MOD_LOAD_STARTED,
            ChannelConfig {
                sample_rate: rate,
                ..ChannelConfig::default()
            },
        );
        assert!(!registry.should_emit_channel(CHANNEL_MOD_LOAD_STARTED));
    }
}

#[test]
fn fractional_sampling_does_not_round_the_configured_rate_down_to_a_reciprocal() {
    let mut registry = DiagnosticsRegistry::default();
    for (rate, expected) in [(0.25, 2), (0.5, 4), (0.75, 6)] {
        registry.set_config(
            CHANNEL_MOD_LOAD_STARTED,
            ChannelConfig {
                sample_rate: rate,
                ..ChannelConfig::default()
            },
        );
        assert_eq!(
            (0..8)
                .filter(|_| registry.should_emit_channel(CHANNEL_MOD_LOAD_STARTED))
                .count(),
            expected
        );
    }
}

#[test]
fn default_registry_lists_only_channels_with_an_emitter() {
    let registry = DiagnosticsRegistry::default();
    let expected: Vec<_> = MOD_CHANNELS.iter().collect();
    #[cfg(feature = "ux-lint")]
    let expected: Vec<_> = expected.into_iter().chain(UX_CHANNELS).collect();

    assert_eq!(registry.list_channel_configs().len(), expected.len());
    for descriptor in expected {
        assert!(registry.has_channel(descriptor.channel_id));
    }
    assert!(registry.invariants.is_empty());
    assert!(registry.list_orphan_channels().is_empty());
}

#[test]
fn diagnostics_registry_config_roundtrip() {
    let mut registry = DiagnosticsRegistry::default();
    let channel = CHANNEL_MOD_LOAD_STARTED;

    let updated = ChannelConfig {
        enabled: true,
        sample_rate: 0.5,
        retention_count: 32,
    };
    registry.set_config(channel, updated.clone());

    let loaded = registry.get_config(channel);
    assert_eq!(loaded.enabled, updated.enabled);
    assert!((loaded.sample_rate - updated.sample_rate).abs() < f32::EPSILON);
    assert_eq!(loaded.retention_count, updated.retention_count);
}

#[test]
fn diagnostics_registry_supports_dynamic_runtime_channel_registration() {
    let mut registry = DiagnosticsRegistry::default();
    let created = registry
        .register_runtime_channel(
            RuntimeChannelDescriptor::info(
                "agent.think.started",
                1,
                DiagnosticsChannelOwner {
                    source: DiagnosticsChannelSource::Agent,
                    owner_id: Some("agent:planner".to_string()),
                },
                Some("planner think loop started".to_string()),
            ),
            ChannelRegistrationPolicy::RejectConflict,
        )
        .expect("runtime channel registration should succeed");

    assert!(created);
    assert!(registry.has_channel("agent.think.started"));
}

#[test]
fn diagnostics_registry_tracks_auto_registered_orphan_channels() {
    let mut registry = DiagnosticsRegistry::default();

    assert!(registry.should_emit_channel("runtime.unknown.channel"));
    assert!(registry.should_emit_channel("runtime.unknown.channel"));

    let orphan_channels = registry.list_orphan_channels();
    assert_eq!(orphan_channels.len(), 1);
    assert_eq!(orphan_channels[0].0, "runtime.unknown.channel");
    assert_eq!(orphan_channels[0].1, 1);
}

#[test]
fn diagnostics_registry_rejects_conflicting_schema_on_reject_policy() {
    let mut registry = DiagnosticsRegistry::default();
    let result = registry.register_runtime_channel(
        RuntimeChannelDescriptor::info(
            CHANNEL_MOD_LOAD_STARTED,
            7,
            DiagnosticsChannelOwner::core(),
            None,
        ),
        ChannelRegistrationPolicy::RejectConflict,
    );

    assert!(matches!(
        result,
        Err(ChannelRegistrationError::Conflict { .. })
    ));
}

#[test]
fn diagnostics_registry_mod_namespace_enforcement_blocks_invalid_channel() {
    let mut registry = DiagnosticsRegistry::default();
    let result = registry.register_mod_channel(
        "planner",
        "agent.think.started",
        1,
        None,
        &[DiagnosticsCapability::RegisterChannels],
    );

    assert!(matches!(
        result,
        Err(ChannelRegistrationError::InvalidOwnership { .. })
    ));
}

#[test]
fn diagnostics_registry_invariant_watchdog_times_out_when_terminal_missing() {
    let mut registry = DiagnosticsRegistry::default();
    let _ = registry.register_invariant(
        DiagnosticsInvariant {
            invariant_id: "invariant.test.compute_finishes".to_string(),
            start_channel: "layout.compute_started".to_string(),
            terminal_channels: vec![
                "layout.compute_succeeded".to_string(),
                "layout.compute_failed".to_string(),
            ],
            timeout_ms: 10,
            owner: DiagnosticsChannelOwner::core(),
            enabled: true,
        },
        &[DiagnosticsCapability::RegisterInvariants],
    );

    let started_at = 100;
    let _ = registry.observe_channel_event("layout.compute_started", started_at);
    let violations = registry.sweep_invariants(started_at + 20);

    assert_eq!(violations.len(), 1);
    assert_eq!(
        violations[0].invariant_id,
        "invariant.test.compute_finishes".to_string()
    );
}

#[test]
fn diagnostics_registry_rejects_empty_structured_payload_schema() {
    let mut registry = DiagnosticsRegistry::default();
    let result = registry.register_runtime_channel(
        RuntimeChannelDescriptor::new(
            "runtime.invalid.schema",
            1,
            DiagnosticsChannelOwner::runtime(),
            Some("invalid".to_string()),
            ChannelSeverity::Info,
            DiagnosticPayloadSchema::Structured(Vec::new()),
            RetentionPolicy::Session,
            SamplingPolicy::All,
        ),
        ChannelRegistrationPolicy::RejectConflict,
    );

    assert!(matches!(
        result,
        Err(ChannelRegistrationError::InvalidSchema { .. })
    ));
}
