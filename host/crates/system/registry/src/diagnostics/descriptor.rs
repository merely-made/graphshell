pub mod types;
pub use types::*;

pub mod catalog;
pub use catalog::*;

pub mod registry;
pub use registry::*;

mod invariant;
pub use invariant::*;

#[cfg(test)]
mod tests;

fn normalize_channel_id(channel_id: &str) -> String {
    channel_id.trim().to_ascii_lowercase()
}

fn normalize_channel_config(config: ChannelConfig) -> ChannelConfig {
    ChannelConfig {
        enabled: config.enabled,
        sample_rate: if config.sample_rate.is_finite() {
            config.sample_rate.clamp(0.0, 1.0)
        } else {
            0.0
        },
        retention_count: config.retention_count,
    }
}

fn validate_runtime_channel_ownership(
    descriptor: &RuntimeChannelDescriptor,
) -> Result<(), ChannelRegistrationError> {
    match descriptor.owner.source {
        DiagnosticsChannelSource::Mod => {
            let Some(owner_id) = descriptor.owner.owner_id.as_ref() else {
                return Err(ChannelRegistrationError::InvalidOwnership {
                    channel_id: descriptor.channel_id.clone(),
                    reason: "mod channel missing owner_id".to_string(),
                });
            };
            let expected_prefix = format!("mod.{owner_id}.");
            if !descriptor.channel_id.starts_with(&expected_prefix) {
                return Err(ChannelRegistrationError::InvalidOwnership {
                    channel_id: descriptor.channel_id.clone(),
                    reason: format!("mod channels must use namespace '{expected_prefix}*'"),
                });
            }
        },
        DiagnosticsChannelSource::Verse => {
            if !descriptor.channel_id.starts_with("verse.") {
                return Err(ChannelRegistrationError::InvalidOwnership {
                    channel_id: descriptor.channel_id.clone(),
                    reason: "verse channels must use namespace 'verse.*'".to_string(),
                });
            }
        },
        _ => {},
    }
    Ok(())
}

fn validate_runtime_channel_schema(
    descriptor: &RuntimeChannelDescriptor,
) -> Result<(), ChannelRegistrationError> {
    if descriptor.schema_version == 0 {
        return Err(ChannelRegistrationError::InvalidSchema {
            channel_id: descriptor.channel_id.clone(),
            reason: "schema_version must be greater than zero".to_string(),
        });
    }

    if let DiagnosticPayloadSchema::Structured(fields) = &descriptor.payload_schema
        && fields.is_empty()
    {
        return Err(ChannelRegistrationError::InvalidSchema {
            channel_id: descriptor.channel_id.clone(),
            reason: "structured payload schema must declare at least one field".to_string(),
        });
    }

    if let SamplingPolicy::SampleRate(rate) = descriptor.sampling
        && !(0.0..=1.0).contains(&rate)
    {
        return Err(ChannelRegistrationError::InvalidSchema {
            channel_id: descriptor.channel_id.clone(),
            reason: "sampling rate must be within 0.0..=1.0".to_string(),
        });
    }

    Ok(())
}
