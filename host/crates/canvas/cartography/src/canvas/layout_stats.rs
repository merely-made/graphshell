use std::collections::{HashMap, VecDeque};

use euclid::default::{Point2D, Vector2D};
use kernel::graph::NodeKey;

use super::physics_catalog::LayoutStats;
use super::{Canvas, NODE_HALF, area_share};

impl Canvas {
    pub fn layout_stats(&self) -> LayoutStats {
        let placed: Vec<(NodeKey, Point2D<f32>)> = self.view.positions().collect();
        if placed.is_empty() {
            return self.layout_stats_without_stretch();
        }
        let masses: HashMap<NodeKey, f32> = self
            .law_inputs_now()
            .masses(self.physics_mass_source)
            .into_iter()
            .collect();
        let points: Vec<(f32, f32)> = placed.iter().map(|(_, at)| (at.x, at.y)).collect();
        let weights: Vec<f32> = placed
            .iter()
            .map(|(page, _)| masses.get(page).copied().unwrap_or(1.0))
            .collect();
        let (mass_area_rank, density_cv) = area_share::mass_area_stats(&points, &weights);
        LayoutStats {
            stretch: stretch(&placed, &self.controller_edges()),
            mass_area_rank,
            density_cv,
            ..self.layout_stats_without_stretch()
        }
    }

    pub fn layout_stats_without_stretch(&self) -> LayoutStats {
        let points: Vec<Point2D<f32>> = self.view.positions().map(|(_, at)| at).collect();
        let count = points.len().max(1) as f32;
        let middle = points
            .iter()
            .fold(Vector2D::zero(), |sum, at| sum + at.to_vector())
            / count;
        let spread = points
            .iter()
            .map(|at| (at.to_vector() - middle).square_length())
            .sum::<f32>()
            / count;
        LayoutStats {
            energy: self.physics_energy(),
            spread: spread.sqrt(),
            overlaps: closer_than(&points, 2.0 * NODE_HALF),
            ..LayoutStats::default()
        }
    }
}

fn closer_than(points: &[Point2D<f32>], reach: f32) -> usize {
    let side = reach / std::f32::consts::SQRT_2;
    let mut cells: HashMap<(i64, i64), Vec<Point2D<f32>>> = HashMap::new();
    for &at in points.iter().filter(|at| at.is_finite()) {
        let cell = ((at.x / side).floor() as i64, (at.y / side).floor() as i64);
        cells.entry(cell).or_default().push(at);
    }
    let ahead: Vec<(i64, i64)> = (0..=2)
        .flat_map(|dx| (-2..=2).map(move |dy| (dx, dy)))
        .filter(|&(dx, dy)| dx > 0 || dy > 0)
        .collect();
    cells
        .iter()
        .map(|(&(x, y), held)| {
            let across = ahead
                .iter()
                .filter_map(|(dx, dy)| cells.get(&(x + dx, y + dy)))
                .flatten();
            held.len() * (held.len() - 1) / 2
                + across
                    .map(|b| held.iter().filter(|a| (*b - **a).length() < reach).count())
                    .sum::<usize>()
        })
        .sum()
}

fn stretch(placed: &[(NodeKey, Point2D<f32>)], links: &[(NodeKey, NodeKey)]) -> f32 {
    let slots: HashMap<NodeKey, usize> = placed
        .iter()
        .enumerate()
        .map(|(slot, (page, _))| (*page, slot))
        .collect();
    let far = |a: usize, b: usize| (placed[a].1 - placed[b].1).length();
    let mut beside = vec![Vec::new(); placed.len()];
    let (mut total, mut count) = (0.0, 0);
    for (a, b) in links {
        let (Some(&a), Some(&b)) = (slots.get(a), slots.get(b)) else {
            continue;
        };
        total += far(a, b);
        count += 1;
        beside[a].push(b);
        beside[b].push(a);
    }
    if total <= 0.0 {
        return 0.0;
    }
    let mut hops = vec![u32::MAX; placed.len()];
    let mut widest = (0, 0, 0);
    for start in 0..placed.len() {
        if hops[start] != u32::MAX {
            continue;
        }
        let (rim, reached) = sweep(start, &beside, &mut hops);
        for slot in reached {
            hops[slot] = u32::MAX;
        }
        let (opposite, _) = sweep(rim, &beside, &mut hops);
        if hops[opposite] > widest.0 {
            widest = (hops[opposite], rim, opposite);
        }
    }
    far(widest.1, widest.2) * count as f32 / total
}

fn sweep(start: usize, beside: &[Vec<usize>], hops: &mut [u32]) -> (usize, Vec<usize>) {
    hops[start] = 0;
    let (mut waiting, mut reached) = (VecDeque::from([start]), Vec::new());
    while let Some(slot) = waiting.pop_front() {
        reached.push(slot);
        for &next in &beside[slot] {
            if hops[next] == u32::MAX {
                hops[next] = hops[slot] + 1;
                waiting.push_back(next);
            }
        }
    }
    (reached.last().copied().unwrap_or(start), reached)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_counts_the_same_overlaps_as_comparing_every_pair() {
        let points: Vec<Point2D<f32>> = (0..600)
            .map(|n: i32| {
                let spread = if n % 3 == 0 { 40.0 } else { 900.0 };
                let turn = n as f32 * 2.399_963;
                let out = spread * ((n * 7919 % 601) as f32 / 601.0);
                Point2D::new(out * turn.cos(), out * turn.sin())
            })
            .chain([Point2D::new(3.0, 3.0); 5])
            .chain([Point2D::new(f32::NAN, 0.0)])
            .collect();
        for reach in [1.0, 36.0, 150.0] {
            let every = points
                .iter()
                .enumerate()
                .flat_map(|(n, a)| points[n + 1..].iter().map(move |b| (*b - *a).length()))
                .filter(|far| *far < reach)
                .count();
            assert_eq!(closer_than(&points, reach), every, "reach {reach}");
        }
        assert_eq!(closer_than(&[], 36.0), 0);
        assert_eq!(closer_than(&vec![Point2D::zero(); 100_000], 36.0), 4_999_950_000);
    }
}
