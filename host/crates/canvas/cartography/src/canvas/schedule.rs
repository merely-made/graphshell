use super::composition::PhysicsComposition;
use super::physics_catalog::{PhysicsLaw, PhysicsOverlay};
use super::*;
use seiche::Role;

pub const CAPTURED_ARRANGEMENT: &str = "captured";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageStop {
    Rest,
    Frames(u32),
    LawDone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhysicsStage {
    pub law: PhysicsLaw,
    pub overlays: Vec<PhysicsOverlay>,
    pub composition: Option<PhysicsComposition>,
    pub stop: StageStop,
    pub capture: Option<Role>,
}

impl PhysicsStage {
    pub fn law(law: PhysicsLaw, stop: StageStop) -> Self {
        Self {
            law,
            overlays: Vec::new(),
            composition: None,
            stop,
            capture: None,
        }
    }

    pub fn capturing(mut self, role: Role) -> Self {
        self.capture = Some(role);
        self
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ScheduleRun {
    stages: Vec<PhysicsStage>,
    stage: usize,
    frames: u32,
    settles_at_start: u64,
    wanted: bool,
    ever_wanted: bool,
}

impl Canvas {
    pub(crate) fn run_physics_schedule(&mut self, stages: Vec<PhysicsStage>) {
        if stages.is_empty() {
            self.schedule = None;
            self.dynamics.schedule = None;
            return;
        }
        self.dynamics.schedule = Some(stages.clone());
        self.schedule = Some(ScheduleRun {
            stages,
            stage: 0,
            frames: 0,
            settles_at_start: self.settle_count(),
            wanted: false,
            ever_wanted: false,
        });
        self.enter_stage(0);
        self.set_physics_paused(false);
    }

    pub fn physics_schedule_stage(&self) -> Option<usize> {
        self.schedule.as_ref().map(|run| run.stage)
    }

    pub fn captured_positions(&self) -> Option<&[(NodeKey, PortablePoint)]> {
        (self.active_strategy.as_deref() == Some(CAPTURED_ARRANGEMENT))
            .then_some(self.strategy_positions.as_deref())
            .flatten()
    }

    fn enter_stage(&mut self, index: usize) {
        let Some(stage) = self
            .schedule
            .as_ref()
            .and_then(|run| run.stages.get(index))
            .cloned()
        else {
            return;
        };
        self.physics_law = stage.law;
        self.physics_overlays = stage.overlays;
        self.physics_composition = stage.composition;
        self.rebuild_law_forces();
        self.settle_physics(u32::MAX);
    }

    pub(crate) fn advance_schedule(&mut self) {
        let settles = self.settle_count();
        let wanted = self.physics.tick_demand().0;
        let Some(run) = self.schedule.as_mut() else {
            return;
        };
        if self.physics_paused {
            return;
        }
        run.frames += 1;
        let stage = &run.stages[run.stage];
        let rested = settles > run.settles_at_start;
        let done = match stage.stop {
            StageStop::Rest => rested,
            StageStop::Frames(n) => run.frames >= n,
            StageStop::LawDone => (run.wanted && !wanted) || (!run.ever_wanted && rested),
        };
        run.wanted = wanted;
        run.ever_wanted |= wanted;
        if !done {
            return;
        }
        let capture = stage.capture;
        let next = run.stage + 1;
        if let Some(role) = capture {
            self.capture_layout(role);
        }
        let Some(run) = self.schedule.as_mut() else {
            return;
        };
        if next >= run.stages.len() {
            self.schedule = None;
            return;
        }
        run.stage = next;
        run.frames = 0;
        run.settles_at_start = settles;
        run.wanted = false;
        run.ever_wanted = false;
        self.enter_stage(next);
    }

    fn capture_layout(&mut self, role: Role) {
        let positions: Vec<(NodeKey, PortablePoint)> = self.view.positions().collect();
        self.active_strategy = Some(CAPTURED_ARRANGEMENT.to_string());
        self.strategy_positions = Some(positions);
        self.roles.table.default = role;
        self.sync_arrangement_roles();
    }
}
