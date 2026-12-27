//! A body that overlaps any earlier paint must stay in the foreground.
//! Bin by screen region to avoid comparing every face with every other.
//! Bins are only a broad phase. The old rectangle test still decides.
use paint_list_api::LayoutRect;
use std::ops::RangeInclusive;

const SIDE: usize = 32;
type Span = RangeInclusive<usize>;

pub(super) struct Fronts {
    bins: Vec<Vec<LayoutRect>>,
    large: Vec<LayoutRect>,
    scale: (f32, f32),
}

impl Fronts {
    pub(super) fn new(width: u32, height: u32) -> Self {
        Self {
            bins: Vec::new(),
            large: Vec::new(),
            scale: (
                SIDE as f32 / width.max(1) as f32,
                SIDE as f32 / height.max(1) as f32,
            ),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.bins.is_empty() && self.large.is_empty()
    }

    fn spans(&self, rect: LayoutRect) -> (Span, Span) {
        // Clamp, rather than clip, for paint extending off the viewport.
        let bin = |v: f32| (v as usize).min(SIDE - 1);
        let x = |v| bin(v * self.scale.0);
        let y = |v| bin(v * self.scale.1);
        (x(rect.min.x)..=x(rect.max.x), y(rect.min.y)..=y(rect.max.y))
    }

    pub(super) fn push(&mut self, rect: LayoutRect) {
        let (xs, ys) = self.spans(rect);
        if xs.clone().count() * ys.clone().count() > 16 {
            self.large.push(rect);
            return;
        }
        if self.bins.is_empty() {
            self.bins.resize_with(SIDE * SIDE, Vec::new);
        }
        for y in ys {
            for x in xs.clone() {
                self.bins[y * SIDE + x].push(rect);
            }
        }
    }

    pub(super) fn intersects(&self, rect: LayoutRect) -> bool {
        let hits = |bin: &[LayoutRect]| bin.iter().rev().any(|held| held.intersects(&rect));
        if hits(&self.large) {
            return true;
        }
        if self.bins.is_empty() {
            return false;
        }
        let (xs, mut ys) = self.spans(rect);
        ys.any(|y| xs.clone().any(|x| hits(&self.bins[y * SIDE + x])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paint_list_api::LayoutPoint;

    #[test]
    fn bins_match_every_earlier_face_including_offscreen_and_wide_ink() {
        let mut fronts = Fronts::new(1280, 800);
        let mut all = Vec::<LayoutRect>::new();
        for i in 0..1_000 {
            let x = ((i * 97) % 1600) as f32 - 160.0;
            let y = ((i * 47) % 900) as f32 - 50.0;
            let w = if i % 37 == 0 { 760.0 } else { 13.0 };
            let rect = LayoutRect::new(LayoutPoint::new(x, y), LayoutPoint::new(x + w, y + 12.0));
            assert_eq!(
                fronts.intersects(rect),
                all.iter().any(|r| r.intersects(&rect))
            );
            all.push(rect);
            fronts.push(rect);
        }
    }
}
