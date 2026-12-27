use paint_list_api::{ColorF, PaintCmd};

mod game_of_life;
mod nbody;
mod particle_life;
mod sand;

pub use game_of_life::GameOfLife;
pub use nbody::NBody;
pub use particle_life::ParticleLife;
pub use sand::SandFall;

pub type Tincture = ColorF;

pub trait AmbientSim: Send {
    fn advance(&mut self, dt: f32);
    fn paint(&self, w: f32, h: f32, tincture: Tincture) -> Vec<PaintCmd>;
    fn default_tincture(&self) -> Tincture;
}

fn rgb_to_hue(c: ColorF) -> f32 {
    let (r, g, b) = (c.r, c.g, c.b);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d <= 1e-6 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0).rem_euclid(1.0)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32, a: f32) -> ColorF {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ColorF::new(r, g, b, a)
}

fn unit(state: &mut u32) -> f32 {
    xorshift(state) as f32 / u32::MAX as f32
}

fn xorshift(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_the_hue() {
        let green = hsv_to_rgb(1.0 / 3.0, 0.8, 0.9, 1.0);
        assert!(
            (rgb_to_hue(green) - 1.0 / 3.0).abs() < 0.02,
            "hue round-trips"
        );
    }
}
