use kernel::graph::NodeKey;
use scenograph::attention::Attention;
use scenograph::suggestion::SuggestionMark;

use super::Canvas;
use super::node_looks::marks;

pub(crate) const QUIET: &str = " gnode-quiet";
pub const LINK_QUIET: f32 = 0.22;
pub const SUGGESTION_SCALE: f32 = 0.45;

impl Canvas {
    pub fn set_graph_grammar(&mut self, on: bool) {
        self.graph_grammar = on;
    }

    pub fn graph_grammar(&self) -> bool {
        self.graph_grammar
    }

    pub fn set_grammar_labels_at_rest(&mut self, on: bool) {
        self.grammar_labels_at_rest = on;
    }

    pub fn grammar_labels_at_rest(&self) -> bool {
        self.grammar_labels_at_rest
    }

    pub fn set_category_colors(&mut self, colors: impl IntoIterator<Item = [u8; 3]>) {
        self.category_colors = colors.into_iter().collect();
    }

    pub fn category_count(&self) -> usize {
        match self.category_colors.len() {
            0 => super::build::CATEGORY_PALETTE.len(),
            n => n,
        }
    }

    pub(crate) fn category_rgb(&self, index: usize) -> (f32, f32, f32) {
        match self.category_colors.get(index % self.category_count()) {
            Some([r, g, b]) => (
                f32::from(*r) / 255.0,
                f32::from(*g) / 255.0,
                f32::from(*b) / 255.0,
            ),
            None => super::build::CATEGORY_PALETTE[index % super::build::CATEGORY_PALETTE.len()],
        }
    }

    pub(crate) fn attention_of_key(&self, key: NodeKey) -> Attention {
        self.grammar
            .attention_book()
            .attention_with(&key, self.selected.contains(&key))
    }

    pub(crate) fn grammar_labels(&self, marked: u16) -> bool {
        !self.graph_grammar
            || self.grammar_labels_at_rest
            || marked & (marks::LOUD | marks::NEAR | marks::RETAINED | marks::ROUTE) != 0
    }

    pub(crate) fn grammar_class(&self, marked: u16, category: u32) -> String {
        let attention = marks::attention(marked);
        let site = || {
            format!(
                "gnode-site gnode-cat-{}",
                category as usize % self.category_count()
            )
        };
        let mut class = match attention {
            Attention::Forward if marked & marks::SELECTED != 0 => "gnode-body".to_string(),
            Attention::Forward => format!("{} gnode-kept", site()),
            _ => site(),
        };
        match attention {
            Attention::Retained => class.push_str(" gnode-retained"),
            Attention::Suggestion => {
                class.push_str(" gnode-suggestion gnode-mark-");
                class.push_str(self.grammar.suggestions.mark.id());
            },
            _ => {},
        }
        if !self.grammar_labels(marked) {
            class.push_str(QUIET);
        }
        class
    }

    pub(crate) fn grammar_fill(&self, marked: u16, category: u32) -> Option<[u8; 3]> {
        let bare = matches!(
            self.grammar.suggestions.mark,
            SuggestionMark::Dot | SuggestionMark::Ring
        );
        if marked & marks::SELECTED != 0
            || (marks::attention(marked) == Attention::Suggestion && bare)
        {
            return None;
        }
        let (r, g, b) = self.category_rgb(category as usize);
        Some([r, g, b].map(|part| (part * 255.0).round() as u8))
    }

    pub(crate) fn link_tone(&self, from: NodeKey, to: NodeKey) -> f32 {
        let loud = |key| self.looks.marks(key) & marks::LOUD != 0;
        if self.graph_grammar && !loud(from) && !loud(to) {
            LINK_QUIET
        } else {
            1.0
        }
    }
}
