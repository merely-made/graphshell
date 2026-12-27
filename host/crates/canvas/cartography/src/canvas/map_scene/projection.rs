//! Resolve projection rows at the graph boundary. Compiled occurrences are
//! qualified by source; a bare score's ordinal is never an identity.
use super::*;
use crate::canvas::node_looks::{Corner, NodeLook, Rung, marks};
use sceno::Hold;
use scenograph::{
    OccurrenceKey,
    presentation::{Body, NodeMark, Silhouette},
};
use scenomise::projection::CompiledProjection;

#[derive(Clone)]
pub(super) struct Occurrence {
    key: Option<OccurrenceKey>,
    label: Option<String>,
    mark: Option<NodeMark>,
    hold: Hold,
    shown: bool,
    moved: Option<sceno::Vec2>,
}

struct Row {
    item: ProjectedItem,
    order: i32,
    occurrence: Occurrence,
}

impl MapScene {
    pub(super) fn withdraw(&mut self, id: InstanceId) {
        let index = id.0 as usize;
        self.snapshot.tables.items[index] = None;
        self.snapshot.tables.item_order[index] = None;
        let binding = self.slots[index].take().unwrap();
        self.by_action.remove(&binding.action);
        self.changes.items.push(id);
        if self.focus == Some(id) {
            self.focus = None;
        }
        self.bump();
    }

    fn bind(&mut self, key: NodeKey, rows: Vec<Row>) {
        let page = self.pages.get_mut(&key).unwrap();
        let old = std::mem::take(&mut page.instances);
        let source = self.snapshot.tables.items[old[0].0 as usize]
            .as_ref()
            .unwrap()
            .source;
        let mut qualified = HashMap::new();
        for &id in &old {
            if let Some(identity) = self.occurrence(id).and_then(|o| o.key.as_ref()) {
                qualified.insert(identity.clone(), id);
            }
        }
        // On an unqualified change, keep only a 1:1 source. Never let a
        // surviving sibling acquire the deleted item's action, focus or drag.
        let unique = old.len() == 1 && rows.len() == 1;
        let mut kept = std::collections::HashSet::new();
        for Row {
            mut item,
            order,
            mut occurrence,
        } in rows
        {
            item.source = source;
            let existing = occurrence
                .key
                .as_ref()
                .and_then(|k| qualified.get(k))
                .copied()
                .or_else(|| {
                    (unique && occurrence.key.is_none() && qualified.is_empty()).then_some(old[0])
                });
            let id = if let Some(id) = existing {
                let i = id.0 as usize;
                if let Some(prev) = self.occurrence(id) {
                    occurrence.moved = prev.moved;
                }
                self.snapshot.tables.items[i] = Some(item);
                self.snapshot.tables.item_order[i] = Some(order);
                self.pages.get_mut(&key).unwrap().instances.push(id);
                self.changes.items.push(id);
                self.bump();
                kept.insert(id);
                id
            } else {
                self.append(key, item, order)
            };
            let binding = self.slots[id.0 as usize].as_mut().unwrap();
            binding.occurrence = Some(Box::new(occurrence));
            binding.solid = None;
        }
        for id in old.into_iter().filter(|id| !kept.contains(id)) {
            self.withdraw(id);
        }
    }

    fn unproject(&mut self, key: NodeKey) {
        let page = self.pages.get(&key).unwrap();
        let source = self.snapshot.tables.items[page.instances[0].0 as usize]
            .as_ref()
            .unwrap()
            .source;
        let item = Self::plain_item(source);
        if page.instances.len() == 1
            && self
                .occurrence(page.instances[0])
                .is_none_or(|o| o.key.is_none())
        {
            let id = page.instances[0];
            let i = id.0 as usize;
            let slot = self.slots[i].as_mut().unwrap();
            slot.occurrence = None;
            slot.solid = None;
            self.snapshot.tables.items[i] = Some(item);
            self.snapshot.tables.item_order[i] = Some(key.index() as i32);
            self.changes.items.push(id);
            self.bump();
        } else {
            let ids = std::mem::take(&mut self.pages.get_mut(&key).unwrap().instances);
            for id in ids {
                self.withdraw(id);
            }
            self.append(key, item, key.index() as i32);
        }
    }

    pub(super) fn occurrence(&self, id: InstanceId) -> Option<&Occurrence> {
        self.slots
            .get(id.0 as usize)?
            .as_ref()?
            .occurrence
            .as_deref()
    }

    pub(in crate::canvas) fn projected(&self, id: InstanceId) -> bool {
        self.occurrence(id).is_some()
    }
    pub(in crate::canvas) fn has_projections(&self) -> bool {
        !self.projected_pages.is_empty()
    }
    pub(in crate::canvas) fn focused(&self, page: NodeKey) -> Option<InstanceId> {
        self.focus
            .filter(|&id| self.page(id) == Some(page))
            .or_else(|| self.primary(page))
    }
    pub(in crate::canvas) fn focus_item(&mut self, id: InstanceId) {
        self.focus = Some(id);
    }

    pub(in crate::canvas) fn has_focus(&self, id: InstanceId) -> bool {
        self.focus == Some(id)
    }

    pub(in crate::canvas) fn move_copy(
        &mut self,
        id: InstanceId,
        at: euclid::default::Point2D<f32>,
    ) -> bool {
        let Some(o) = self.slots[id.0 as usize]
            .as_mut()
            .and_then(|b| b.occurrence.as_deref_mut())
        else {
            return false;
        };
        o.moved = Some(sceno::Vec2::new(at.x, at.y));
        true
    }

    pub(in crate::canvas) fn item_marks(&self, id: InstanceId, mut bits: u16) -> u16 {
        if let Some(o) = self.occurrence(id) {
            if o.hold == Hold::Pinned {
                bits |= marks::PINNED | marks::KEPT;
            }
            if self.focused(self.page(id).unwrap()) != Some(id) {
                bits &= !marks::SELECTED;
            }
        }
        bits
    }
}

impl Occurrence {
    pub(super) fn key(&self) -> Option<&OccurrenceKey> {
        self.key.as_ref()
    }
    pub(super) fn hold(&self) -> Hold {
        self.hold
    }
    pub(super) fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }
    pub(super) fn visible(&self) -> bool {
        self.shown
    }
    pub(super) fn position(&self) -> Option<sceno::Vec2> {
        self.moved
    }
    pub(super) fn look(&self, item: &ProjectedItem, mut look: NodeLook) -> NodeLook {
        look.rung = match item.representation {
            Representation::Glyph => Rung::Glyph,
            Representation::LivePane => Rung::LivePane,
            _ => Rung::Card,
        };
        if let Some(bounds) = item.footprint.bounds() {
            look.side = bounds.size.w.min(bounds.size.h);
        }
        if let Some(Body::Silhouette(shape)) = self.mark.as_ref().map(|m| m.body) {
            look.shape = shape;
            look.corner = match shape {
                Silhouette::RoundedSquare => Corner::AtMost(9.0),
                Silhouette::Circle => Corner::Round,
                _ => Corner::Sharp,
            };
        }
        look
    }
}

impl Canvas {
    pub(in crate::canvas) fn bind_occurrences(
        &mut self,
        scene: Option<&Scene>,
        compiled: Option<&CompiledProjection>,
    ) -> Result<(), String> {
        let mut grouped: HashMap<NodeKey, Vec<Row>> = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        if let Some(scene) = scene {
            let roles: HashMap<_, _> = scene
                .honored_holds
                .iter()
                .map(|h| (h.instance, h.placement.hold))
                .collect();
            for (index, placed) in scene.items.iter().enumerate() {
                let id = InstanceId(index as u32);
                let source = scene
                    .sources
                    .get(placed.source.0 as usize)
                    .ok_or_else(|| format!("Missing Map source at {index}"))?;
                if source.adapter != crate::MERE_GRAPH_ADAPTER {
                    continue;
                }
                let Some(page) = Uuid::parse_str(&source.id)
                    .ok()
                    .and_then(|id| self.graph.get_node_key_by_id(id))
                else {
                    continue;
                };
                if self.map_scene.membership(page).is_none() {
                    return Err(format!("Unbound Map page at {index}"));
                }
                let key = compiled
                    .map(|p| {
                        p.occurrence_by_instance
                            .get(&id)
                            .map(|name| OccurrenceKey::new(source.clone(), name.clone()))
                            .ok_or_else(|| format!("Unqualified compiled item at {index}"))
                    })
                    .transpose()?;
                if let Some(key) = &key
                    && !seen.insert(key.clone())
                {
                    return Err(format!("Duplicate Map occurrence at {index}"));
                }
                let mut item = placed.clone();
                item.transform = scene
                    .to_world(placed.space)
                    .ok_or_else(|| format!("Invalid Map space at {index}"))?
                    .then(&placed.transform);
                item.space = Scene::WORLD;
                let occurrence = Occurrence {
                    key,
                    label: compiled.and_then(|p| p.labels.get(&id).cloned()),
                    mark: compiled.and_then(|p| p.node_marks.get(&id)?.marks.node.clone()),
                    hold: roles.get(&id).copied().unwrap_or(Hold::Seeded),
                    shown: item.visible,
                    moved: None,
                };
                grouped.entry(page).or_default().push(Row {
                    item,
                    order: index as i32,
                    occurrence,
                });
            }
        }
        // A raw score's singletons already have live positions in the graph
        // adapter. Its duplicates cannot share one position.
        if compiled.is_none() {
            grouped.retain(|_, rows| rows.len() > 1);
        }
        let map = &mut self.map_scene;
        for key in std::mem::take(&mut map.projected_pages) {
            if !grouped.contains_key(&key) {
                map.unproject(key);
            }
        }
        for (page, rows) in grouped {
            map.bind(page, rows);
            map.projected_pages.insert(page);
        }
        if let Some(drag) = self.drag
            && map.page(drag.instance) != Some(drag.node)
        {
            if drag.moved {
                self.physics.set_dragging(false);
            }
            self.drag = None;
        }
        self.end_withdrawn_key_move();
        self.rebind_map_focus();
        Ok(())
    }

    pub(in crate::canvas) fn map_face(&self, id: InstanceId) -> Option<crate::canvas::Face> {
        let page = self.map_scene.page(id)?;
        let member = self.member_of(page)?;
        if !self.node_faces.contains_key(&member)
            && !self.node_rule_marks.contains_key(&member)
            && let Some(mark) = self.map_scene.occurrence(id).and_then(|o| o.mark.as_ref())
        {
            return Some(mark.paint.clone());
        }
        Some(self.node_face(page))
    }

    pub fn map_item_hold(&self, item: ItemRef) -> Option<Hold> {
        self.member_of_map_item(item)?;
        Some(self.map_scene.occurrence(item.id)?.hold)
    }
}
