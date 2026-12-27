use kernel::graph::{GraphInputKey, NodeKey};
use scenograph::attention::Attention;
use scenograph::presentation::Body;

use super::grammar_view::SUGGESTION_SCALE;
use super::node_billboard::Solid;
use super::{Canvas, NodeShape, NodeState};
use crate::signals::ImportanceMetric;

pub(crate) mod marks {
    use scenograph::attention::Attention;

    pub const SELECTED: u16 = 1;
    pub const PINNED: u16 = 1 << 1;
    pub const KEPT: u16 = 1 << 2;
    pub const RETAINED: u16 = 1 << 3;
    pub const SUGGESTED: u16 = 1 << 4;
    pub const NEAR: u16 = 1 << 5;
    pub const HELD: u16 = 1 << 6;
    pub const HOVERED: u16 = 1 << 7;
    pub const LABELLED: u16 = 1 << 8;
    pub const SEATED: u16 = 1 << 9;
    pub const ROUTE: u16 = 1 << 10;

    pub const FORWARD: u16 = SELECTED | KEPT;
    pub const LOUD: u16 = FORWARD | HOVERED;
    pub const FIRST: u16 = SELECTED | PINNED | KEPT | HOVERED | ROUTE;

    pub fn attention(marks: u16) -> Attention {
        if marks & FORWARD != 0 {
            Attention::Forward
        } else if marks & RETAINED != 0 {
            Attention::Retained
        } else if marks & SUGGESTED != 0 {
            Attention::Suggestion
        } else {
            Attention::Ambient
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rung {
    Glyph,
    Card,
    LivePane,
}

impl Rung {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Self::Glyph => " gnode-representation-glyph",
            Self::Card => " gnode-representation-card",
            Self::LivePane => " gnode-representation-live-pane",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Corner {
    Sharp,
    AtMost(f32),
    Round,
    Grammar,
}

impl Corner {
    pub(crate) fn radius(self, side: f32, attention: Attention) -> f32 {
        let half = side * 0.5;
        match self {
            Self::Sharp => 0.0,
            Self::AtMost(radius) => radius.min(half),
            Self::Round => half,
            Self::Grammar => match attention {
                Attention::Forward | Attention::Suggestion => half,
                _ => 2.0_f32.min(half),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NodeLook {
    pub side: f32,
    pub height: f32,
    pub shape: NodeShape,
    pub corner: Corner,
    pub rung: Rung,
    pub state: NodeState,
    pub category: u32,
}

impl NodeLook {
    pub(crate) fn solid(&self, grammar: bool, attention: Attention) -> Solid {
        let scale = if grammar && attention == Attention::Suggestion {
            SUGGESTION_SCALE
        } else {
            1.0
        };
        let side = self.side * scale;
        Solid {
            side,
            height: self.height,
            shape: self.shape,
            corner_radius: self.corner.radius(side, attention),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LookKey {
    structure: (GraphInputKey, usize),
    sites: GraphInputKey,
    maps: [u64; 7],
    channels: [u64; 2],
    settings: [bool; 5],
    metric: ImportanceMetric,
}

const MANY_PAGES: usize = 256;
const MANY_EDITS: usize = 4096;

#[derive(Default)]
pub(crate) struct LookTable {
    key: Option<LookKey>,
    rows: Vec<Option<NodeLook>>,
    edited: Vec<u32>,
    ranked: u64,
    marks: Vec<u16>,
    marked: Vec<u32>,
    builds: u64,
}

impl LookTable {
    pub(crate) fn look(&self, key: NodeKey) -> Option<&NodeLook> {
        self.rows.get(key.index())?.as_ref()
    }

    pub(crate) fn marks(&self, key: NodeKey) -> u16 {
        self.marks.get(key.index()).copied().unwrap_or(0)
    }

    pub(crate) fn builds(&self) -> u64 {
        self.builds
    }

    pub(crate) fn edited(&self) -> &[u32] {
        &self.edited
    }

    fn rebuilt(&mut self) {
        self.builds += 1;
        self.edited.clear();
    }

    pub(crate) fn rows(&self) -> &[Option<NodeLook>] {
        &self.rows
    }

    pub(crate) fn marks_at(&self, index: usize) -> u16 {
        self.marks.get(index).copied().unwrap_or(0)
    }

    pub(crate) fn marked(&self) -> &[u32] {
        &self.marked
    }

    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    fn clear_marks(&mut self) {
        self.marks.resize(self.rows.len(), 0);
        for index in self.marked.drain(..) {
            if let Some(slot) = self.marks.get_mut(index as usize) {
                *slot = 0;
            }
        }
    }

    pub(crate) fn mark(&mut self, key: NodeKey, bits: u16) {
        let index = key.index();
        if !self.rows.get(index).is_some_and(Option::is_some) {
            return;
        }
        if self.marks[index] == 0 {
            self.marked.push(index as u32);
        }
        self.marks[index] |= bits;
    }
}

impl Canvas {
    fn look_key(&self) -> LookKey {
        let runs = self.channels.runs();
        LookKey {
            structure: (self.graph.structural_input_key(), self.graph.node_count()),
            sites: self.graph.url_grouping_input_key(),
            maps: [
                self.node_states.edits(),
                self.node_shapes.edits(),
                self.node_sizes.edits(),
                self.node_rule_representations.edits(),
                self.node_rule_marks.edits(),
                self.projection_representations.edits(),
                self.projection_marks.edits(),
            ],
            channels: [runs.importance, runs.recency],
            settings: [
                self.graph_grammar,
                self.size_by_degree,
                self.size_by_importance,
                self.size_by_recency,
                self.height_by_degree,
            ],
            metric: self.importance_metric,
        }
    }

    pub(crate) fn fresh_looks(&self) -> Option<&LookTable> {
        (self.looks.key == Some(self.look_key())).then_some(&self.looks)
    }

    pub(crate) fn node_look(&self, key: NodeKey) -> NodeLook {
        NodeLook {
            side: self.node_size(key),
            height: self.node_height(key),
            shape: self.node_shape(key),
            corner: self.node_corner(key),
            rung: self.node_rung(key),
            state: self
                .node_states
                .get(&key)
                .copied()
                .unwrap_or(NodeState::Idle),
            category: self.site_category(key),
        }
    }

    fn site_category(&self, key: NodeKey) -> u32 {
        let rank = self.graph_grammar.then(|| self.sites.rank(key));
        rank.flatten().unwrap_or(0)
    }

    pub(crate) fn node_corner(&self, key: NodeKey) -> Corner {
        let shape = self.node_shape(key);
        if shape.outline().is_some() {
            return Corner::Sharp;
        }
        let mark_body = matches!(
            self.requested_node_mark(key).map(|mark| mark.body),
            Some(Body::Silhouette(_)),
        );
        if !mark_body {
            if self.graph_grammar {
                return Corner::Grammar;
            }
            if self.node_rung(key) == Rung::Glyph {
                return Corner::Round;
            }
        }
        match shape {
            NodeShape::RoundedSquare => Corner::AtMost(9.0),
            NodeShape::Circle => Corner::Round,
            NodeShape::Square | NodeShape::Diamond | NodeShape::Hexagon => Corner::Sharp,
        }
    }

    pub(crate) fn node_rung(&self, key: NodeKey) -> Rung {
        let member = self.member_of(key);
        let requested = member
            .and_then(|id| {
                self.node_rule_representations
                    .get(&id)
                    .or_else(|| self.node_rule_marks.get(&id).map(|mark| &mark.detail))
            })
            .or_else(|| self.projection_representation(key));
        match requested {
            Some(sceno::Representation::Glyph) => Rung::Glyph,
            Some(sceno::Representation::LivePane) => Rung::LivePane,
            _ => Rung::Card,
        }
    }

    pub(crate) fn refresh_looks(&mut self) {
        let key = self.look_key();
        if self.looks.key != Some(key) {
            if self.graph_grammar {
                self.sites.refresh(&self.graph);
            }
            match self.pages_to_look_at(key) {
                Some(pages) => self.patch_looks(&pages),
                None => self.read_looks(),
            }
            self.looks.key = Some(key);
        }
        match self.places.refresh(self.looks.rows.len(), &self.view) {
            Some(arrived) => self.looks.edited.extend(arrived),
            None => self.looks.rebuilt(),
        }
        if self.looks.edited.len() > MANY_EDITS {
            self.looks.rebuilt();
        }
        self.refresh_marks();
    }

    fn pages_to_look_at(&self, key: LookKey) -> Option<Vec<NodeKey>> {
        let held = self.looks.key?;
        let only_the_graph = LookKey {
            structure: key.structure,
            sites: key.sites,
            ..held
        };
        if only_the_graph != key {
            return None;
        }
        let mut pages = self.graph.changes_since(held.structure.0)?.touched();
        pages.extend(self.graph.changes_since(held.sites)?.pages);
        (pages.len() <= MANY_PAGES).then_some(pages)
    }

    fn patch_looks(&mut self, pages: &[NodeKey]) {
        for &page in pages {
            let look = self.graph.get_node(page).map(|_| self.node_look(page));
            let row = page.index();
            if self.looks.rows.len() <= row {
                self.looks.rows.resize(row + 1, None);
            }
            if self.looks.rows[row] == look {
                continue;
            }
            if self.looks.rows[row].is_some() != look.is_some() {
                self.places.forget_row(row);
            }
            self.looks.rows[row] = look;
            self.looks.edited.push(row as u32);
        }
        if self.looks.ranked == self.sites.revision() {
            return;
        }
        let mut rows = std::mem::take(&mut self.looks.rows);
        for (row, look) in rows.iter_mut().enumerate() {
            if let Some(look) = look {
                look.category = self.site_category(NodeKey::new(row));
            }
        }
        self.looks.rows = rows;
        self.looks.ranked = self.sites.revision();
        self.looks.rebuilt();
    }

    fn read_looks(&mut self) {
        let mut rows = std::mem::take(&mut self.looks.rows);
        rows.clear();
        for (page, _) in self.graph.nodes() {
            let row = page.index();
            if rows.len() <= row {
                rows.resize(row + 1, None);
            }
            rows[row] = Some(self.node_look(page));
        }
        self.places.forget();
        self.looks.rows = rows;
        self.looks.ranked = self.sites.revision();
        self.looks.rebuilt();
    }

    fn refresh_marks(&mut self) {
        let route = self.route_keys();
        let Self {
            looks,
            graph,
            selected,
            pinned_nodes,
            grammar,
            node_tier,
            graph_grammar,
            ..
        } = self;
        looks.clear_marks();
        for key in route {
            looks.mark(key, marks::ROUTE);
        }
        let book = grammar.attention_book();
        for &key in selected.iter() {
            looks.mark(key, marks::SELECTED);
        }
        for &key in pinned_nodes.iter() {
            looks.mark(key, marks::PINNED);
        }
        for &key in book.foreground_pins() {
            looks.mark(key, marks::KEPT);
        }
        for &key in book.retained().iter().chain(book.selected()) {
            looks.mark(key, marks::RETAINED);
        }
        for &key in book.suggested() {
            looks.mark(key, marks::SUGGESTED);
        }
        if *graph_grammar {
            for &key in selected.iter().chain(book.foreground_pins()) {
                for neighbour in graph.projected_neighbors(key) {
                    looks.mark(neighbour, marks::NEAR);
                }
            }
        }
        for (key, _) in node_tier.assigner.holders() {
            looks.mark(key, marks::HELD);
        }
    }
}

#[cfg(test)]
#[path = "node_looks_tests.rs"]
mod tests;
