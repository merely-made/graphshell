use std::collections::HashSet;

use euclid::default::Point2D;
use kernel::graph::NodeKey;
use seiche::Physics;

pub const SETTLE_SPEED_FLOOR: f32 = 1.0;

pub const HOME_FRAMES: u32 = 18;

#[derive(Clone, Debug, Default)]
pub(crate) struct AtRest {
    armed: bool,
    glide: Vec<(NodeKey, Point2D<f32>, Point2D<f32>)>,
    frame: u32,
    parked: HashSet<NodeKey>,
    stepping: bool,
}

impl AtRest {
    pub(super) fn retain_members(&mut self, keep: impl Fn(&NodeKey) -> bool) {
        self.glide.retain(|(key, _, _)| keep(key));
        self.parked.retain(keep);
    }

    pub(crate) fn budget_ended(&mut self, stepping: bool) -> bool {
        let ended = self.stepping && !stepping;
        self.stepping = stepping;
        ended
    }

    pub(crate) fn rested(&mut self, speed: f32) -> bool {
        if speed >= SETTLE_SPEED_FLOOR {
            self.armed = true;
            return false;
        }
        std::mem::take(&mut self.armed)
    }

    pub(crate) fn arm(&mut self) {
        self.armed = true;
    }

    pub(crate) fn held(&self) -> Vec<NodeKey> {
        let gliding = self.glide.iter().map(|(key, _, _)| *key);
        gliding.chain(self.parked.iter().copied()).collect()
    }

    pub(crate) fn parked_count(&self) -> usize {
        self.parked.len()
    }

    pub(crate) fn gliding(&self) -> bool {
        !self.glide.is_empty()
    }

    pub(crate) fn start(
        &mut self,
        physics: &mut Physics,
        glide: impl IntoIterator<Item = (NodeKey, Point2D<f32>, Point2D<f32>)>,
    ) {
        self.glide = glide
            .into_iter()
            .filter(|(key, at, home)| at != home && !self.parked.contains(key))
            .collect();
        self.frame = 0;
        if self.gliding() && !physics.is_settling() {
            physics.settle(HOME_FRAMES + 2);
        }
    }

    pub(crate) fn step(&mut self, physics: &mut Physics) {
        if !self.gliding() {
            return;
        }
        self.frame += 1;
        if self.frame > HOME_FRAMES {
            self.parked
                .extend(self.glide.drain(..).map(|(key, _, _)| key));
            return;
        }
        let t = self.frame as f32 / HOME_FRAMES as f32;
        let eased = t * t * (3.0 - 2.0 * t);
        for &(key, from, to) in &self.glide {
            physics.pin(key, from.lerp(to, eased));
        }
    }

    pub(crate) fn release(&mut self, physics: &mut Physics, keep: impl Fn(NodeKey) -> bool) {
        let gliding = self.glide.drain(..).map(|(key, _, _)| key);
        for key in gliding.chain(self.parked.drain()) {
            if !keep(key) {
                physics.unpin(key);
            }
        }
    }
}
