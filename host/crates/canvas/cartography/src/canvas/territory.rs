use std::collections::BTreeMap;

use kernel::geometry::PortablePoint;
use paint_list_api::{ColorF, CommonPlacement, LayoutPoint, LayoutRect, PaintCmd, RectItem};

use super::Canvas;

const COLUMNS: usize = 48;
pub const TIER_ALPHA: [f32; 3] = [0.06, 0.11, 0.17];
pub const MAX_TERRITORY_NODES: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerritoryRun {
    pub min: PortablePoint,
    pub max: PortablePoint,
    pub domain: usize,
    pub tier: u8,
}

pub fn territory(sites: &[(PortablePoint, usize)], margin: f32, unit: f32) -> Vec<TerritoryRun> {
    let Some(first) = sites.first() else {
        return Vec::new();
    };
    let (mut x0, mut y0, mut x1, mut y1) = (first.0.x, first.0.y, first.0.x, first.0.y);
    for (p, _) in sites {
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    let (x0, y0, x1, y1) = (x0 - margin, y0 - margin, x1 + margin, y1 + margin);
    territory_in_rect(sites, [x0, y0, x1, y1], unit, |x, y| (x, y))
}

fn territory_in_rect(
    sites: &[(PortablePoint, usize)],
    [x0, y0, x1, y1]: [f32; 4],
    unit: f32,
    to_world: impl Fn(f32, f32) -> (f32, f32),
) -> Vec<TerritoryRun> {
    let (width, height) = (x1 - x0, y1 - y0);
    if sites.is_empty()
        || !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
    {
        return Vec::new();
    }
    let cell = width.max(height) / COLUMNS as f32;
    let columns = (width / cell).ceil().clamp(1.0, COLUMNS as f32) as usize;
    let rows = (height / cell).ceil().clamp(1.0, COLUMNS as f32) as usize;
    let unit = unit.max(f32::EPSILON);
    let mut sites = sites.to_vec();
    sites.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut runs: Vec<TerritoryRun> = Vec::new();
    for row in 0..rows {
        let bottom = if row + 1 == rows {
            y1
        } else {
            (y0 + (row + 1) as f32 * cell).min(y1)
        };
        let top = y0 + row as f32 * cell;
        let y = (top + bottom) * 0.5;
        let mut open: Option<TerritoryRun> = None;
        for column in 0..columns {
            let left = x0 + column as f32 * cell;
            let right = if column + 1 == columns {
                x1
            } else {
                (x0 + (column + 1) as f32 * cell).min(x1)
            };
            let (x, y) = to_world((left + right) * 0.5, y);
            let claim = claim_at(&sites, x, y, unit);
            let lo = PortablePoint::new(left, top);
            let hi = PortablePoint::new(right, bottom);
            match (&mut open, claim) {
                (Some(run), (domain, tier)) if run.domain == domain && run.tier == tier => {
                    run.max = hi;
                },
                (_, (domain, tier)) => {
                    runs.extend(open.take());
                    open = Some(TerritoryRun {
                        min: lo,
                        max: hi,
                        domain,
                        tier,
                    });
                },
            }
        }
        runs.extend(open);
    }
    runs
}

/// `sites` must be sorted by x: the search runs outward from `x` and stops
/// once the horizontal gap alone exceeds the runner-up's distance.
fn claim_at(sites: &[(PortablePoint, usize)], x: f32, y: f32, unit: f32) -> (usize, u8) {
    let (mut first, mut d1, mut d2) = (0, f32::INFINITY, f32::INFINITY);
    let mut offer = |(p, domain): &(PortablePoint, usize)| {
        let across = (p.x - x).powi(2);
        if across > d2 {
            return false;
        }
        let (d, domain) = (across + (p.y - y).powi(2), *domain);
        if d1.is_finite() && domain == first {
            d1 = d1.min(d);
        } else if d < d1 || (d == d1 && domain < first) {
            (d2, d1, first) = (d1, d, domain);
        } else if d < d2 {
            d2 = d;
        }
        true
    };
    let (left, right) = sites.split_at(sites.partition_point(|(p, _)| p.x < x));
    let (mut left, mut right) = (left.iter().rev(), right.iter());
    let (mut go_left, mut go_right) = (true, true);
    while go_left || go_right {
        go_left = go_left && left.next().is_some_and(&mut offer);
        go_right = go_right && right.next().is_some_and(&mut offer);
    }
    let tier = if d2.is_infinite() {
        3
    } else {
        match (d2.sqrt() - d1.sqrt()) / unit {
            m if m < 1.0 => 1,
            m if m < 2.0 => 2,
            _ => 3,
        }
    };
    (first, tier)
}

impl Canvas {
    pub fn set_territory_field(&mut self, on: bool) {
        self.territory_field = on;
    }

    pub fn territory_field(&self) -> bool {
        self.territory_field
    }

    pub(crate) fn territory_runs(&mut self) -> Vec<TerritoryRun> {
        if !self.territory_field || self.graph.nodes().count() > MAX_TERRITORY_NODES {
            return Vec::new();
        }
        let sites = self.channels.sites(&self.graph).clone();
        let mut names: Vec<&String> = sites.values().collect();
        names.sort();
        names.dedup();
        let index: BTreeMap<&String, usize> =
            names.into_iter().enumerate().map(|(i, n)| (n, i)).collect();
        let placed: Vec<(PortablePoint, usize)> = self
            .view
            .positions()
            .filter(|(key, _)| self.node_visible_in_canvas(*key))
            .filter_map(|(key, at)| {
                let site = sites.get(&key)?;
                Some((PortablePoint::new(at.x, at.y), index[site]))
            })
            .collect();
        let body = seiche::NODE_BODY_RADIUS;
        territory_in_rect(
            &placed,
            [0.0, 0.0, self.view_w as f32, self.view_h as f32],
            body * 2.0,
            |x, y| {
                let world = self.screen_to_world((x, y));
                (world.x, world.y)
            },
        )
    }

    pub(crate) fn territory_commands(&mut self) -> Vec<PaintCmd> {
        self.territory_runs()
            .into_iter()
            .map(|run| {
                let (r, g, b) = self.category_rgb(run.domain);
                PaintCmd::DrawRect(RectItem {
                    placement: CommonPlacement::new(LayoutRect::new(
                        LayoutPoint::new(run.min.x, run.min.y),
                        LayoutPoint::new(run.max.x, run.max.y),
                    )),
                    color: ColorF::new(r, g, b, TIER_ALPHA[run.tier as usize - 1]),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_sampling_covers_all_edges_and_stays_bounded_at_extreme_aspects() {
        let sites = [
            (PortablePoint::new(-2000.0, 0.0), 0),
            (PortablePoint::new(2000.0, 0.0), 1),
        ];
        for (width, height) in [(1200.0, 300.0), (90.0, 900.0), (1.0, 10000.0)] {
            let runs = territory_in_rect(&sites, [0.0, 0.0, width, height], 20.0, |x, y| (x, y));
            assert!(runs.len() <= COLUMNS * COLUMNS);
            let area: f64 = runs
                .iter()
                .map(|r| f64::from(r.max.x - r.min.x) * f64::from(r.max.y - r.min.y))
                .sum();
            assert!((area - f64::from(width) * f64::from(height)).abs() < 0.1);
            assert!(runs.iter().all(|r| r.min.x >= 0.0
                && r.min.y >= 0.0
                && r.max.x <= width
                && r.max.y <= height));
            assert!(runs.iter().any(|r| r.max.x == width && r.max.y == height));
        }
    }

    #[test]
    fn viewport_sampling_measures_claims_through_the_inverse_camera() {
        let sites = [
            (PortablePoint::new(-100.0, 0.0), 0),
            (PortablePoint::new(100.0, 0.0), 1),
        ];
        let runs = territory_in_rect(&sites, [0.0, 0.0, 800.0, 600.0], 20.0, |x, y| {
            (x - 600.0, y - 300.0)
        });
        for (x, domain) in [(100.0, 0), (550.0, 0), (700.0, 1)] {
            let run = runs
                .iter()
                .find(|r| r.min.x <= x && x < r.max.x && r.min.y <= 300.0 && 300.0 < r.max.y)
                .unwrap();
            assert_eq!(run.domain, domain);
        }
        assert!(territory_in_rect(&sites, [0.0; 4], 20.0, |x, y| (x, y)).is_empty());
    }

    #[test]
    fn each_domain_claims_its_side_most_clearly_far_from_the_border() {
        let sites = [
            (PortablePoint::new(-100.0, 0.0), 0),
            (PortablePoint::new(-80.0, 20.0), 0),
            (PortablePoint::new(100.0, 0.0), 1),
        ];
        let runs = territory(&sites, 60.0, 20.0);
        let at = |x: f32, y: f32| {
            runs.iter()
                .find(|r| r.min.x <= x && x <= r.max.x && r.min.y <= y && y <= r.max.y)
                .map(|r| (r.domain, r.tier))
                .unwrap()
        };
        assert_eq!(at(-140.0, 0.0), (0, 3), "deep in domain 0");
        assert_eq!(at(140.0, 0.0), (1, 3), "deep in domain 1");
        let (_, border) = at(10.0, 0.0);
        assert_eq!(border, 1, "contested near the bisector");
    }

    #[test]
    fn the_outward_search_finds_the_same_claims_as_measuring_every_site() {
        let mut seed = 7u32;
        let mut next = |span: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 8) % span
        };
        for (count, domains) in [(1, 1), (2, 2), (40, 3), (300, 50), (300, 1)] {
            let mut sites: Vec<_> = (0..count)
                .map(|_| {
                    let at = PortablePoint::new(next(60) as f32 * 10.0, next(40) as f32 * 10.0);
                    (at, next(domains) as usize)
                })
                .collect();
            sites.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            for _ in 0..400 {
                let (x, y) = (next(140) as f32 * 5.0 - 50.0, next(100) as f32 * 5.0 - 50.0);
                let mut best = vec![f32::INFINITY; domains as usize];
                for (p, domain) in &sites {
                    best[*domain] = best[*domain].min((p.x - x).powi(2) + (p.y - y).powi(2));
                }
                let mut order: Vec<_> = best.into_iter().zip(0usize..).collect();
                order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let margin = order.get(1).map_or(f32::INFINITY, |second| second.0.sqrt())
                    - order[0].0.sqrt();
                let tier = match margin / 20.0 {
                    m if m < 1.0 => 1,
                    m if m < 2.0 => 2,
                    _ => 3,
                };
                assert_eq!(claim_at(&sites, x, y, 20.0), (order[0].1, tier), "{x} {y}");
            }
        }
    }

    #[test]
    fn runs_merge_along_rows_and_one_domain_holds_everything_clearly() {
        let sites = [
            (PortablePoint::new(0.0, 0.0), 4),
            (PortablePoint::new(50.0, 10.0), 4),
        ];
        let runs = territory(&sites, 30.0, 10.0);
        assert!(runs.iter().all(|r| r.domain == 4 && r.tier == 3));
        let rows = runs.len();
        assert!(rows < COLUMNS, "one run per row, {rows} runs");
        assert!(territory(&[], 10.0, 10.0).is_empty());
    }
}
