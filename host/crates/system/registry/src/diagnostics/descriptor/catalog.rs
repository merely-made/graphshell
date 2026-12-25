use super::{ChannelSeverity, DiagnosticChannelDescriptor};
use crate::diagnostics::channels::*;

pub const MOD_CHANNELS: &[DiagnosticChannelDescriptor] = &[
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_LOAD_STARTED,
        schema_version: 1,
        severity: ChannelSeverity::Info,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_LOAD_SUCCEEDED,
        schema_version: 1,
        severity: ChannelSeverity::Info,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_LOAD_FAILED,
        schema_version: 1,
        severity: ChannelSeverity::Error,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_ROLLBACK_SUCCEEDED,
        schema_version: 1,
        severity: ChannelSeverity::Info,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_ROLLBACK_FAILED,
        schema_version: 1,
        severity: ChannelSeverity::Error,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_QUARANTINED,
        schema_version: 1,
        severity: ChannelSeverity::Error,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_UNLOAD_FAILED,
        schema_version: 1,
        severity: ChannelSeverity::Error,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_MOD_DEPENDENCY_MISSING,
        schema_version: 1,
        severity: ChannelSeverity::Warn,
    },
];

#[cfg(feature = "ux-lint")]
pub const UX_CHANNELS: &[DiagnosticChannelDescriptor] = &[
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_UX_STRUCTURAL_VIOLATION,
        schema_version: 1,
        severity: ChannelSeverity::Error,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_UX_CONTRACT_WARNING,
        schema_version: 1,
        severity: ChannelSeverity::Warn,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_UX_TREE_BUILD,
        schema_version: 1,
        severity: ChannelSeverity::Info,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_UX_TREE_SNAPSHOT_BUILT,
        schema_version: 1,
        severity: ChannelSeverity::Info,
    },
    DiagnosticChannelDescriptor {
        channel_id: CHANNEL_UX_PRESENTATION_BOUNDS_MISSING,
        schema_version: 1,
        severity: ChannelSeverity::Warn,
    },
];
