//! A bounded projection over a reader's parts. This is view state, not a
//! second graph of persistent nodes, tabs, visits or physics bodies.
use crate::canvas::{BoardRect, BoardText};
use chirograph::document::{Edition, Part, Reading, Selector, Target};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
mod paint;
pub use paint::Labels;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    Outline,
    Table,
    Source,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mark {
    Emblem,
    Favicon,
    #[default]
    Card,
    Context,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Placement {
    pub root: String,
    pub path: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    pub mixed: bool,
    pub mark: Mark,
    pub layout: Layout,
    pub expanded: BTreeSet<Placement>,
    pub pins: Vec<(Placement, [f32; 2])>,
    pub filter: String,
    /// Explicit side cards. A second entry can accompany the first;
    /// neither selection nor expansion recursively opens more cards.
    pub context: Vec<Placement>,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub place: Placement,
    pub target: Target,
    pub label: String,
    pub rect: BoardRect,
    pub nested: bool,
    pub open: bool,
    pub recursive: bool,
}

/// A revision and placement token is checked again on release and menu dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    instance: u64,
    pub generation: u64,
    pub place: Placement,
    pub target: Target,
}
#[derive(Clone, Debug, PartialEq)]
pub enum DropResult {
    Move,
    Clip(Target),
    Cancel,
}

#[derive(Default, Clone)]
struct Cursor {
    root: usize,
    root_id: String,
    path: Vec<String>,
    trace: Vec<(usize, usize)>,
}
#[derive(Default)]
struct Walk {
    expanded: BTreeSet<Placement>,
    filter: String,
    depth: usize,
    // One cursor per visited page, capped independently of document size.
    checkpoints: BTreeMap<usize, Cursor>,
}
pub struct DocumentMap {
    instance: u64,
    walk: Walk,
    reading: Arc<Reading>,
    by_id: BTreeMap<String, usize>,
    children: BTreeMap<String, Vec<usize>>,
    pub arrangement: Arrangement,
    pub rows: Vec<Row>,
    pub bounds: BoardRect,
    pub generation: u64,
    pub offset: usize,
    pub page_size: usize,
    pub depth_limit: usize,
    pub has_more: bool,
    pub selected: Vec<Target>,
}

impl DocumentMap {
    pub fn new(reading: Arc<Reading>, generation: u64) -> Result<Self, String> {
        reading.validate()?;
        let by_id = reading
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i))
            .collect();
        let mut children: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, e) in reading
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.structural())
        {
            children.entry(e.from.clone()).or_default().push(i);
        }
        for edges in children.values_mut() {
            edges.sort_by_key(|i| reading.edges[*i].order)
        }
        Ok(Self {
            instance: generation,
            walk: Walk::default(),
            reading,
            by_id,
            children,
            arrangement: Arrangement::default(),
            rows: vec![],
            bounds: BoardRect::default(),
            generation,
            offset: 0,
            page_size: 12,
            depth_limit: 64,
            has_more: false,
            selected: vec![],
        })
    }
    pub fn edition(&self) -> &Edition {
        &self.reading.edition
    }
    pub fn reading(&self) -> &Reading {
        &self.reading
    }
    pub fn part(&self, t: &Target) -> Option<&Part> {
        if t.edition != self.reading.edition {
            return None;
        }
        self.by_id.get(&t.part).map(|i| &self.reading.parts[*i])
    }
    pub fn filter(&mut self, value: String) {
        self.arrangement.filter = value.to_lowercase();
        self.offset = 0;
        self.rows.clear();
        self.generation += 1;
    }
    pub fn page(&mut self, forward: bool) {
        if forward && self.has_more {
            self.offset = self.offset.saturating_add(self.page_size)
        } else if !forward {
            self.offset = self.offset.saturating_sub(self.page_size)
        } else {
            return;
        }
        self.rows.clear();
        self.generation += 1;
    }
    pub fn toggle(&mut self, offer: &Offer) -> bool {
        if !self.current(offer) {
            return false;
        }
        if !self.arrangement.expanded.remove(&offer.place) {
            if offer.place.path.len() >= self.depth_limit
                || self
                    .rows
                    .iter()
                    .any(|r| r.place == offer.place && r.recursive)
            {
                return false;
            }
            self.arrangement.expanded.insert(offer.place.clone());
        }
        self.rows.clear();
        self.generation += 1;
        true
    }
    pub fn open_context(&mut self, offer: &Offer) -> bool {
        if !self.current(offer) {
            return false;
        }
        if let Some(i) = self
            .arrangement
            .context
            .iter()
            .position(|p| p == &offer.place)
        {
            self.arrangement.context.truncate(i);
        } else {
            self.arrangement.context.push(offer.place.clone());
        }
        self.generation += 1;
        true
    }
    pub fn context_rect(&self, i: usize) -> BoardRect {
        let b = self.bounds;
        let w = b.width.min(206.);
        let left = if b.x >= w + 10. {
            b.x - w - 8.
        } else {
            b.x + b.width + 8.
        };
        BoardRect::new(left, b.y + 48. * i as f32, w, 46.)
    }
    pub fn context_cards(&self) -> impl Iterator<Item = (&Row, BoardRect)> {
        self.arrangement
            .context
            .iter()
            .enumerate()
            .filter_map(|(n, p)| {
                Some((
                    self.rows.iter().find(|r| &r.place == p)?,
                    self.context_rect(n),
                ))
            })
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Offer> {
        if let Some((row, _)) = self.context_cards().find(|(_, r)| inside(*r, x, y)) {
            return Some(self.offer(row));
        }
        let row = self.rows.iter().rev().find(|r| inside(r.rect, x, y))?;
        Some(self.offer(row))
    }
    pub fn offer(&self, r: &Row) -> Offer {
        Offer {
            instance: self.instance,
            generation: self.generation,
            target: r.target.clone(),
            place: r.place.clone(),
        }
    }
    pub fn current(&self, o: &Offer) -> bool {
        self.instance == o.instance
            && self.generation == o.generation
            && self
                .rows
                .iter()
                .any(|r| r.place == o.place && r.target == o.target)
    }
    pub fn target(&self, o: &Offer, this_use: bool) -> Option<Target> {
        if !self.current(o) {
            return None;
        }
        let mut t = o.target.clone();
        if this_use {
            if o.place.path.is_empty() {
                return None;
            }
            t.inclusion.clone_from(&o.place.path);
        }
        Some(t)
    }
    pub fn select(&mut self, o: &Offer, this_use: bool, extend: bool) -> bool {
        let Some(target) = self.target(o, this_use) else {
            return false;
        };
        if !extend {
            self.selected.clear()
        }
        if let Some(idx) = self.selected.iter().position(|t| t == &target) {
            self.selected.remove(idx);
        } else {
            self.selected.push(target)
        }
        true
    }
    pub fn preview_drop(&self, o: &Offer, x: f32, y: f32) -> DropResult {
        if !self.current(o) || !x.is_finite() || !y.is_finite() {
            return DropResult::Cancel;
        }
        if !self.arrangement.mixed && !inside(self.bounds, x, y) {
            let t = self.selected.iter().find(|t| {
                t.part == o.target.part && (t.inclusion.is_empty() || t.inclusion == o.place.path)
            });
            DropResult::Clip(t.unwrap_or(&o.target).clone())
        } else {
            DropResult::Move
        }
    }
    pub fn release(&mut self, o: &Offer, x: f32, y: f32, accepted: bool) -> DropResult {
        if !accepted {
            return DropResult::Cancel;
        }
        let result = self.preview_drop(o, x, y);
        if result == DropResult::Move {
            self.arrangement.pins.retain(|(p, _)| p != &o.place);
            self.arrangement
                .pins
                .push((o.place.clone(), [x - self.bounds.x, y - self.bounds.y]));
            self.generation += 1;
        }
        result
    }
    /// Seek a placement in one walk, rather than projecting every skipped
    /// page. Its resume cursor becomes the top of the visible window.
    pub fn seek(&mut self, place: &Placement) -> bool {
        self.offset = 0;
        self.generation += 1;
        self.project_window(self.bounds, Some(place));
        !self.rows.is_empty()
    }
    pub fn project(&mut self, bounds: BoardRect) {
        self.project_window(bounds, None);
    }
    fn project_window(&mut self, bounds: BoardRect, mut seek: Option<&Placement>) {
        self.bounds = bounds;
        self.rows.clear();
        self.has_more = false;
        let count = self.page_size.max(1);
        let filter = &self.arrangement.filter;
        if self.walk.expanded != self.arrangement.expanded
            || self.walk.filter != *filter
            || self.walk.depth != self.depth_limit
        {
            self.walk = Walk {
                expanded: self.arrangement.expanded.clone(),
                filter: filter.clone(),
                depth: self.depth_limit,
                ..Default::default()
            };
        }
        let cache = &mut self.walk.checkpoints;
        let (mut index, cursor) = cache
            .range(..=self.offset)
            .next_back()
            .map(|(i, c)| (*i, c.clone()))
            .unwrap_or_default();
        let Cursor {
            mut root,
            mut root_id,
            mut trace,
            mut path,
        } = cursor;
        loop {
            // Snapshot only at a page edge. No per-row Map allocation is
            // retained after the window leaves the screen.
            if seek.is_none()
                && (index == self.offset || self.rows.len() == count)
                && !cache.contains_key(&index)
            {
                if cache.len() >= 256 {
                    cache.clear();
                }
                cache.insert(
                    index,
                    Cursor {
                        root,
                        root_id: root_id.clone(),
                        trace: trace.clone(),
                        path: path.clone(),
                    },
                );
            }
            let (part_index, cycle) = if let Some((parent, offset)) = trace.last_mut() {
                let edges = &self.children[&self.reading.parts[*parent].id];
                let Some(edge) = edges.get(*offset) else {
                    trace.pop();
                    path.pop();
                    continue;
                };
                *offset += 1;
                let edge = &self.reading.edges[*edge];
                path.truncate(trace.len() - 1);
                path.push(edge.id.clone());
                let next = self.by_id[&edge.to];
                (next, trace.iter().any(|(i, _)| *i == next))
            } else {
                path.clear();
                let id = if filter.is_empty() {
                    let Some(id) = self.reading.roots.get(root) else {
                        break;
                    };
                    root += 1;
                    id
                } else {
                    let Some(p) = self.reading.parts.get(root) else {
                        break;
                    };
                    root += 1;
                    if !p.label.to_lowercase().contains(filter)
                        && !p.kind.to_lowercase().contains(filter)
                        && !p
                            .roles
                            .iter()
                            .any(|r| r.name.to_lowercase().contains(filter))
                        && !p
                            .text
                            .as_ref()
                            .is_some_and(|t| t.to_lowercase().contains(filter))
                    {
                        continue;
                    }
                    &p.id
                };
                root_id.clone_from(id);
                (self.by_id[id], false)
            };
            let p = &self.reading.parts[part_index];
            let place = Placement {
                root: root_id.clone(),
                path: path.clone(),
            };
            let nested = self.children.contains_key(&p.id);
            let open = nested
                && !cycle
                && path.len() < self.depth_limit
                && self.arrangement.expanded.contains(&place);
            if open {
                trace.push((part_index, 0));
            }
            if let Some(needle) = seek {
                if needle != &place {
                    index += 1;
                    continue;
                }
                self.offset = index;
                seek = None;
            }
            if index < self.offset {
                index += 1;
                continue;
            }
            if self.rows.len() == count {
                self.has_more = true;
                break;
            }
            index += 1;
            self.rows.push(Row {
                place,
                target: Target::part(&self.reading.edition, &p.id),
                label: p.label.chars().take(150).collect(),
                rect: BoardRect::default(),
                nested,
                open,
                recursive: cycle,
            });
        }
        let extents = self
            .rows
            .iter()
            .filter_map(|row| self.part(&row.target))
            .filter_map(region)
            .fold([1f32, 1f32], |e, v| {
                [e[0].max(v[0] + v[2]), e[1].max(v[1] + v[3])]
            });
        for (n, row) in self.rows.iter_mut().enumerate() {
            let part = &self.reading.parts[self.by_id[&row.target.part]];
            row.rect = position(&self.arrangement, &row.place, bounds, n, part, extents);
        }
    }
}
fn inside(b: BoardRect, x: f32, y: f32) -> bool {
    x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height
}
fn region(p: &Part) -> Option<[f32; 4]> {
    p.selectors.iter().find_map(|s| match s {
        Selector::Region {
            x,
            y,
            width,
            height,
            ..
        } => Some([*x as f32, *y as f32, *width as f32, *height as f32]),
        _ => None,
    })
}
fn position(
    a: &Arrangement,
    key: &Placement,
    b: BoardRect,
    n: usize,
    p: &Part,
    extents: [f32; 2],
) -> BoardRect {
    let indent = (key.path.len() as f32 * 11.).min(b.width / 3.);
    let wide = a.layout == Layout::Table;
    let (mut width, mut height) = if wide {
        ((b.width - 18.) * 0.5, 28.)
    } else {
        (b.width - indent - 12., 28.)
    };
    let default = if wide {
        [
            6. + (n % 2) as f32 * (width + 6.),
            6. + (n / 2) as f32 * 32.,
        ]
    } else {
        [6. + indent, 6. + n as f32 * 32.]
    };
    let mut pos = default;
    if a.layout == Layout::Source
        && let Some([x, y, w, h]) = region(p)
    {
        let [sx, sy] = [
            (b.width - 12.).max(1.) / extents[0],
            (b.height - 12.).max(1.) / extents[1],
        ];
        width = (w * sx).max(32.).min((b.width - 12.).max(1.));
        height = (h * sy).max(16.).min((b.height - 12.).max(1.));
        pos = [
            6. + (x * sx).max(0.).min((b.width - width - 12.).max(0.)),
            6. + (y * sy).max(0.).min((b.height - height - 12.).max(0.)),
        ];
    }
    if let Some((_, v)) = a.pins.iter().find(|(k, _)| k == key) {
        pos = *v
    }
    BoardRect::new(b.x + pos[0], b.y + pos[1], width, height)
}
