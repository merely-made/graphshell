use super::{
    Canvas, CanvasFrameProfile, ElapsedStepConfig, ElapsedStepReport, PaceStats, Speed, StepBudget,
};
use netrender::Scene;
use std::time::Duration;

pub(super) struct FrameElapsed {
    pub(super) physics: Duration,
    pub(super) presentation: Duration,
    pub(super) config: ElapsedStepConfig,
}

impl Canvas {
    pub fn reset_frame_time(&mut self) {
        self.frame_timestamp = None;
        self.elapsed_step = None;
        self.physics.uncounted().reset_elapsed();
    }

    pub fn elapsed_step_report(&self) -> Option<ElapsedStepReport> {
        self.elapsed_step
    }

    pub fn set_physics_speed(&mut self, speed: Speed) {
        self.physics.set_speed(speed);
    }

    pub fn physics_speed(&self) -> Speed {
        self.physics.speed()
    }

    pub fn set_physics_step_budget(&mut self, budget: Option<StepBudget>) {
        self.physics.set_step_budget(budget);
    }

    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    pub fn set_physics_display_rate(&mut self, millihertz: Option<u32>) {
        self.physics
            .set_step_budget(Some(StepBudget::for_display(millihertz)));
    }

    pub fn physics_step_budget(&self) -> Option<StepBudget> {
        self.physics.step_budget()
    }

    pub fn physics_pace(&self) -> PaceStats {
        self.physics.pace()
    }

    fn elapsed_since(&mut self, timestamp: Duration, config: ElapsedStepConfig) -> FrameElapsed {
        let previous = self.frame_timestamp.unwrap_or(timestamp);
        let presentation = timestamp.saturating_sub(previous);
        let physics = if self.elapsed_step.is_some_and(|report| !report.settling) {
            self.physics.uncounted().reset_elapsed();
            Duration::ZERO
        } else {
            presentation
        };
        self.frame_timestamp = Some(previous.max(timestamp));
        FrameElapsed {
            physics,
            presentation,
            config,
        }
    }

    pub fn frame_at(
        &mut self,
        w: u32,
        h: u32,
        timestamp: Duration,
        config: ElapsedStepConfig,
    ) -> (Scene, bool) {
        let elapsed = self.elapsed_since(timestamp, config);
        self.frame_observed(w, h, Some(elapsed), &mut super::frame_profile::Unprofiled)
    }

    pub fn frame_profiled_at(
        &mut self,
        w: u32,
        h: u32,
        timestamp: Duration,
        config: ElapsedStepConfig,
        now_ms: impl FnMut() -> f64,
    ) -> (Scene, bool, CanvasFrameProfile) {
        let elapsed = self.elapsed_since(timestamp, config);
        let mut observer = super::frame_profile::Profiled::new(now_ms);
        let (scene, moving) = self.frame_observed(w, h, Some(elapsed), &mut observer);
        (scene, moving, observer.profile)
    }
}
