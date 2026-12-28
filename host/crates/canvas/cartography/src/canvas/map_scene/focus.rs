//! A focus session overlays a Map. The base and saved seeds are untouched
//! until exit, when only deliberate edits and local returns are committed.
use super::stability::Layout;
use super::*;
use scenery::{FocusCandidate, FocusExitMotion, FocusReason, FocusSession};
use sceno::Vec2;
use scenograph::{FocusSettings, OccurrenceKey, PinScope, ScopedPinBook, attention::AttentionBook};
use scenotime::ReturnMotionSettings;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Focus {
    pub(super) session: Option<FocusSession<OccurrenceKey>>,
    returning: Option<FocusExitMotion<OccurrenceKey>>,
    attention: AttentionBook<OccurrenceKey>,
    // Indexed by mounted instance, not by the solver's transient dense row.
    keys: HashMap<InstanceId, OccurrenceKey>,
    pub(super) positions: HashMap<InstanceId, Vec2>,
    reduced: bool,
    summaries: BTreeMap<OccurrenceKey, Vec<(InstanceId, Vec2)>>,
}

impl Focus {
    pub(super) fn active(&self) -> bool {
        self.session.is_some()
    }
    pub(super) fn refresh(&mut self) {
        self.positions.clear();
        if let Some(session) = &self.session {
            for (key, riders) in &self.summaries {
                if let Some(at) = session.transient_position(key) {
                    for &(id, by) in riders {
                        self.positions
                            .insert(id, Vec2::new(at.x + by.x, at.y + by.y));
                    }
                }
            }
            for (&id, key) in &self.keys {
                if let Some(at) = session.transient_position(key) {
                    self.positions.insert(id, at);
                }
            }
        }
    }

    pub(super) fn drag(&mut self, id: InstanceId, to: Vec2, axes: seiche::Axes) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if let Some(key) = self.keys.get(&id)
            && let Ok(at) = session.drag(
                key,
                to,
                scenery::EncodedAxes {
                    x: axes.x,
                    y: axes.y,
                },
            )
        {
            self.positions.insert(id, at);
        }
        true
    }
}

impl MapScene {
    pub(super) fn occurrence_key(&self, id: InstanceId) -> Option<OccurrenceKey> {
        if let Some(key) = self.occurrence(id).and_then(|o| o.key()) {
            return Some(key.clone());
        }
        let binding = self.slots.get(id.0 as usize)?.as_ref()?;
        let item = self.snapshot.tables.items[id.0 as usize].as_ref()?;
        let source = self.snapshot.tables.sources[item.source.0 as usize].clone()?;
        // An unnamed row is valid only for this lifetime, never by ordinal.
        Some(OccurrenceKey::new(
            source,
            format!("map:{}", binding.action),
        ))
    }

    pub(in crate::canvas) fn focus_position(&self, page: NodeKey) -> Option<Vec2> {
        if self.spatial.positions.is_empty() {
            return None;
        }
        self.spatial.positions.get(&self.focused(page)?).copied()
    }

    pub(super) fn focus_bindings(&self, layout: &Layout) -> BTreeMap<OccurrenceKey, InstanceId> {
        layout
            .instances
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                Some((self.spatial.keys.get(&id)?.clone(), InstanceId(i as u32)))
            })
            .collect()
    }
}

impl Canvas {
    pub fn configure_map_focus(
        &mut self,
        settings: FocusSettings,
        motion: ReturnMotionSettings,
        reduced_motion: bool,
    ) {
        self.map_scene.settings.focus = settings.sanitized();
        self.map_scene.settings.motion = motion;
        self.map_scene.spatial.reduced = reduced_motion;
    }

    pub fn map_focus_active(&self) -> bool {
        self.map_scene.spatial.active()
    }

    pub fn can_focus_neighbors(&self) -> bool {
        self.focus_root().is_some() && self.drag.is_none() && self.roles.key_move.is_none()
    }

    fn focus_root(&self) -> Option<ItemRef> {
        let page = self.focused_key()?;
        let id = self.map_scene.focused(page)?;
        let item = self.map_scene.reference(id);
        (self.node_visible_in_canvas(page)
            && self.map_position(id).is_some()
            && self.member_of_map_item(item).is_some())
        .then_some(item)
    }

    pub fn focus_neighbors(&mut self) -> bool {
        self.focus_root()
            .is_some_and(|root| self.begin_map_focus(root))
    }

    pub fn begin_map_focus(&mut self, root: ItemRef) -> bool {
        if self.map_focus_active()
            || self.member_of_map_item(root).is_none()
            || self.drag.is_some()
            || self.roles.key_move.is_some()
        {
            return false;
        }
        self.open_focus(root)
    }

    fn open_focus(&mut self, root: ItemRef) -> bool {
        let folds = self.fold_projections();
        let mut layout = self.edit_layout(None, &folds);
        let map = &mut self.map_scene;
        map.spatial.keys = layout
            .instances
            .iter()
            .filter_map(|&id| Some((id, map.occurrence_key(id)?)))
            .collect();
        let mut bindings = map.focus_bindings(&layout);
        // FocusSession names a visible member, whereas a summary has none.
        // Give it a temporary solver row only in the transient focus scene.
        // The mounted items, graph and fold membership do not change.
        map.spatial.summaries.clear();
        for (projection, fold) in folds.iter().zip(&mut layout.scene.folds) {
            if fold.stand_in_member().is_some() {
                continue;
            }
            let Some(center) = projection.summary_center(|page| self.view.position_of(page)) else {
                continue;
            };
            let mut riders = Vec::new();
            for &dense in &fold.members {
                let at = layout.scene.items[dense.0 as usize].transform.translate;
                riders.push((
                    layout.instances[dense.0 as usize],
                    Vec2::new(at.x - center.x, at.y - center.y),
                ));
            }
            let id = InstanceId(layout.scene.items.len() as u32);
            let source = SourceRef::new("map-summary", projection.fold_id.as_str());
            let key = OccurrenceKey::new(source.clone(), "summary");
            let mut item = layout.scene.items[fold.members[0].0 as usize].clone();
            item.source = SourceIx(layout.scene.sources.len() as u32);
            item.transform = Transform2::translation(center.x, center.y);
            layout.scene.sources.push(source);
            layout.scene.items.push(item);
            fold.members.push(id);
            fold.stand_in = sceno::StandIn::Member(id);
            map.spatial.summaries.insert(key.clone(), riders);
            bindings.insert(key, id);
        }
        let Some(key) = map.spatial.keys.get(&root.id).cloned() else {
            return false;
        };
        let page = map.page(root.id).unwrap();
        let mut candidates = Vec::new();
        let mut add = |a, b, reason| {
            let target = if a == page {
                b
            } else if b == page {
                a
            } else {
                return;
            };
            if let Some(id) = map.focused(target)
                && let Some(key) = map.spatial.keys.get(&id)
            {
                candidates.push(FocusCandidate {
                    key: key.clone(),
                    reason,
                });
            }
        };
        for link in &layout.scene.relations {
            let endpoints =
                [link.from, link.to].map(|i| map.page(layout.instances[i.0 as usize]).unwrap());
            add(
                endpoints[0],
                endpoints[1],
                FocusReason::DirectRelation {
                    family: link.kind.clone(),
                },
            );
        }
        if let Some(pairs) = &self.content_affinity {
            for &(a, b, score) in pairs {
                add(a, b, FocusReason::Affinity { score });
            }
        }
        let session = FocusSession::enter(
            &layout.scene,
            &bindings,
            [key],
            candidates,
            &mut map.spatial.attention,
            &map.settings.focus,
        );
        if session.roots.is_empty() {
            return false;
        }
        map.spatial.returning = None;
        map.spatial.session = Some(session);
        map.spatial.refresh();
        map.focus_item(root.id);
        self.reset_frame_time();
        true
    }

    pub(in crate::canvas) fn rebind_map_focus(&mut self) {
        let map = &mut self.map_scene;
        if !map.spatial.active() && map.spatial.returning.is_none() {
            return;
        }
        let mut previous = std::mem::take(&mut map.spatial);
        map.spatial.attention = std::mem::take(&mut previous.attention);
        map.spatial.reduced = previous.reduced;
        let Some(old) = previous.session else { return };
        let root = previous.keys.iter().find_map(|(&id, key)| {
            (old.roots.contains(key) && map.occurrence_key(id).as_ref() == Some(key))
                .then(|| map.reference(id))
        });
        let Some(root) = root.filter(|r| self.map_position(r.id).is_some()) else {
            return;
        };
        if !self.open_focus(root) {
            return;
        }
        let focus = &mut self.map_scene.spatial;
        let session = focus.session.as_mut().unwrap();
        for (key, touch) in &old.touches {
            if matches!(touch, scenery::FocusTouch::Untouched) {
                continue;
            }
            if let Some(at) = old.transient_position(key)
                && session.drag(key, at, scenery::EncodedAxes::NONE).is_ok()
            {
                session.touches.insert(key.clone(), touch.clone());
            }
        }
        focus.refresh();
    }

    pub fn set_focus_pin(
        &mut self,
        item: ItemRef,
        scope: PinScope,
        pins: &mut ScopedPinBook,
        pinned: bool,
    ) -> bool {
        let Some(member) = self.member_of_map_item(item) else {
            return false;
        };
        if !self.permits(
            self.graph.get_node_key_by_id(member).unwrap(),
            crate::canvas::ArrangementAction::Pin,
        ) {
            return false;
        }
        let spatial = &mut self.map_scene.spatial;
        let Some(key) = spatial.keys.get(&item.id) else {
            return false;
        };
        let Some(session) = &mut spatial.session else {
            return false;
        };
        let Some(at) = session.transient_position(key) else {
            return false;
        };
        let changed = if pinned {
            session.pin_occurrence(key, at, scope, pins).is_ok()
        } else {
            session.unpin_occurrence(key, scope, pins)
        };
        if changed {
            spatial.refresh();
        }
        changed
    }

    pub fn end_map_focus(&mut self) -> bool {
        let Some(session) = self.map_scene.spatial.session.take() else {
            return false;
        };
        let mut layout = self.edit_layout(None, &self.fold_projections());
        let map = &mut self.map_scene;
        let bindings = map.focus_bindings(&layout);
        let outcome = session.exit(
            &mut layout.scene,
            &bindings,
            &layout.roles,
            &mut map.spatial.attention,
            &map.settings.placement,
            &map.settings.relaxation,
            map.settings.motion,
        );
        map.spatial.returning = Some(outcome.motions);
        self.accept_edit(&layout, &[]);
        self.advance_focus_return(0.);
        self.reset_frame_time();
        true
    }

    pub(in crate::canvas) fn advance_focus_return(&mut self, dt: f32) -> bool {
        let spatial = &mut self.map_scene.spatial;
        let Some(motion) = &mut spatial.returning else {
            return false;
        };
        let tick = motion.tick(dt, spatial.reduced);
        if !tick.active {
            spatial.positions.clear();
            spatial.keys.clear();
            spatial.summaries.clear();
            spatial.returning = None;
        } else {
            for (&id, at) in &mut spatial.positions {
                if let Some(key) = spatial.keys.get(&id) {
                    *at = motion.position_of(key, *at);
                }
            }
        }
        tick.active
    }

    pub(in crate::canvas) fn move_presented_item(
        &mut self,
        id: InstanceId,
        at: euclid::default::Point2D<f32>,
    ) -> bool {
        let axes = self.roles.encoded;
        self.map_scene.spatial.drag(id, Vec2::new(at.x, at.y), axes)
            || self.map_scene.move_copy(id, at)
    }
}
