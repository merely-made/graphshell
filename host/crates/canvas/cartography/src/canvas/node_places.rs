use euclid::default::Point2D;
use kernel::graph::NodeKey;
use seiche::LayoutView;

use super::tracked::Tracked;

const NOWHERE: Point2D<f32> = Point2D::new(f32::NAN, f32::NAN);

#[derive(Default)]
pub(crate) struct Places {
    at: Vec<Point2D<f32>>,
    held: usize,
    read: Option<u64>,
    revision: u64,
}

impl Places {
    pub(crate) fn get(&self, key: NodeKey) -> Option<Point2D<f32>> {
        self.at
            .get(key.index())
            .copied()
            .filter(|point| !point.x.is_nan())
    }

    pub(crate) fn rows(&self) -> &[Point2D<f32>] {
        &self.at
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn forget(&mut self) {
        self.at.clear();
        self.held = 0;
        self.read = None;
    }

    pub(crate) fn forget_row(&mut self, row: usize) {
        self.read = None;
        if let Some(slot) = self.at.get_mut(row)
            && !slot.x.is_nan()
        {
            *slot = NOWHERE;
            self.held -= 1;
        }
    }

    pub(crate) fn refresh(
        &mut self,
        rows: usize,
        view: &Tracked<LayoutView>,
    ) -> Option<Vec<u32>> {
        let mut arrived = Vec::new();
        if self.at.len() == rows && self.read == Some(view.edits()) {
            return Some(arrived);
        }
        self.read = Some(view.edits());
        let mut moved = self.at.len() != rows;
        self.at.resize(rows, NOWHERE);
        let (held, changed) = self.take(view, &mut arrived);
        moved |= changed;
        let lost = held < self.held;
        if lost {
            self.at.fill(NOWHERE);
            self.take(view, &mut arrived);
            moved = true;
        }
        self.held = held;
        self.revision += u64::from(moved);
        (!lost).then_some(arrived)
    }

    fn take(&mut self, view: &LayoutView, arrived: &mut Vec<u32>) -> (usize, bool) {
        let (mut held, mut changed) = (0, false);
        for (key, point) in view.positions() {
            let Some(slot) = self.at.get_mut(key.index()) else {
                continue;
            };
            held += 1;
            if (slot.x.to_bits(), slot.y.to_bits()) != (point.x.to_bits(), point.y.to_bits()) {
                if slot.x.is_nan() {
                    arrived.push(key.index() as u32);
                }
                *slot = point;
                changed = true;
            }
        }
        (held, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::graph::Graph;
    use kernel::graph::fixtures::GraphFixtures;

    #[test]
    fn the_revision_follows_moves_and_a_lost_position_is_forgotten() {
        let mut graph = Graph::new();
        let keys: Vec<_> = (0..3)
            .map(|i| graph.add_node(format!("https://{i}.test/"), Point2D::zero()))
            .collect();
        let mut view = Tracked::from(LayoutView::new());
        for (index, key) in keys.iter().enumerate() {
            view.set_position(*key, Point2D::new(index as f32, 0.0));
        }
        let mut places = Places::default();
        assert_eq!(places.refresh(3, &view).unwrap().len(), 3);
        let first = places.revision();
        assert_eq!(places.get(keys[2]), Some(Point2D::new(2.0, 0.0)));
        assert_eq!(places.refresh(3, &view), Some(vec![]));
        assert_eq!(places.revision(), first);
        view.set_position(keys[1], Point2D::new(9.0, 9.0));
        assert_eq!(places.refresh(3, &view), Some(vec![]));
        assert_eq!(places.revision(), first + 1);
        assert_eq!(places.get(keys[1]), Some(Point2D::new(9.0, 9.0)));

        let mut fewer = Tracked::from(LayoutView::new());
        fewer.set_position(keys[0], Point2D::new(0.0, 0.0));
        fewer.set_position(keys[1], Point2D::new(9.0, 9.0));
        assert_eq!(places.refresh(3, &fewer), None);
        assert_eq!(places.get(keys[2]), None);
        assert_eq!(places.get(keys[0]), Some(Point2D::zero()));
        assert_eq!(places.revision(), first + 2);

        places.forget_row(0);
        assert_eq!(places.refresh(4, &fewer), Some(vec![0]));
    }
}
