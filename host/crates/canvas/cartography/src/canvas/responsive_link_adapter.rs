use std::collections::BTreeMap;

use numen::{ResponsiveLink, evaluate_responsive_paths};
use scenograph::link::{LinkKey, LinkPairReading};

pub use numen::{
    FieldDef, FieldId, FieldRegistry, MAX_COMPATIBILITY_KEY_BYTES, MAX_CONTROL_POINTS,
    MAX_FIELD_AST_DEPTH, MAX_FIELD_AST_NODES, MAX_FIELDS, MAX_ITERATIONS, MAX_LINKS, PathField,
    ResponsivePath, ResponsivePathConfig, ResponsivePathError, ScalarField, VectorField,
    eval_vector,
};

pub const MAX_RESPONSIVE_APPEARANCES: usize = numen::MAX_LINKS;
pub const MAX_SOURCE_BUCKETS: usize = 1024;
pub const MAX_SOURCE_ID_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct AppearanceCompatibility<'a> {
    pub reading_index: usize,
    pub link_key: &'a LinkKey,
    pub displayed_first: &'a str,
    pub displayed_second: &'a str,
    pub compatibility: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceBucketRef {
    pub reading_index: usize,
    pub link_index: usize,
    pub bucket_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResponsiveAppearance<'a> {
    pub evaluator_id: u64,
    pub start_endpoint_handle: u64,
    pub end_endpoint_handle: u64,
    pub reading_index: usize,
    pub link_index: usize,
    pub link_key: &'a LinkKey,
    pub displayed_start: &'a str,
    pub displayed_end: &'a str,
    pub compatibility: Option<String>,
    pub buckets: Vec<SourceBucketRef>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndpointHandle<'a> {
    pub evaluator_id: u64,
    pub displayed_id: &'a str,
    pub position: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct ResponsivePathBatch<'a> {
    pub paths: Vec<ResponsivePath>,
    pub appearances: Vec<ResponsiveAppearance<'a>>,
    pub endpoints: Vec<EndpointHandle<'a>>,
    pub readings: &'a [LinkPairReading],
    pub settings: ResponsivePathConfig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponsiveLinkAdapterError {
    TooManyReadings,
    TooManyAppearances,
    TooManySourceBuckets,
    SourceMismatch,
    EmptyAppearance,
    InconsistentDisplayedEndpoints,
    MissingDisplayedPosition,
    DuplicateCompatibility,
    StaleCompatibility,
    CompatibilityKeyTooLong,
    SourceIdentityTooLong,
    Evaluator(ResponsivePathError),
}

pub fn evaluate_link_appearances<'source, 'compat>(
    readings: &'source [LinkPairReading],
    compatibility: &[AppearanceCompatibility<'compat>],
    mut position_of: impl FnMut(&str) -> Option<(f32, f32)>,
    fields: &[PathField<'_>],
    registry: &FieldRegistry,
    settings: ResponsivePathConfig,
) -> Result<ResponsivePathBatch<'source>, ResponsiveLinkAdapterError> {
    if readings.len() > MAX_RESPONSIVE_APPEARANCES {
        return Err(ResponsiveLinkAdapterError::TooManyReadings);
    }
    if compatibility.len() > MAX_RESPONSIVE_APPEARANCES {
        return Err(ResponsiveLinkAdapterError::TooManyAppearances);
    }
    if compatibility
        .iter()
        .any(|declaration| declaration.compatibility.len() > MAX_COMPATIBILITY_KEY_BYTES)
    {
        return Err(ResponsiveLinkAdapterError::CompatibilityKeyTooLong);
    }
    if compatibility.iter().any(|declaration| {
        declaration.link_key.first.len() > MAX_SOURCE_ID_BYTES
            || declaration.link_key.second.len() > MAX_SOURCE_ID_BYTES
            || declaration.displayed_first.len() > MAX_SOURCE_ID_BYTES
            || declaration.displayed_second.len() > MAX_SOURCE_ID_BYTES
    }) {
        return Err(ResponsiveLinkAdapterError::SourceIdentityTooLong);
    }
    if let Some(first) = readings.first() {
        if readings
            .iter()
            .any(|reading| reading.source != first.source)
        {
            return Err(ResponsiveLinkAdapterError::SourceMismatch);
        }
    }

    let mut total_appearances = 0usize;
    let mut total_buckets = 0usize;
    for reading in readings {
        total_appearances = total_appearances.saturating_add(reading.links.len());
        if total_appearances > MAX_RESPONSIVE_APPEARANCES {
            return Err(ResponsiveLinkAdapterError::TooManyAppearances);
        }
        for link in &reading.links {
            if link.key.first.len() > MAX_SOURCE_ID_BYTES
                || link.key.second.len() > MAX_SOURCE_ID_BYTES
            {
                return Err(ResponsiveLinkAdapterError::SourceIdentityTooLong);
            }
            if link.buckets.is_empty() {
                return Err(ResponsiveLinkAdapterError::EmptyAppearance);
            }
            total_buckets = total_buckets.saturating_add(link.buckets.len());
            if total_buckets > MAX_SOURCE_BUCKETS {
                return Err(ResponsiveLinkAdapterError::TooManySourceBuckets);
            }
            if link
                .buckets
                .iter()
                .any(|bucket| bucket.assertions.is_empty() && bucket.legacy_members.is_empty())
            {
                return Err(ResponsiveLinkAdapterError::EmptyAppearance);
            }
        }
    }

    let mut endpoint_ids = BTreeMap::<&str, u64>::new();
    let mut endpoints = Vec::<EndpointHandle<'source>>::new();
    let mut appearances = Vec::with_capacity(total_appearances);
    let mut evaluator_links = Vec::with_capacity(total_appearances);
    let mut consumed_compatibility = vec![false; compatibility.len()];

    for (reading_index, reading) in readings.iter().enumerate() {
        for (link_index, link) in reading.links.iter().enumerate() {
            let first_bucket = &link.buckets[0];
            let (displayed_start, displayed_end) =
                if first_bucket.displayed_from <= first_bucket.displayed_to {
                    (
                        first_bucket.displayed_from.as_str(),
                        first_bucket.displayed_to.as_str(),
                    )
                } else {
                    (
                        first_bucket.displayed_to.as_str(),
                        first_bucket.displayed_from.as_str(),
                    )
                };
            for bucket in &link.buckets {
                if bucket.displayed_from.len() > MAX_SOURCE_ID_BYTES
                    || bucket.displayed_to.len() > MAX_SOURCE_ID_BYTES
                {
                    return Err(ResponsiveLinkAdapterError::SourceIdentityTooLong);
                }
                let pair_matches = (bucket.displayed_from == displayed_start
                    && bucket.displayed_to == displayed_end)
                    || (bucket.displayed_from == displayed_end
                        && bucket.displayed_to == displayed_start);
                if !pair_matches {
                    return Err(ResponsiveLinkAdapterError::InconsistentDisplayedEndpoints);
                }
            }

            let mut compatibility_key = None;
            for (index, declaration) in compatibility.iter().enumerate() {
                if declaration.reading_index != reading_index || declaration.link_key != &link.key {
                    continue;
                }
                let matches_pair = (declaration.displayed_first == displayed_start
                    && declaration.displayed_second == displayed_end)
                    || (declaration.displayed_first == displayed_end
                        && declaration.displayed_second == displayed_start);
                if matches_pair {
                    if consumed_compatibility[index] || compatibility_key.is_some() {
                        return Err(ResponsiveLinkAdapterError::DuplicateCompatibility);
                    }
                    consumed_compatibility[index] = true;
                    compatibility_key = Some(declaration.compatibility);
                }
            }

            let (start_endpoint_handle, start) = endpoint_handle(
                displayed_start,
                &mut endpoint_ids,
                &mut endpoints,
                &mut position_of,
            )?;
            let (end_endpoint_handle, end) = endpoint_handle(
                displayed_end,
                &mut endpoint_ids,
                &mut endpoints,
                &mut position_of,
            )?;
            let evaluator_id = u64::try_from(appearances.len())
                .map_err(|_| ResponsiveLinkAdapterError::TooManyAppearances)?;
            evaluator_links.push(ResponsiveLink {
                id: evaluator_id,
                start_endpoint_id: start_endpoint_handle,
                end_endpoint_id: end_endpoint_handle,
                start,
                end,
                compatibility: compatibility_key,
            });
            appearances.push(ResponsiveAppearance {
                evaluator_id,
                start_endpoint_handle,
                end_endpoint_handle,
                reading_index,
                link_index,
                link_key: &link.key,
                displayed_start,
                displayed_end,
                compatibility: compatibility_key.map(str::to_owned),
                buckets: (0..link.buckets.len())
                    .map(|bucket_index| SourceBucketRef {
                        reading_index,
                        link_index,
                        bucket_index,
                    })
                    .collect(),
            });
        }
    }
    if consumed_compatibility.iter().any(|used| !used) {
        return Err(ResponsiveLinkAdapterError::StaleCompatibility);
    }

    let paths = evaluate_responsive_paths(&evaluator_links, fields, registry, settings)
        .map_err(ResponsiveLinkAdapterError::Evaluator)?;
    Ok(ResponsivePathBatch {
        paths,
        appearances,
        endpoints,
        readings,
        settings,
    })
}

fn endpoint_handle<'a>(
    displayed_id: &'a str,
    endpoint_ids: &mut BTreeMap<&'a str, u64>,
    endpoints: &mut Vec<EndpointHandle<'a>>,
    position_of: &mut impl FnMut(&str) -> Option<(f32, f32)>,
) -> Result<(u64, (f32, f32)), ResponsiveLinkAdapterError> {
    if let Some(&handle) = endpoint_ids.get(displayed_id) {
        let index =
            usize::try_from(handle).map_err(|_| ResponsiveLinkAdapterError::TooManyAppearances)?;
        return Ok((handle, endpoints[index].position));
    }
    let handle = u64::try_from(endpoints.len())
        .map_err(|_| ResponsiveLinkAdapterError::TooManyAppearances)?;
    let position =
        position_of(displayed_id).ok_or(ResponsiveLinkAdapterError::MissingDisplayedPosition)?;
    endpoint_ids.insert(displayed_id, handle);
    endpoints.push(EndpointHandle {
        evaluator_id: handle,
        displayed_id,
        position,
    });
    Ok((handle, position))
}

#[cfg(test)]
#[path = "responsive_link_adapter_tests.rs"]
mod tests;
