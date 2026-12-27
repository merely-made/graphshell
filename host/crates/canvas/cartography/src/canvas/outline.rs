use kernel::graph::{GraphInputKey, NodeKey};

use super::Canvas;
use super::node_places::Places;

#[derive(Default)]
pub struct MapOutline {
    read_from: Option<(GraphInputKey, [u64; 3])>,
    places: Places,
    rows: usize,
    links: Vec<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineChange {
    Nothing,
    Places,
    Pages,
}

impl MapOutline {
    pub fn places(&self) -> impl ExactSizeIterator<Item = Option<(f32, f32)>> {
        let placed = |at: &euclid::default::Point2D<f32>| (!at.x.is_nan()).then_some((at.x, at.y));
        self.places.rows().iter().map(placed)
    }

    pub fn place(&self, page: NodeKey) -> Option<(f32, f32)> {
        self.places.get(page).map(|at| (at.x, at.y))
    }

    pub fn links(&self) -> &[(u32, u32)] {
        &self.links
    }
}

impl Canvas {
    pub fn outline(&self, held: &mut MapOutline) -> OutlineChange {
        let read_from = (self.graph.structural_input_key(), self.hide_edits());
        let relinked = held.read_from.replace(read_from) != Some(read_from);
        if relinked {
            let row = |page: NodeKey| page.index() as u32;
            let pages = self.graph.nodes().map(|(page, _)| page.index() + 1);
            held.rows = pages.max().unwrap_or(0);
            held.places.forget();
            held.links.clear();
            held.links.extend(
                self.held_links()
                    .pairs()
                    .filter(|(from, to)| from != to)
                    .map(|(from, to)| (row(from), row(to))),
            );
        }
        let before = held.places.revision();
        held.places.refresh(held.rows, &self.view);
        match (relinked, held.places.revision() != before) {
            (true, _) => OutlineChange::Pages,
            (false, true) => OutlineChange::Places,
            (false, false) => OutlineChange::Nothing,
        }
    }

    pub fn first_selected(&self) -> Option<NodeKey> {
        self.first_selected
            .filter(|page| self.selected.contains(page))
            .or_else(|| self.selected.iter().min().copied())
    }
}
