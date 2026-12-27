use std::collections::{BTreeMap, HashMap};

use kernel::graph::NodeKey;
use sceno::{Arrangement, Rect, SET_SEPARATOR, Size2, Vec2};

use super::{Disclosures, project_arrangement, project_score, score_from_request};
use crate::projection::Projection;
use crate::request::{AxisValue, ProjectionRequest};
use crate::signals::WEIGHT_DEGREE;
use crate::strategy::LayoutStrategy;

fn viewport(request: &ProjectionRequest<'_>) -> Rect {
    let size = request.intent.target_size.logical_size();
    Rect::new(
        Vec2::new(-size.width / 2.0, -size.height / 2.0),
        Size2::new(size.width, size.height),
    )
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartitionAdapter {
    pub config: sceno::Partition,
}

impl PartitionAdapter {
    pub const PROJECTION_ID: &'static str = "partition.default";
}

impl LayoutStrategy for PartitionAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let mut disclosures = Disclosures::from_intent(request);
        if let Ok(weights) = request.signals.weights(WEIGHT_DEGREE) {
            disclosures = disclosures.with_weight(
                weights
                    .weights
                    .iter()
                    .map(|(key, w)| (*key, w.max(0.0) + 1.0))
                    .collect(),
            );
        }
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Partition(sceno::Partition {
                bounds: viewport(request),
                ..self.config.clone()
            }),
            &disclosures,
            Vec::new(),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetsAdapter {
    pub config: sceno::Setscape,
}

impl SetsAdapter {
    pub const PROJECTION_ID: &'static str = "sets.default";
    pub const DEFAULT_SETS: usize = 4;
}

pub fn common_sets(axis: &HashMap<NodeKey, AxisValue>, limit: usize) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for value in axis.values() {
        if let AxisValue::Categorical(tags) = value {
            for tag in tags
                .split(SET_SEPARATOR)
                .map(str::trim)
                .filter(|t| !t.is_empty())
            {
                *counts.entry(tag).or_default() += 1;
            }
        }
    }
    let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(tag, _)| tag.to_owned())
        .collect()
}

impl LayoutStrategy for SetsAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let axis = request.intent.axis_values.clone().unwrap_or_default();
        let sets = if self.config.sets.is_empty() {
            common_sets(&axis, Self::DEFAULT_SETS)
        } else {
            self.config.sets.clone()
        };
        let tier = request
            .graph
            .nodes()
            .map(|(key, _)| {
                (
                    key,
                    if request.intent.focus == Some(key) {
                        1.0
                    } else {
                        0.0
                    },
                )
            })
            .collect();
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Setscape(sceno::Setscape {
                bounds: viewport(request),
                sets,
            }),
            &Disclosures::from_intent(request).with_weight(tier),
            Vec::new(),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MosaicAdapter {
    pub config: sceno::Mosaic,
    pub order: Vec<NodeKey>,
    pub scale: HashMap<NodeKey, f32>,
}

impl MosaicAdapter {
    pub const PROJECTION_ID: &'static str = "mosaic.default";
}

impl LayoutStrategy for MosaicAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let degree: HashMap<NodeKey, f32> = request
            .signals
            .weights(WEIGHT_DEGREE)
            .map(|weights| weights.weights.iter().copied().collect())
            .unwrap_or_default();
        let weight = request
            .graph
            .nodes()
            .map(|(key, _)| {
                let base = degree.get(&key).copied().unwrap_or(0.0).max(0.0) + 1.0;
                (key, base * self.scale.get(&key).copied().unwrap_or(1.0))
            })
            .collect();
        let disclosures = Disclosures::from_intent(request).with_weight(weight);
        let arrangement = Arrangement::Mosaic(self.config.clone());
        let (mut score, keys) = match score_from_request(request, arrangement, &disclosures) {
            Ok(scored) => scored,
            Err(fault) => {
                return super::faulted_projection(Self::PROJECTION_ID, vec![fault])
                    .with_graph_coverage(request.graph);
            },
        };
        if keys.is_empty() {
            return super::empty_projection(Self::PROJECTION_ID).with_graph_coverage(request.graph);
        }
        let rank: HashMap<NodeKey, usize> = self
            .order
            .iter()
            .enumerate()
            .map(|(i, key)| (*key, i))
            .collect();
        let mut paired: Vec<_> = score.items.drain(..).zip(keys).collect();
        paired.sort_by_key(|(item, key)| {
            (rank.get(key).copied().unwrap_or(usize::MAX), item.ordinal)
        });
        let mut keys = Vec::with_capacity(paired.len());
        for (ordinal, (mut item, key)) in paired.into_iter().enumerate() {
            item.ordinal = ordinal as u32;
            score.items.push(item);
            keys.push(key);
        }
        project_score(Self::PROJECTION_ID, request, &score, &keys)
    }
}
