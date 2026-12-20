use super::*;

impl PhysicsBoard {
    pub fn sync(&mut self, items: Vec<BoardItem>) -> usize {
        let mut fresh = 0;
        for item in &items {
            if !self.keys.contains_key(&item.id) {
                let key = NodeKey::new(self.next_key);
                self.next_key += 1;
                self.keys.insert(item.id.clone(), key);
                fresh += 1;
            }
        }
        let live: HashMap<&str, NodeKey> = items
            .iter()
            .map(|item| (item.id.as_str(), self.keys[&item.id]))
            .collect();
        self.keys.retain(|id, _| live.contains_key(id.as_str()));
        if self
            .dragging
            .is_some_and(|key| !live.values().any(|live_key| *live_key == key))
        {
            self.dragging = None;
            self.key_move = None;
            self.physics.set_dragging(false);
        }
        self.physics.sync_nodes(
            items
                .iter()
                .map(|item| {
                    (
                        live[item.id.as_str()],
                        Point2D::new(item.slot.0, item.slot.1),
                    )
                })
                .collect(),
        );
        self.physics.sync_edges(self.edges());
        if self.encoded.any() {
            let old: HashMap<&str, (f32, f32)> = self
                .items
                .iter()
                .map(|item| (item.id.as_str(), item.slot))
                .collect();
            let moved: Vec<_> = items
                .iter()
                .filter_map(|item| {
                    let was = *old.get(item.id.as_str())?;
                    let key = live[item.id.as_str()];
                    let at = self.view.position_of(key)?;
                    (was != item.slot && self.dragging != Some(key)).then(|| {
                        let x = if self.encoded.x { item.slot.0 } else { at.x };
                        let y = if self.encoded.y { item.slot.1 } else { at.y };
                        (key, Point2D::new(x, y))
                    })
                })
                .collect();
            if !moved.is_empty() {
                self.physics.seed(moved);
            }
        }
        self.items = items;
        self.sync_roles();
        self.rebuild_forces();
        self.settle_for_choice();
        self.end_withdrawn_drag();
        self.physics.refresh(&mut self.view);
        if matches!(self.physics, seiche::Physics::Remote(_)) {
            for item in &self.items {
                let key = self.keys[&item.id];
                if self.view.position_of(key).is_none() {
                    self.view
                        .set_position(key, Point2D::new(item.slot.0, item.slot.1));
                }
            }
        }
        fresh
    }

    pub fn set_links(&mut self, links: Vec<(String, String)>) {
        if links == self.links {
            return;
        }
        self.links = links;
        self.physics.sync_edges(self.edges());
        self.rebuild_forces();
        self.settle_for_choice();
    }

    pub(super) fn edges(&self) -> Vec<(NodeKey, NodeKey)> {
        self.links
            .iter()
            .filter_map(|(a, b)| Some((*self.keys.get(a)?, *self.keys.get(b)?)))
            .collect()
    }

    pub fn tick(&mut self) -> bool {
        let settling = self.physics.advance_frame(&mut self.view);
        let budget_ended = self.rest.budget_ended(self.physics.is_settling());
        if self.dragging.is_some() {
            self.rest.arm();
        } else if !self.halted && (self.rest.rested(self.physics.rms_speed()) || budget_ended) {
            self.start_home();
        }
        self.rest.step(&mut self.physics);
        settling || self.rest.gliding()
    }

    pub(super) fn start_home(&mut self) {
        let glide: Vec<_> = self
            .items
            .iter()
            .filter(|item| self.roles.role(self.keys[&item.id], Some(&item.site)) == Role::Anchored)
            .filter_map(|item| {
                let key = self.keys[&item.id];
                let at = self.view.position_of(key)?;
                Some((key, at, Point2D::new(item.slot.0, item.slot.1)))
            })
            .collect();
        self.rest.start(&mut self.physics, glide);
    }

    pub(super) fn unpark(&mut self) {
        let pinned: HashSet<NodeKey> = self
            .items
            .iter()
            .filter(|item| self.roles.role(self.keys[&item.id], Some(&item.site)) == Role::Pinned)
            .map(|item| self.keys[&item.id])
            .collect();
        self.rest
            .release(&mut self.physics, |key| pinned.contains(&key));
    }

    pub fn anchored_home_count(&self) -> usize {
        self.rest.parked_count()
    }

    pub fn drag_start(&mut self, id: &str) -> bool {
        let Some(&key) = self.keys.get(id) else {
            return false;
        };
        if self.dragging.is_some() || !self.permits(id, ArrangementAction::Drag) {
            return false;
        }
        let Some(position) = self.position(id) else {
            return false;
        };
        self.unpark();
        self.dragging = Some(key);
        self.physics.pin(key, Point2D::new(position.0, position.1));
        self.physics.set_dragging(true);
        true
    }

    pub fn drag_move(&mut self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let Some(key) = self.dragging else {
            return false;
        };
        self.physics.pin(key, Point2D::new(x, y));
        true
    }

    pub fn drag_end(&mut self) -> bool {
        self.key_move = None;
        let Some(key) = self.dragging.take() else {
            return false;
        };
        self.physics.unpin(key);
        self.physics.set_dragging(false);
        if let Some(item) = self.items.iter().find(|item| self.keys[&item.id] == key)
            && let Some(at) = self.view.position_of(key)
        {
            let x = if self.encoded.x { item.slot.0 } else { at.x };
            let y = if self.encoded.y { item.slot.1 } else { at.y };
            self.physics.seed(vec![(key, Point2D::new(x, y))]);
        }
        self.sync_roles();
        self.settle_for_choice();
        true
    }

    pub fn begin_key_move(&mut self, id: &str) -> bool {
        let Some(at) = self.position(id) else {
            return false;
        };
        if !self.drag_start(id) {
            return false;
        }
        self.key_move = Some((at, at));
        true
    }

    pub fn key_moving(&self) -> Option<&str> {
        self.key_move?;
        let key = self.dragging?;
        self.keys
            .iter()
            .find(|(_, k)| **k == key)
            .map(|(id, _)| id.as_str())
    }

    pub fn key_move_by(&mut self, dx: f32, dy: f32) -> bool {
        let Some((origin, at)) = self.key_move else {
            return false;
        };
        let to = (at.0 + dx, at.1 + dy);
        if !self.drag_move(to.0, to.1) {
            return false;
        }
        self.key_move = Some((origin, to));
        true
    }

    pub fn end_key_move(&mut self, drop: bool) -> bool {
        let Some((origin, _)) = self.key_move else {
            return false;
        };
        let held = self.dragging;
        if !self.drag_end() {
            return false;
        }
        if !drop && let Some(key) = held {
            self.physics
                .seed(vec![(key, Point2D::new(origin.0, origin.1))]);
            self.physics.refresh(&mut self.view);
        }
        true
    }

    pub fn halt(&mut self) {
        self.key_move = None;
        if let Some(key) = self.dragging.take() {
            self.physics.unpin(key);
            self.physics.set_dragging(false);
        }
        self.unpark();
        self.halted = true;
        self.physics.halt();
    }

    pub fn is_settling(&self) -> bool {
        self.physics.is_settling()
    }

    pub fn position(&self, id: &str) -> Option<(f32, f32)> {
        let key = self.keys.get(id)?;
        self.view.position_of(*key).map(|p| (p.x, p.y))
    }

    pub fn energy(&self) -> f32 {
        self.physics.kinetic_energy()
    }

    pub fn gap(&self, a: &str, b: &str) -> Option<f32> {
        let (ax, ay) = self.position(a)?;
        let (bx, by) = self.position(b)?;
        Some(((ax - bx).powi(2) + (ay - by).powi(2)).sqrt())
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
