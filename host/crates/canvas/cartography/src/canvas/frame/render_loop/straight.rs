//! Build straight strokes directly for a plain Map. Keep one shape per
//! link in its original order: adjacent translucent links must still
//! accumulate at crossings. Bent paths, arrowheads, loops, clipping at a
//! silhouette and link selection use the general-purpose painter.
use super::*;
use crate::canvas::edge_cells::{self, ARROW_FROM_PX, ARROW_LENGTH};
use euclid::default::Box2D;
use netrender::{
    NO_CLIP, SHARP_CLIP, SceneOp, ScenePath, ScenePathStroke, SceneShape, SceneStrokeCap,
    SceneStrokeJoin,
};

pub(super) struct Straight {
    points: [Point2D<f32>; 2],
    color: ColorF,
    width: f32,
}

impl Straight {
    pub(super) fn paint(self) -> Option<PaintCmd> {
        edge_cells::stroke(&self.points, self.color, self.width)
    }

    fn shape(self, transform_id: u32) -> SceneOp {
        let [from, to] = self.points;
        let ColorF { r, g, b, a } = self.color;
        let mut path = ScenePath::with_capacity(2);
        path.move_to(from.x, from.y).line_to(to.x, to.y);
        SceneOp::Shape(SceneShape {
            path,
            fill_color: None,
            stroke: Some(ScenePathStroke {
                color: [r * a, g * a, b * a, a],
                width: self.width,
                cap: SceneStrokeCap::Round,
                join: SceneStrokeJoin::Round,
                dash_pattern: Vec::new(),
                dash_offset: 0.0,
            }),
            transform_id,
            clip_rect: NO_CLIP,
            clip_corner_radii: SHARP_CLIP,
        })
    }
}

impl Canvas {
    pub(super) fn straight_links(
        &self,
        region: Box2D<f32>,
        shown: &ShownPages,
    ) -> Option<Vec<Straight>> {
        // On an unrotated Map the world cull already includes the whole
        // screen plus one unit. Every stroke below is at least that wide.
        if self.links_respond()
            || !self.camera.is_valid()
            || self.camera.yaw != 0.0
            || self.map_scene.has_projections()
            || self.map_focus_active()
            || !self.selected_links.is_empty()
            || !self.node_shapes.is_empty()
            || !self.projection_marks.is_empty()
            || !self.node_rule_marks.is_empty()
        {
            return None;
        }
        let arrows = ARROW_LENGTH * self.camera.zoom >= ARROW_FROM_PX;
        if arrows && !self.graph_grammar {
            return None;
        }
        let mut rows = Vec::new();
        let position = |key| self.places.get(key);
        for link in self.held_links().iter() {
            if link.from == link.to {
                return None;
            }
            let Some(points) = edge_cells::place_pair(link, &position, Some(region), None) else {
                continue;
            };
            if !shown.links_of(link.from)
                || !shown.links_of(link.to)
                || !points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            {
                continue;
            }
            let tone = self.link_tone(link.from, link.to);
            let mut color = edge_cells::stratum_color(&link.appearance);
            color.a *= tone;
            let width = if tone < 1.0 {
                1.0
            } else if arrows {
                return None;
            } else {
                edge_cells::link_width(link.appearance.strength)
            };
            rows.push(Straight {
                points,
                color,
                width,
            });
        }
        Some(rows)
    }
}

pub(super) fn compose(
    viewport: DeviceIntSize,
    layers: &[CompositeLayer<'_>],
    straight: Vec<Straight>,
) -> Result<Scene, paint_list_render::TranslationError> {
    let mut scene = composite_paint_layers(viewport, layers)?.scene;
    if !straight.is_empty() {
        // The root transform is identity. A single background rectangle
        // precedes the world transform and its first children, the links.
        debug_assert!(matches!(layers[0].commands, [PaintCmd::DrawRect(_)]));
        debug_assert!(matches!(
            layers[1].commands.first(),
            Some(PaintCmd::PushTransform(_))
        ));
        let mut tail = scene.ops.into_iter();
        let mut ops = Vec::with_capacity(tail.len() + straight.len());
        ops.push(tail.next().expect("Map background"));
        ops.extend(straight.into_iter().map(|row| row.shape(1)));
        ops.extend(tail);
        scene.ops = ops;
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{CameraView, build::hyperlink, frame_profile::Unprofiled};
    use kernel::graph::{Graph, fixtures::GraphFixtures};

    #[test]
    fn plain_map_matches_the_general_painter_in_order_and_at_crossings() {
        let mut graph = Graph::new();
        let keys = [(-90., 100.), (90., -100.), (110., 120.), (-110., -120.)]
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| graph.add_node(format!("mere://map/{i}"), PortablePoint::new(x, y)))
            .collect::<Vec<_>>();
        graph.assert_relation(keys[0], keys[1], hyperlink());
        graph.assert_relation(keys[2], keys[3], hyperlink());
        let mut canvas = Canvas::with_graph(graph);
        canvas.set_physics_paused(true);
        let places = [(-90., 100.), (90., -100.), (110., 120.), (-110., -120.)]
            .into_iter()
            .zip(&keys)
            .map(|((x, y), &key)| (key, PortablePoint::new(x, y)))
            .collect::<Vec<_>>();
        canvas.land_paused_positions(&places);
        canvas.cursor_moved(-1000., -1000.);

        for (grammar, zoom, selected, expected) in [
            (false, 0.2, false, 2),
            (true, 0.2, false, 2),
            (true, 0.2, true, 2),
            (true, 1., false, 2),
            (true, 1., true, 0), // prominent links need arrows
            (false, 1., false, 0),
        ] {
            canvas.set_graph_grammar(grammar);
            canvas.set_camera(CameraView {
                offset: (400., 300.),
                zoom,
            });
            if selected {
                canvas.select_only(keys[1]);
            } else {
                canvas.clear_selection();
            }
            canvas.frame(800, 600);
            let mut draw = |direct| {
                let scene = canvas
                    .frame_layers(
                        800,
                        600,
                        None,
                        &mut Unprofiled,
                        direct,
                        |viewport, layers, rows| {
                            assert_eq!(rows.len(), if direct { expected } else { 0 });
                            compose(viewport, layers, rows).unwrap()
                        },
                    )
                    .0;
                format!("{:?} {:?}", scene.transforms, scene.ops)
            };
            assert_eq!(draw(true), draw(false));
        }
    }
}
