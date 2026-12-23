use super::*;

impl Canvas {
    pub(crate) fn jump_home(&mut self, key: NodeKey) {
        let Some(home) = self.arrangement_slot(key) else {
            return;
        };
        self.view.set_position(key, home);
        if let Some(positions) = self.paused_positions.as_mut()
            && let Some((_, at)) = positions.iter_mut().find(|(k, _)| *k == key)
        {
            *at = home;
        }
        self.reset_frame_time();
        self.physics.seed(vec![(key, home)]);
    }

    pub(crate) fn note_pick(&mut self, was_playing: bool) {
        self.roles.resume_after_pick = was_playing;
    }

    pub(crate) fn cancel_pick_resume(&mut self) {
        self.roles.resume_after_pick = false;
    }

    pub(crate) fn land_pick(&mut self) {
        if std::mem::take(&mut self.roles.resume_after_pick) {
            self.set_physics_paused(false);
        }
    }

    pub(crate) fn stop_placement(
        &mut self,
        from: &[(NodeKey, PortablePoint)],
    ) -> Vec<(NodeKey, PortablePoint)> {
        let mut moved = false;
        let roles = self.roles_of(from.iter().map(|(key, _)| *key));
        let to: Vec<_> = from
            .iter()
            .map(|&(key, at)| {
                if roles[&key] == Role::Anchored
                    && let Some(home) = self.arrangement_slot(key)
                {
                    moved |= home != at;
                    (key, home)
                } else {
                    (key, at)
                }
            })
            .collect();
        self.roles.stop_return = moved.then(|| StopReturn {
            source: super::super::host_results::LayoutResultSource::capture(self),
            from: from.to_vec(),
            to: to.clone(),
            duration_ms: None,
        });
        to
    }

    pub(crate) fn queue_return(&mut self, ret: StopReturn) {
        self.roles.stop_return = Some(ret);
    }

    pub fn has_stop_return(&self) -> bool {
        self.roles.stop_return.is_some()
    }

    pub fn take_stop_return(&mut self) -> Option<StopReturn> {
        self.roles.stop_return.take()
    }

    pub fn preview_paused_positions(&mut self, positions: &[(NodeKey, PortablePoint)]) {
        if self.physics_paused {
            self.paused_positions = Some(positions.to_vec());
        }
    }

    pub fn land_paused_positions(&mut self, positions: &[(NodeKey, PortablePoint)]) {
        if !self.physics_paused {
            return;
        }
        self.paused_positions = Some(positions.to_vec());
        self.apply_strategy_to_view();
        self.reset_frame_time();
        self.physics.seed(positions.to_vec());
    }

    pub fn settled_positions(&self) -> Option<&[(NodeKey, PortablePoint)]> {
        self.roles.settled.as_deref()
    }

    pub fn settle_count(&self) -> u64 {
        self.roles.settles
    }

    pub(crate) fn advance_roles(&mut self) {
        self.note_settle();
        self.advance_home();
        self.advance_schedule();
    }

    pub(super) fn note_settle(&mut self) {
        let budget_ended = self.roles.rest.budget_ended(self.physics.is_settling());
        if self.physics_paused {
            return;
        }
        if self.drag.is_some_and(|d| d.moved) {
            self.roles.rest.arm();
            return;
        }
        if !self.roles.rest.rested(self.physics.rms_speed()) || self.physics_never_rests() {
            if budget_ended {
                self.start_home();
            }
            return;
        }
        let positions: Vec<_> = self.view.positions().collect();
        self.roles.settles += 1;
        if self.active_strategy.as_deref() == Some(SETTLED_ARRANGEMENT) {
            self.strategy_positions = Some(positions.clone());
            self.sync_arrangement_roles();
        }
        self.roles.settled = Some(positions);
        self.start_home();
    }

    pub(super) fn start_home(&mut self) {
        let roles = self.roles_of(self.view.positions().map(|(key, _)| key));
        let glide: Vec<_> = self
            .view
            .positions()
            .filter(|&(key, _)| {
                !self.pinned_nodes.contains(&key) && roles.get(&key) == Some(&Role::Anchored)
            })
            .filter_map(|(key, at)| Some((key, at, self.arrangement_slot(key)?)))
            .collect();
        self.roles.rest.start(&mut self.physics, glide);
    }

    pub(super) fn advance_home(&mut self) {
        if self.roles.rest.gliding() {
            self.roles.rest.step(&mut self.physics);
        }
    }

    pub(crate) fn unpark(&mut self) {
        let held = self.roles.rest.held();
        if held.is_empty() {
            return;
        }
        let roles = self.roles_of(held);
        let keep = |key: NodeKey| roles.get(&key) == Some(&Role::Pinned);
        self.roles.rest.release(&mut self.physics, keep);
    }

    pub fn anchored_home_count(&self) -> usize {
        self.roles.rest.parked_count()
    }

    #[cfg_attr(not(feature = "physics-engine"), allow(dead_code))]
    pub(crate) fn returning_home(&self) -> bool {
        self.roles.rest.gliding()
    }

    #[cfg_attr(not(feature = "physics-engine"), allow(dead_code))]
    pub(crate) fn arm_settle_detection(&mut self) {
        self.roles.rest.arm();
    }

    #[cfg_attr(not(feature = "physics-engine"), allow(dead_code))]
    pub(crate) fn step_layout(&mut self) {
        self.physics.advance_frame(&mut self.view);
        self.apply_strategy_to_view();
        self.advance_roles();
    }

    #[cfg_attr(not(feature = "physics-engine"), allow(dead_code))]
    pub(crate) fn step_dynamics_layout(&mut self, velocity_rest: bool) {
        if velocity_rest {
            self.step_layout();
        } else {
            self.physics.advance_frame(&mut self.view);
            self.apply_strategy_to_view();
            self.advance_home();
            self.advance_schedule();
        }
    }

    pub(crate) fn adopt_settled(&mut self, positions: &[(NodeKey, PortablePoint)]) {
        if self.active_strategy.as_deref() == Some(SETTLED_ARRANGEMENT) {
            self.roles.settled = Some(positions.to_vec());
        }
    }
}
