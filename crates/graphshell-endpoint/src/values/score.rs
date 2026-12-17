// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! [`scores`](super::scores) and sceno's score.

use sceno as d;

use super::convert::{Convert, cases, record};
use super::scores as w;

cases!(w::SpiralCurve = d::SpiralCurve { SquareRoot, Linear, Quadratic, Logarithmic });
record!(w::Spiral = d::Spiral { center, spacing, angle_radians, curve });
record!(w::Grid = d::Grid { origin, cell, columns, gap });
record!(w::Geographic = d::Geographic { origin, units_per_coordinate, invert_y });
record!(w::Hulls = d::Hulls { origin, units_per_coordinate, invert_y, bounds });
record!(w::Stack = d::Stack { layer_gap, row_gap, center });
cases!(w::PenroseVariant = d::PenroseVariant { Rhombus, KiteDart });
cases!(w::Depth = d::SubdivisionCount { Auto; Explicit });
cases!(w::Depth = d::IterationDepth { Auto; Explicit });
cases!(w::UnusedVertexPolicy = d::UnusedVertexPolicy { LeaveEmpty, ClipToHull, HideTiling });
record!(w::Penrose = d::Penrose {
    variant, subdivision_count, unused_vertices, center, tile_scale
});
cases!(w::LSystemGrammar = d::LSystemGrammar { Hilbert, Koch, Dragon; Named });
record!(w::LSystem = d::LSystem {
    grammar, iteration_depth, origin, size, rotation, reverse_order
});
cases!(w::TimelineFallback = d::TimelineFallback {
    LeaveInPlace, StackBelowOrigin, StackPastEnd
});
record!(w::Timeline = d::Timeline { origin, axis_length, row_gap, fallback });
record!(w::Kanban = d::Kanban {
    origin, column_gap, row_gap, column_order, include_other_column
});
cases!(w::EmbeddingFallback = d::EmbeddingFallback {
    LeaveInPlace, CollapseToOrigin, RingOutside
});
record!(w::Embedded = d::Embedded { origin, scale, rotation, fallback });
cases!(w::RadialAngularPolicy = d::RadialAngularPolicy { Uniform, Weighted, HashSorted });
cases!(w::RadialUnreachablePolicy = d::RadialUnreachablePolicy {
    OuterRing, Center, LeaveInPlace
});
record!(w::Radial = d::Radial {
    center, ring_spacing, angular_policy, rotation_offset, unreachable_policy
});
cases!(w::PartitionForm = d::PartitionForm { Tiles, Rings });
record!(w::Partition = d::Partition { bounds, whole, form, gap });
record!(w::Setscape = d::Setscape { bounds, sets });
record!(w::Mosaic = d::Mosaic { origin, unit_area, aspect, gap, header, group_order });
record!(w::Crystal = d::Crystal { origin, tile, smallest_side, spacing });
record!(w::TableHeading = d::TableHeading { position, level, label, count });
record!(w::Table = d::Table { origin, columns, row_height, header, headings });
cases!(w::AxisValue = d::AxisValue { ; Numeric, Categorical });
record!(w::ScoreItem = d::ScoreItem {
    source, ordinal, footprint, representation, placement, layer, visible, axis, embedding,
    weight
});

macro_rules! arrangements {
    ($($family:ident),* $(,)?) => {
        impl Convert<w::Arrangement> for d::Arrangement {
            fn convert(self) -> Result<w::Arrangement, String> {
                Ok(match self {
                    $(Self::$family(v) => w::Arrangement::$family(v.convert()?),)*
                    Self::Custom { id, config } => {
                        w::Arrangement::Custom(w::CustomArrangement {
                            id,
                            config: config.to_string(),
                        })
                    },
                })
            }
        }

        impl Convert<d::Arrangement> for w::Arrangement {
            fn convert(self) -> Result<d::Arrangement, String> {
                Ok(match self {
                    $(Self::$family(v) => d::Arrangement::$family(v.convert()?),)*
                    Self::Custom(custom) => d::Arrangement::Custom {
                        config: serde_json::from_str(&custom.config)
                            .map_err(|e| format!("arrangement {}: {e}", custom.id))?,
                        id: custom.id,
                    },
                })
            }
        }
    };
}

arrangements!(
    Spiral, Grid, Geographic, Hulls, Stack, Penrose, LSystem, Timeline, Kanban, Embedded, Radial,
    Partition, Setscape, Mosaic, Crystal, Table,
);

impl Convert<w::Placement> for d::Placement {
    fn convert(self) -> Result<w::Placement, String> {
        Ok(match self {
            Self::Ordinal => w::Placement::Ordinal,
            Self::Cell { column, row } => w::Placement::Cell(w::Cell { column, row }),
            Self::Coordinate(at) => w::Placement::Coordinate(at.convert()?),
        })
    }
}

impl Convert<d::Placement> for w::Placement {
    fn convert(self) -> Result<d::Placement, String> {
        Ok(match self {
            Self::Ordinal => d::Placement::Ordinal,
            Self::Cell(w::Cell { column, row }) => d::Placement::Cell { column, row },
            Self::Coordinate(at) => d::Placement::Coordinate(at.convert()?),
        })
    }
}

impl Convert<w::Score> for d::Score {
    fn convert(self) -> Result<w::Score, String> {
        Ok(w::Score {
            version: self.version,
            arrangement: self.arrangement.convert()?,
            frame: self.frame.convert()?,
            items: self.items.convert()?,
            holds: self.holds.convert()?,
            generation: self.generation,
        })
    }
}

/// Reads an older score in this reader's meaning and refuses a newer one, as sceno's own
/// decoder does.
impl Convert<d::Score> for w::Score {
    fn convert(self) -> Result<d::Score, String> {
        d::Score {
            version: self.version,
            arrangement: self.arrangement.convert()?,
            frame: self.frame.convert()?,
            items: self.items.convert()?,
            holds: self.holds.convert()?,
            generation: self.generation,
        }
        .received()
        .map_err(|e| e.to_string())
    }
}
