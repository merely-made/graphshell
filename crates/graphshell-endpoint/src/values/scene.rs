// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! [`scenes`](super::scenes) and sceno's scene.

use sceno as d;

use super::convert::{Convert, cases, record};
use super::scenes as w;

record!(w::Vec2 = d::Vec2 { x, y });
record!(w::Size2 = d::Size2 { w, h });
record!(w::Rect = d::Rect { origin, size });
record!(w::Transform2 = d::Transform2 { translate, scale, rotate });
record!(w::SourceRef = d::SourceRef { adapter, id });
cases!(w::Hold = d::Hold { Seeded, Anchored, Pinned });
record!(w::HeldPlacement = d::HeldPlacement { source, at, hold });
record!(w::HonoredHold = d::HonoredHold { instance, placement });
record!(w::SceneFrame = d::SceneFrame { spec, space });
record!(w::Space = d::Space { parent, transform, name });
record!(w::Backdrop = d::Backdrop {
    source, space, transform, footprint, kind, visible, collidable
});
record!(w::ProjectedItem = d::ProjectedItem {
    source, space, transform, footprint, representation, layer, visible, hit, channels
});
cases!(w::RelationForm = d::RelationForm { Stroke, Containment, Adjacency, MatrixCell, Order });
cases!(w::LinkStratum = d::LinkStratum { Resource, Surface });
record!(w::LinkKey = d::LinkKey { stratum, first, second });
record!(w::LinkMarks = d::LinkMarks { forward, reverse, opposed });
record!(w::RoutedRelation = d::RoutedRelation {
    form, from, to, space, points, kind, weight, link_key, marks, strength
});
record!(w::RelationConstraint = d::RelationConstraint { id, from, to, form });
record!(w::RelationConstraintReport = d::RelationConstraintReport {
    constraint, honored, reason
});
record!(w::Region = d::Region { members, space, contour, label, confidence });
cases!(w::FoldDirection = d::FoldDirection { Outgoing, Incoming });
record!(w::BoundaryBundle = d::BoundaryBundle { outside, direction, family, count });
record!(w::FoldBoundary = d::FoldBoundary { internal_relations, bundles });
record!(w::Fold = d::Fold { members, stand_in, rule, boundary, label });
record!(w::Scene = d::Scene {
    frame, sources, spaces, backdrops, items, relations, relation_constraints,
    arrangement_order, regions, folds, bounds, generation, unmet_holds, honored_holds
});

impl Convert<w::Footprint> for d::Footprint {
    fn convert(self) -> Result<w::Footprint, String> {
        Ok(match self {
            Self::Point => w::Footprint::Point,
            Self::Circle { radius } => w::Footprint::Circle(radius),
            Self::Rect { size } => w::Footprint::Rect(size.convert()?),
            Self::Polygon { points } => w::Footprint::Polygon(points.convert()?),
            Self::Path { points, width } => w::Footprint::Path(w::FootprintPath {
                points: points.convert()?,
                width,
            }),
        })
    }
}

impl Convert<d::Footprint> for w::Footprint {
    fn convert(self) -> Result<d::Footprint, String> {
        Ok(match self {
            Self::Point => d::Footprint::Point,
            Self::Circle(radius) => d::Footprint::Circle { radius },
            Self::Rect(size) => d::Footprint::Rect {
                size: size.convert()?,
            },
            Self::Polygon(points) => d::Footprint::Polygon {
                points: points.convert()?,
            },
            Self::Path(path) => d::Footprint::Path {
                points: path.points.convert()?,
                width: path.width,
            },
        })
    }
}

impl Convert<w::Representation> for d::Representation {
    fn convert(self) -> Result<w::Representation, String> {
        Ok(match self {
            Self::Glyph => w::Representation::Glyph,
            Self::Card => w::Representation::Card,
            Self::Snapshot => w::Representation::Snapshot,
            Self::LivePane => w::Representation::LivePane,
            Self::Open { kind } => w::Representation::Open(kind),
        })
    }
}

impl Convert<d::Representation> for w::Representation {
    fn convert(self) -> Result<d::Representation, String> {
        Ok(match self {
            Self::Glyph => d::Representation::Glyph,
            Self::Card => d::Representation::Card,
            Self::Snapshot => d::Representation::Snapshot,
            Self::LivePane => d::Representation::LivePane,
            Self::Open(kind) => d::Representation::Open { kind },
        })
    }
}

impl Convert<w::Frame> for d::Frame {
    fn convert(self) -> Result<w::Frame, String> {
        Ok(match self {
            Self::Unbounded { origin } => w::Frame::Unbounded(origin.convert()?),
            Self::Bounded { bounds } => w::Frame::Bounded(bounds.convert()?),
            Self::Nested { bounds, transform } => w::Frame::Nested(w::NestedFrame {
                bounds: bounds.convert()?,
                transform: transform.convert()?,
            }),
            Self::Flow { origin, width } => w::Frame::Flow(w::FlowFrame {
                origin: origin.convert()?,
                width,
            }),
        })
    }
}

impl Convert<d::Frame> for w::Frame {
    fn convert(self) -> Result<d::Frame, String> {
        Ok(match self {
            Self::Unbounded(origin) => d::Frame::Unbounded {
                origin: origin.convert()?,
            },
            Self::Bounded(bounds) => d::Frame::Bounded {
                bounds: bounds.convert()?,
            },
            Self::Nested(nested) => d::Frame::Nested {
                bounds: nested.bounds.convert()?,
                transform: nested.transform.convert()?,
            },
            Self::Flow(flow) => d::Frame::Flow {
                origin: flow.origin.convert()?,
                width: flow.width,
            },
        })
    }
}

impl Convert<w::StandIn> for d::StandIn {
    fn convert(self) -> Result<w::StandIn, String> {
        Ok(match self {
            Self::Member(member) => w::StandIn::Member(member.0),
            Self::Summary { label } => w::StandIn::Summary(label),
        })
    }
}

impl Convert<d::StandIn> for w::StandIn {
    fn convert(self) -> Result<d::StandIn, String> {
        Ok(match self {
            Self::Member(member) => d::StandIn::Member(d::InstanceId(member)),
            Self::Summary(label) => d::StandIn::Summary { label },
        })
    }
}

impl Convert<w::FoldRule> for d::FoldRule {
    fn convert(self) -> Result<w::FoldRule, String> {
        Ok(match self {
            Self::Selection => w::FoldRule::Selection,
            Self::Descendants {
                root,
                family,
                direction,
            } => w::FoldRule::Descendants(w::FoldDescendants {
                root: root.0,
                family,
                direction: direction.convert()?,
            }),
        })
    }
}

impl Convert<d::FoldRule> for w::FoldRule {
    fn convert(self) -> Result<d::FoldRule, String> {
        Ok(match self {
            Self::Selection => d::FoldRule::Selection,
            Self::Descendants(of) => d::FoldRule::Descendants {
                root: d::InstanceId(of.root),
                family: of.family,
                direction: of.direction.convert()?,
            },
        })
    }
}
