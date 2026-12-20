use std::collections::HashMap;

use kernel::graph::NodeKey;
use sceno::Arrangement;

use crate::projection::Projection;
use crate::request::{AxisValue, ProjectionRequest};
use crate::signals::{COORDS_HOST, COORDS_SPECTRAL, ORDER_TIMELINE, RINGS_FOCUS, WEIGHT_DEGREE};
use crate::strategy::LayoutStrategy;

pub mod bounded;
pub mod changes;
pub mod matrix;
#[cfg(test)]
mod parity;
pub mod score;

pub use bounded::{MosaicAdapter, PartitionAdapter, SetsAdapter, common_sets};
pub use score::{
    Disclosures, empty_projection, faulted_projection, project_arrangement, project_score,
    score_from_request,
};

macro_rules! analytic_adapter {
    (
        $(#[$meta:meta])*
        $name:ident, $id:literal, $config:ty, $variant:path
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            pub config: $config,
        }

        impl $name {
            pub const PROJECTION_ID: &'static str = $id;
        }

        impl LayoutStrategy for $name {
            fn projection_id(&self) -> &'static str {
                Self::PROJECTION_ID
            }

            fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
                project_arrangement(
                    Self::PROJECTION_ID,
                    request,
                    $variant(self.config.clone()),
                    &Disclosures::from_intent(request),
                    Vec::new(),
                )
            }
        }
    };
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum GridColumns {
    #[default]
    Auto,
    Explicit(u32),
    AspectRatio(f32),
}

impl GridColumns {
    fn resolve(self, count: usize) -> u32 {
        let auto = || (count as f32).sqrt().ceil().max(1.0) as u32;
        match self {
            Self::Auto | Self::Explicit(0) => auto(),
            Self::Explicit(columns) => columns.max(1),
            Self::AspectRatio(ratio) => {
                let raw = (count as f32 * ratio.max(0.01)).sqrt().ceil() as u32;
                raw.max(1).min(count.max(1) as u32)
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridAdapter {
    pub origin: sceno::Vec2,
    pub pitch: f32,
    pub columns: GridColumns,
}

impl Default for GridAdapter {
    fn default() -> Self {
        Self {
            origin: sceno::Vec2::ZERO,
            pitch: 120.0,
            columns: GridColumns::Auto,
        }
    }
}

impl GridAdapter {
    pub const PROJECTION_ID: &'static str = "grid.default";
}

impl LayoutStrategy for GridAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let count = request
            .signals
            .order(ORDER_TIMELINE)
            .map_or(0, |order| order.order.len());
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Grid(sceno::Grid {
                origin: self.origin,
                cell: sceno::Vec2::ZERO,
                columns: self.columns.resolve(count),
                gap: self.pitch,
            }),
            &Disclosures::from_intent(request),
            Vec::new(),
        )
    }
}

analytic_adapter!(
    PhyllotaxisAdapter,
    "phyllotaxis.default",
    sceno::Spiral,
    Arrangement::Spiral
);

analytic_adapter!(
    PenroseAdapter,
    "penrose.default",
    sceno::Penrose,
    Arrangement::Penrose
);

analytic_adapter!(
    LSystemAdapter,
    "lsystem.default",
    sceno::LSystem,
    Arrangement::LSystem
);

analytic_adapter!(
    TimelineAdapter,
    "timeline.default",
    sceno::Timeline,
    Arrangement::Timeline
);

analytic_adapter!(
    KanbanAdapter,
    "kanban.default",
    sceno::Kanban,
    Arrangement::Kanban
);

pub const GRAPH_ONLY_STRATEGIES: &[&str] = &[
    PhyllotaxisAdapter::PROJECTION_ID,
    GridAdapter::PROJECTION_ID,
    SpectralAdapter::PROJECTION_ID,
    PenroseAdapter::PROJECTION_ID,
    LSystemAdapter::PROJECTION_ID,
];

pub fn project_graph_only(id: &str, request: &ProjectionRequest<'_>) -> Option<Projection> {
    Some(match id {
        PhyllotaxisAdapter::PROJECTION_ID => PhyllotaxisAdapter::default().project(request),
        GridAdapter::PROJECTION_ID => GridAdapter::default().project(request),
        SpectralAdapter::PROJECTION_ID => SpectralAdapter::default().project(request),
        PenroseAdapter::PROJECTION_ID => PenroseAdapter::default().project(request),
        LSystemAdapter::PROJECTION_ID => LSystemAdapter::default().project(request),
        _ => return None,
    })
}

fn read_coords(
    request: &ProjectionRequest<'_>,
    id: &str,
) -> (
    HashMap<NodeKey, sceno::Vec2>,
    Vec<crate::signals::SignalFault>,
) {
    match request.signals.coords(id) {
        Ok(coords) => (
            coords
                .coords
                .iter()
                .map(|(key, (x, y))| (*key, sceno::Vec2::new(*x, *y)))
                .collect(),
            Vec::new(),
        ),
        Err(fault) => (HashMap::new(), vec![fault]),
    }
}

pub fn channels_read(id: &str) -> &'static [&'static str] {
    match id {
        SpectralAdapter::PROJECTION_ID => &[ORDER_TIMELINE, COORDS_SPECTRAL],
        SemanticEmbeddingAdapter::PROJECTION_ID => &[ORDER_TIMELINE, COORDS_HOST],
        RadialAdapter::PROJECTION_ID => &[ORDER_TIMELINE, RINGS_FOCUS],
        PartitionAdapter::PROJECTION_ID | MosaicAdapter::PROJECTION_ID => {
            &[ORDER_TIMELINE, WEIGHT_DEGREE]
        },
        _ => &[ORDER_TIMELINE],
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SemanticEmbeddingAdapter {
    pub config: sceno::Embedded,
}

impl SemanticEmbeddingAdapter {
    pub const PROJECTION_ID: &'static str = "semantic.embedding";
}

impl LayoutStrategy for SemanticEmbeddingAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let (embedding, faults) = read_coords(request, COORDS_HOST);
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Embedded(self.config.clone()),
            &Disclosures::default().with_embedding(embedding),
            faults,
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpectralAdapter {
    pub config: sceno::Embedded,
    pub iterations: usize,
}

impl Default for SpectralAdapter {
    fn default() -> Self {
        Self {
            config: sceno::Embedded {
                scale: 320.0,
                ..sceno::Embedded::default()
            },
            iterations: 200,
        }
    }
}

impl SpectralAdapter {
    pub const PROJECTION_ID: &'static str = "spectral.default";
}

impl LayoutStrategy for SpectralAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        let (embedding, faults) = read_coords(request, COORDS_SPECTRAL);
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Embedded(sceno::Embedded {
                fallback: sceno::EmbeddingFallback::RingOutside,
                ..self.config.clone()
            }),
            &Disclosures::default().with_embedding(embedding),
            faults,
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RadialAdapter {
    pub config: sceno::Radial,
}

impl RadialAdapter {
    pub const PROJECTION_ID: &'static str = "radial.default";
}

impl LayoutStrategy for RadialAdapter {
    fn projection_id(&self) -> &'static str {
        Self::PROJECTION_ID
    }

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection {
        if request.intent.focus.is_none() {
            let mut projection =
                Projection::unavailable(request.graph, "projection focus unavailable");
            projection.metadata.strategy_id = Some(Self::PROJECTION_ID.into());
            projection.metadata.settled = true;
            return projection;
        }

        let mut faults = Vec::new();
        let mut disclosures = Disclosures::default();
        match request.signals.rings(RINGS_FOCUS) {
            Ok(rings) => {
                disclosures = disclosures.with_axis(
                    rings
                        .rings
                        .iter()
                        .map(|(key, ring)| (*key, AxisValue::Numeric(f64::from(*ring))))
                        .collect(),
                );
            },
            Err(fault) => faults.push(fault),
        }
        if matches!(
            self.config.angular_policy,
            sceno::RadialAngularPolicy::Weighted
        ) {
            match request.signals.weights(WEIGHT_DEGREE) {
                Ok(weights) => {
                    disclosures =
                        disclosures.with_weight(weights.weights.iter().copied().collect());
                },
                Err(fault) => faults.push(fault),
            }
        }
        project_arrangement(
            Self::PROJECTION_ID,
            request,
            Arrangement::Radial(self.config),
            &disclosures,
            faults,
        )
    }
}
