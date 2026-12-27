use super::*;

pub(crate) fn link_hit_test_segments_mapped(
    segments: Vec<LinkAppearanceSegment>,
    point: Point2D<f32>,
    tolerance: f32,
    node_visible: impl Fn(NodeKey) -> bool,
    include: impl Fn(&LinkAppearanceSegment) -> bool,
    project: impl Fn(Point2D<f32>) -> Point2D<f32>,
) -> Option<LinkAppearance> {
    segments
        .into_iter()
        .filter(|segment| {
            include(segment)
                && node_visible(segment.appearance.display_from)
                && node_visible(segment.appearance.display_to)
        })
        .filter_map(|segment| {
            let distance = polyline_distance(point, &segment.points, &project);
            (distance <= tolerance).then_some((segment.appearance, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(appearance, _)| LinkAppearance::clone(&appearance))
}

pub(crate) fn links_in_rect_segments_mapped(
    segments: Vec<LinkAppearanceSegment>,
    region: Box2D<f32>,
    node_visible: impl Fn(NodeKey) -> bool,
    project: impl Fn(Point2D<f32>) -> Point2D<f32>,
) -> Vec<LinkAppearance> {
    segments
        .into_iter()
        .filter(|segment| {
            node_visible(segment.appearance.display_from)
                && node_visible(segment.appearance.display_to)
                && polyline_intersects_box(&segment.points, region, &project)
        })
        .fold(
            std::collections::BTreeMap::new(),
            |mut appearances, segment| {
                appearances
                    .entry(segment.appearance.key.clone())
                    .or_insert_with(|| LinkAppearance::clone(&segment.appearance));
                appearances
            },
        )
        .into_values()
        .collect()
}
