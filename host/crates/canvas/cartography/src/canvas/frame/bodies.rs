use super::*;
use crate::canvas::node_billboard::NodeBillboard;
use crate::canvas::node_looks::{NodeLook, marks};

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenBody {
    pub instance: sceno::InstanceId,
    pub bounds: LayoutRect,
    pub at: PortablePoint,
    pub body: NodeBillboard,
    pub look: NodeLook,
    pub marks: u16,
    pub from_centre: f32,
}

impl ScreenBody {
    pub(crate) fn side_px(&self) -> f32 {
        self.body.local_side * self.body.zoom
    }

    pub(crate) fn has(&self, bits: u16) -> bool {
        self.marks & bits != 0
    }
}

impl Canvas {
    pub(super) fn screen_bodies(
        &mut self,
        (w, h): (u32, u32),
        visible: impl Fn(NodeKey) -> bool,
    ) -> Vec<ScreenBody> {
        let mut bodies = std::mem::take(&mut self.body_scratch);
        bodies.clear();
        let size = sceno::Size2::new(w as f32, h as f32);
        self.map_scene.present(
            size,
            self.camera.shared(),
            &self.looks,
            &self.places,
            self.graph_grammar,
            visible,
        );
        let view = self.map_scene.view();
        let Some(projector) = view.projector() else {
            return bodies;
        };
        let zoom = projector.zoom();
        let cursor = sceno::Vec2::new(self.cursor.0, self.cursor.1);
        let hovered = view.item_at(cursor);
        for item in view.items_in_view() {
            let key = self.map_scene.page(item.instance).expect("mounted page");
            let look = self.looks.look(key).expect("presented look");
            let mut marked = self
                .map_scene
                .item_marks(item.instance, self.looks.marks(key));
            let solid = self
                .map_scene
                .solid(item.instance)
                .expect("presented solid");
            let foot = item.foot(&projector);
            let centre = item.centre();
            let body = NodeBillboard {
                ground_anchor: Point2D::new(foot.x, foot.y),
                center: Point2D::new(centre.x, centre.y),
                local_side: solid.side,
                zoom,
                depth: item.key.depth as f32,
                silhouette: solid.shape,
                corner_radius: solid.corner_radius.clamp(0., (solid.side * 0.5).max(0.)),
            };
            if hovered == Some(item.instance) {
                marked |= marks::HOVERED;
            }
            bodies.push(ScreenBody {
                instance: item.instance,
                bounds: LayoutRect::from_origin_and_size(
                    LayoutPoint::new(item.bounds.origin.x, item.bounds.origin.y),
                    LayoutSize::new(item.bounds.size.w, item.bounds.size.h),
                ),
                at: PortablePoint::new(item.ground.x, item.ground.y),
                body,
                look: *look,
                marks: marked,
                from_centre: (centre.x - size.w * 0.5).powi(2) + (centre.y - size.h * 0.5).powi(2),
            });
        }
        if let Some(key) = hovered.and_then(|id| self.map_scene.page(id)) {
            self.looks.mark(key, marks::HOVERED);
        }
        bodies
    }

    pub(super) fn seat_bodies(&self, bodies: &mut [ScreenBody]) -> Vec<usize> {
        let seats = self
            .node_tier
            .assigner
            .capacity()
            .min(self.node_tier.max_dom);
        let roomy = bodies.len() <= seats;
        let rank = |body: &ScreenBody| {
            // Repeated items have different faces and sizes. A pooled DOM
            // element addressed by page cannot represent both.
            if self.map_scene.projected(body.instance)
                && (self.map_scene.primary(self.map_scene.page(body.instance)?)
                    != Some(body.instance)
                    || (body.bounds.width() - body.bounds.height()).abs() > 0.001)
            {
                return None;
            }
            if body.has(marks::FIRST) {
                Some(0)
            } else if body.has(marks::LABELLED) {
                Some(1)
            } else if !roomy && body.side_px() < self.node_tier.min_dom_side {
                None
            } else if body.has(marks::HELD) {
                Some(2)
            } else {
                Some(3)
            }
        };
        let mut wanted: Vec<(u8, f32, usize)> = bodies
            .iter()
            .enumerate()
            .filter_map(|(index, body)| Some((rank(body)?, body.from_centre, index)))
            .collect();
        nearest(&mut wanted, seats, |a, b| {
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(bodies[a.2].instance.cmp(&bodies[b.2].instance))
        });
        let chosen: Vec<usize> = wanted.iter().map(|(_, _, index)| *index).collect();
        for &index in &chosen {
            bodies[index].marks |= marks::SEATED;
        }
        chosen
    }
}

pub(super) fn nearest<T>(
    items: &mut Vec<T>,
    count: usize,
    order: impl Fn(&T, &T) -> std::cmp::Ordering,
) {
    if count == 0 {
        items.clear();
        return;
    }
    if items.len() > count {
        items.select_nth_unstable_by(count - 1, &order);
        items.truncate(count);
    }
    items.sort_unstable_by(order);
}
