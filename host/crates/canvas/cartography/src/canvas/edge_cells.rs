use std::sync::Arc;

use euclid::default::{Box2D, Point2D, Vector2D};
use kernel::graph::RelationTerm;
use kernel::graph::{Graph, NodeKey};
use kernel::workspace::ids as ws;
use mere::model::RelationSelector;
use mere::profile::core::ids as core;
use mere::profile::intern::TermId;
use paint_list_api::ColorF;
use scenograph::link::{
    LinkAssertion, LinkLegacyMember, LinkPairReading, LinkSource, LinkStratum,
};
use seiche::LayoutView;

use crate::canvas::{EdgeCell, LinkAppearance};

use super::hides::Hides;
use super::node_billboard::NodeBillboard;
use super::scene_paint::Camera;

#[path = "edge_cells/held.rs"]
mod held;
pub(crate) use held::{HeldLink, HeldLinks, LinkMemo};

#[path = "edge_cells/paint.rs"]
mod paint;
pub(crate) use paint::{ARROW_FROM_PX, ARROW_LENGTH};
pub(crate) use paint::{link_halos, link_overlay_from_segments, link_width, stratum_color, stroke};

fn hold_links(appearances: Vec<LinkAppearance>) -> Vec<HeldLink> {
    let mut links: Vec<HeldLink> = appearances
        .into_iter()
        .map(|appearance| HeldLink {
            from: appearance.display_from,
            to: appearance.display_to,
            paired: false,
            forward: usize::from(appearance.marks.forward),
            reverse: usize::from(appearance.marks.reverse),
            appearance: Arc::new(appearance),
        })
        .collect();
    for pair in links.chunk_by_mut(|a, b| (a.from, a.to) == (b.from, b.to)) {
        let paired = pair.len() > 1;
        pair.iter_mut().for_each(|link| link.paired = paired);
    }
    links
}

pub(crate) fn visible_link_geometry(
    graph: &Graph,
    view: &LayoutView,
    hides: Hides<'_>,
    node_size: impl Fn(NodeKey) -> f32,
) -> (Vec<LinkAppearanceSegment>, Vec<LinkPairReading>) {
    let (appearances, readings) = visible_appearances(graph, hides);
    (
        place_links(
            &hold_links(appearances),
            |key| view.position_of(key),
            None,
            node_size,
        ),
        readings,
    )
}

fn visible_appearances(
    graph: &Graph,
    hides: Hides<'_>,
) -> (Vec<LinkAppearance>, Vec<LinkPairReading>) {
    let source = LinkSource::Unavailable {
        reason:
            "Pictograph receives a graph without its owning source authority or public revision"
                .into(),
    };
    let pairs: std::collections::BTreeSet<_> = graph
        .projected_relations()
        .map(|(_, row)| endpoint_pair(row.from, row.to))
        .collect();
    let mut appearances = Vec::new();
    let mut visible_readings = Vec::new();
    for (a, b) in pairs {
        let (Some(a_node), Some(b_node)) = (graph.get_node(a), graph.get_node(b)) else {
            continue;
        };
        let Ok(pair) = super::link_reading::read_link(graph, a_node.id, b_node.id, source.clone())
        else {
            continue;
        };
        let mut visible_pair = LinkPairReading {
            source: pair.source,
            links: Vec::new(),
            coverage: pair.coverage,
        };
        for mut reading in pair.links {
            if hides.links.contains(&reading.key) {
                continue;
            }
            reading.buckets.retain_mut(|bucket| {
                let (Ok(from_id), Ok(to_id)) = (
                    bucket.displayed_from.parse::<uuid::Uuid>(),
                    bucket.displayed_to.parse::<uuid::Uuid>(),
                ) else {
                    return false;
                };
                let (Some(display_from), Some(display_to)) = (
                    graph.get_node_key_by_id(from_id),
                    graph.get_node_key_by_id(to_id),
                ) else {
                    return false;
                };
                bucket.assertions.retain(|assertion| {
                    if hides.assertions.contains(&assertion.id) {
                        return false;
                    }
                    let Some(selector) = selector_for_link_assertion(assertion) else {
                        return true;
                    };
                    !hides.cells.contains(&EdgeCell {
                        from: display_from,
                        to: display_to,
                        selector,
                    })
                });
                bucket.legacy_members.retain(|member| {
                    let Some(selector) = selector_for_legacy_member(member) else {
                        return true;
                    };
                    !hides.cells.contains(&EdgeCell {
                        from: display_from,
                        to: display_to,
                        selector,
                    })
                });
                !bucket.assertions.is_empty() || !bucket.legacy_members.is_empty()
            });
            if reading.buckets.is_empty() {
                continue;
            }
            let summary = reading.rest_summary(&a_node.id.to_string(), &b_node.id.to_string());
            appearances.push(LinkAppearance {
                key: reading.key.clone(),
                display_from: a,
                display_to: b,
                marks: summary.marks,
                strength: summary.strength,
            });
            visible_pair.links.push(reading);
        }
        if !visible_pair.links.is_empty() {
            visible_readings.push(visible_pair);
        }
    }
    (appearances, visible_readings)
}

const PAIR_OFFSET: f32 = 3.0;
const LINK_REACH: f32 = 1.0;
const SELF_LINK_REACH: f32 = 16.0;

pub(crate) fn pair_offset(
    from: Point2D<f32>,
    to: Point2D<f32>,
    stratum: LinkStratum,
) -> Vector2D<f32> {
    let along = to - from;
    let length = along.length().max(f32::EPSILON);
    let offset = match stratum {
        LinkStratum::Surface => -PAIR_OFFSET,
        LinkStratum::Resource => PAIR_OFFSET,
    };
    Vector2D::new(-along.y, along.x) * (offset / length)
}

pub(crate) fn place_pair(
    link: &HeldLink,
    position: &impl Fn(NodeKey) -> Option<Point2D<f32>>,
    region: Option<Box2D<f32>>,
    self_size: Option<f32>,
) -> Option<[Point2D<f32>; 2]> {
    let (mut from, mut to) = (position(link.from)?, position(link.to)?);
    if link.paired && link.from != link.to {
        let offset = pair_offset(from, to, link.appearance.key.stratum);
        from += offset;
        to += offset;
    }
    let reach = self_size.map_or(LINK_REACH, |side| side + SELF_LINK_REACH);
    if region.is_some_and(|region| {
        from.x.max(to.x) + reach < region.min.x
            || from.x.min(to.x) - reach > region.max.x
            || from.y.max(to.y) + reach < region.min.y
            || from.y.min(to.y) - reach > region.max.y
    }) {
        return None;
    }
    Some([from, to])
}

pub(crate) fn place_links<'a>(
    links: impl IntoIterator<Item = &'a HeldLink>,
    position: impl Fn(NodeKey) -> Option<Point2D<f32>>,
    region: Option<Box2D<f32>>,
    node_size: impl Fn(NodeKey) -> f32,
) -> Vec<LinkAppearanceSegment> {
    let mut segments = Vec::new();
    for link in links {
        let size = (link.from == link.to).then(|| node_size(link.from));
        let Some([from, to]) = place_pair(link, &position, region, size) else {
            continue;
        };
        let points = if let Some(size) = size {
            self_link_points(from, size, link.appearance.key.stratum)
        } else {
            vec![from, to]
        };
        segments.push(LinkAppearanceSegment {
            appearance: Arc::clone(&link.appearance),
            from,
            to,
            points,
            responsive: false,
        });
    }
    segments
}

#[cfg(test)]
#[path = "edge_cells/self_link_tests.rs"]
mod self_link_tests;

#[cfg(test)]
#[path = "edge_cells/memo_tests.rs"]
mod memo_tests;

fn selector_for_link_assertion(assertion: &LinkAssertion) -> Option<RelationSelector> {
    Some(RelationTerm::predicate(&assertion.predicate).selector())
}

fn selector_for_legacy_member(member: &LinkLegacyMember) -> Option<RelationSelector> {
    super::relationship_topology::legacy_relation_kind(member).map(|kind| kind.selector())
}

#[derive(Clone, Debug)]
pub(crate) struct LinkAppearanceSegment {
    pub appearance: Arc<LinkAppearance>,
    pub from: Point2D<f32>,
    pub to: Point2D<f32>,
    pub points: Vec<Point2D<f32>>,
    pub responsive: bool,
}

impl LinkAppearanceSegment {
    pub(crate) fn is_self_link(&self) -> bool {
        self.appearance.display_from == self.appearance.display_to
    }
}

fn polyline_distance(
    point: Point2D<f32>,
    points: &[Point2D<f32>],
    project: &impl Fn(Point2D<f32>) -> Point2D<f32>,
) -> f32 {
    points
        .windows(2)
        .map(|pair| point_segment_distance(point, project(pair[0]), project(pair[1])))
        .fold(f32::INFINITY, f32::min)
}

fn polyline_intersects_box(
    points: &[Point2D<f32>],
    region: Box2D<f32>,
    project: &impl Fn(Point2D<f32>) -> Point2D<f32>,
) -> bool {
    points
        .windows(2)
        .any(|pair| segment_intersects_box(project(pair[0]), project(pair[1]), region))
}

pub(crate) use super::relationship_topology::selector_for_relation_kind;

pub(crate) fn edge_cell_for_relation(from: NodeKey, to: NodeKey, kind: &RelationTerm) -> EdgeCell {
    EdgeCell {
        from,
        to,
        selector: selector_for_relation_kind(kind),
    }
}

fn endpoint_pair(a: NodeKey, b: NodeKey) -> (NodeKey, NodeKey) {
    if a <= b { (a, b) } else { (b, a) }
}

pub(crate) fn relation_family_color(family: TermId) -> ColorF {
    match family {
        ws::FAMILY_TRAVERSAL => ColorF::new(0.55, 0.72, 0.92, 0.62),
        core::FAMILY_CONTAINMENT => ColorF::new(0.47, 0.80, 0.58, 0.70),
        ws::FAMILY_ARRANGEMENT => ColorF::new(0.75, 0.63, 0.92, 0.70),
        core::FAMILY_IMPORTED => ColorF::new(0.50, 0.78, 0.82, 0.68),
        core::FAMILY_PROVENANCE => ColorF::new(0.90, 0.58, 0.68, 0.72),
        _ => ColorF::new(0.93, 0.70, 0.34, 0.76),
    }
}

fn point_segment_distance(p: Point2D<f32>, a: Point2D<f32>, b: Point2D<f32>) -> f32 {
    let ab = b - a;
    let len2 = ab.square_length();
    if len2 <= f32::EPSILON {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    let proj = a + ab * t;
    (p - proj).length()
}

fn segment_intersects_box(a: Point2D<f32>, b: Point2D<f32>, r: Box2D<f32>) -> bool {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let p = [-dx, dx, -dy, dy];
    let q = [a.x - r.min.x, r.max.x - a.x, a.y - r.min.y, r.max.y - a.y];
    let mut u1 = 0.0_f32;
    let mut u2 = 1.0_f32;
    for i in 0..4 {
        if p[i].abs() < f32::EPSILON {
            if q[i] < 0.0 {
                return false;
            }
        } else {
            let t = q[i] / p[i];
            if p[i] < 0.0 {
                if t > u2 {
                    return false;
                }
                if t > u1 {
                    u1 = t;
                }
            } else {
                if t < u1 {
                    return false;
                }
                if t < u2 {
                    u2 = t;
                }
            }
        }
    }
    u1 <= u2
}

#[path = "edge_cells/hit_test.rs"]
mod hit_test;

pub(crate) use hit_test::{link_hit_test_segments_mapped, links_in_rect_segments_mapped};

#[cfg(test)]
#[path = "edge_cells/test_support.rs"]
mod test_support;
#[cfg(test)]
pub(crate) use test_support::{
    link_hit_test, link_hit_test_segments, visible_link_appearances,
    visible_link_segments_with_assertion_hides,
};

#[path = "edge_cells/self_link.rs"]
mod self_link;

use self_link::self_link_points;

pub(crate) use self_link::attach_self_link_geometry;
