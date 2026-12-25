use super::*;
use crate::canvas::node_billboard::{NodeBillboard, Projector};
use crate::canvas::node_looks::{NodeLook, marks};

const RING_REACH: f32 = 16.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScreenBody {
    pub key: NodeKey,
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
        let Some(projector) = Projector::new(self.camera) else {
            return bodies;
        };
        let zoom = projector.zoom();
        let reach = RING_REACH * zoom;
        let (right, bottom) = (w as f32 + reach, h as f32 + reach);
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let cursor = Point2D::new(self.cursor.0, self.cursor.1);
        let mut hovered: Option<usize> = None;
        for (index, (look, pos)) in self
            .looks
            .rows()
            .iter()
            .zip(self.places.rows())
            .enumerate()
        {
            let Some(look) = look else {
                continue;
            };
            let key = NodeKey::new(index);
            let (x, y) = projector.to_screen(pos.x, pos.y);
            let half = look.side * 0.5 * zoom;
            let on_screen = x + half >= -reach
                && x - half <= right
                && y + half >= -reach
                && y - look.height * zoom - half <= bottom;
            if !on_screen || !visible(key) {
                continue;
            }
            let marked = self.looks.marks_at(index);
            let at = PortablePoint::new(pos.x, pos.y);
            let solid = look.solid(self.graph_grammar, marks::attention(marked));
            let Some(body) = projector.place(at, solid) else {
                continue;
            };
            if body.contains_screen(cursor)
                && hovered.is_none_or(|top: usize| {
                    let top: &ScreenBody = &bodies[top];
                    (body.depth, key) > (top.body.depth, top.key)
                })
            {
                hovered = Some(bodies.len());
            }
            bodies.push(ScreenBody {
                key,
                at,
                body,
                look: *look,
                marks: marked,
                from_centre: (body.center.x - cx).powi(2) + (body.center.y - cy).powi(2),
            });
        }
        if let Some(top) = hovered {
            bodies[top].marks |= marks::HOVERED;
            self.looks.mark(bodies[top].key, marks::HOVERED);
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
                .then(bodies[a.2].key.cmp(&bodies[b.2].key))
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
