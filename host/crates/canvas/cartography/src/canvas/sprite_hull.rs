pub fn trace_sprite_hull(rgba: &[u8], w: u32, h: u32) -> Vec<(f32, f32)> {
    let (w, h) = (w as i32, h as i32);
    if w < 1 || h < 1 {
        return Vec::new();
    }
    let side = w.min(h);
    let (ox, oy) = ((w - side) / 2, (h - side) / 2);
    let step = (side / 64).max(1);
    const ALPHA_THRESHOLD: u8 = 24;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut sy = 0;
    while sy < side {
        let mut sx = 0;
        while sx < side {
            let idx = (((oy + sy) * w + (ox + sx)) * 4 + 3) as usize;
            if rgba.get(idx).copied().unwrap_or(0) > ALPHA_THRESHOLD {
                pts.push((sx as f32 / side as f32 - 0.5, sy as f32 / side as f32 - 0.5));
            }
            sx += step;
        }
        sy += step;
    }
    simplify_hull(convex_hull(&pts), HULL_SIMPLIFY_TOL)
}

const HULL_SIMPLIFY_TOL: f32 = 0.02;

fn simplify_hull(mut hull: Vec<(f32, f32)>, tol: f32) -> Vec<(f32, f32)> {
    while hull.len() > 4 {
        let n = hull.len();
        let mut min_dev = f32::INFINITY;
        let mut min_i = 0;
        for i in 0..n {
            let dev = perp_distance(hull[i], hull[(i + n - 1) % n], hull[(i + 1) % n]);
            if dev < min_dev {
                min_dev = dev;
                min_i = i;
            }
        }
        if min_dev > tol {
            break;
        }
        hull.remove(min_i);
    }
    hull
}

fn perp_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt();
    }
    ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len
}

fn convex_hull(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut hull: Vec<(f32, f32)> = Vec::with_capacity(pts.len() + 1);
    for &p in &pts {
        while hull.len() >= 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
            hull.pop();
        }
        hull.push(p);
    }
    let lower_len = hull.len() + 1;
    for &p in pts.iter().rev().skip(1) {
        while hull.len() >= lower_len && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
        {
            hull.pop();
        }
        hull.push(p);
    }
    hull.pop();
    hull
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_square_traces_to_four_corners() {
        let (w, h) = (64u32, 64u32);
        let rgba = vec![255u8; (w * h * 4) as usize];
        let hull = trace_sprite_hull(&rgba, w, h);
        assert!(
            hull.len() >= 3 && hull.len() <= 6,
            "a square is a few points: {hull:?}"
        );
        let max_x = hull.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let min_x = hull.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(min_x <= -0.4 && max_x >= 0.4, "spans the face: {hull:?}");
    }

    #[test]
    fn transparent_image_yields_no_hull() {
        let rgba = vec![0u8; 64 * 64 * 4];
        assert!(trace_sprite_hull(&rgba, 64, 64).len() < 3);
    }

    #[test]
    fn simplify_decimates_curves_but_keeps_corners() {
        let square = vec![(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
        assert_eq!(simplify_hull(square.clone(), 0.02), square);
        let circle: Vec<(f32, f32)> = (0..64)
            .map(|i| {
                let a = i as f32 / 64.0 * std::f32::consts::TAU;
                (0.5 * a.cos(), 0.5 * a.sin())
            })
            .collect();
        let simplified = simplify_hull(convex_hull(&circle), 0.02);
        assert!(
            simplified.len() < 16,
            "a circle decimates: {}",
            simplified.len()
        );
        assert!(simplified.len() >= 4);
    }
}
