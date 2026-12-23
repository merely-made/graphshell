use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use kernel::graph::NodeKey;
use scenograph::attention::Attention;
use scenograph::suggestion::SuggestionMark;

use super::Canvas;

pub const LINK_QUIET: f32 = 0.22;
pub const SUGGESTION_SCALE: f32 = 0.45;

#[derive(Clone, Debug, Default)]
pub(crate) struct GrammarFrame {
    pub loud: HashSet<NodeKey>,
    pub labelled: HashSet<NodeKey>,
    pub category: Arc<HashMap<NodeKey, usize>>,
}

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

    fn attention_of_key(&self, key: NodeKey) -> Attention {
        self.grammar
            .attention_book()
            .attention_with(&key, self.selected.contains(&key))
    }

    pub(crate) fn grammar_frame(&mut self) -> Option<GrammarFrame> {
        self.grammar_frame_with(None)
    }

    pub(crate) fn grammar_frame_with(
        &mut self,
        hovered: Option<Option<NodeKey>>,
    ) -> Option<GrammarFrame> {
        if !self.graph_grammar {
            return None;
        }
        let forward: HashSet<NodeKey> = self
            .graph
            .nodes()
            .map(|(key, _)| key)
            .filter(|key| self.attention_of_key(*key) == Attention::Forward)
            .collect();
        let hovered = hovered.unwrap_or_else(|| self.pick_at(self.cursor));
        let mut loud = forward.clone();
        loud.extend(hovered);
        let mut labelled = loud.clone();
        if !forward.is_empty() {
            for (_, relation) in self.graph.projected_relations() {
                if forward.contains(&relation.from) {
                    labelled.insert(relation.to);
                }
                if forward.contains(&relation.to) {
                    labelled.insert(relation.from);
                }
            }
        }
        labelled.extend(
            self.graph
                .nodes()
                .map(|(key, _)| key)
                .filter(|key| self.attention_of_key(*key) == Attention::Retained),
        );
        if self.grammar_labels_at_rest {
            labelled.extend(self.graph.nodes().map(|(key, _)| key));
        }
        let category = self.site_categories();
        Some(GrammarFrame {
            loud,
            labelled,
            category,
        })
    }

    pub(super) fn site_categories(&mut self) -> Arc<HashMap<NodeKey, usize>> {
        let key = (
            self.graph.structural_input_key(),
            self.graph.url_grouping_input_key(),
        );
        if let Some((held, categories)) = &self.grammar_categories
            && *held == key
        {
            return Arc::clone(categories);
        }
        let sites = self.channels.sites(&self.graph).clone();
        let mut names: Vec<&String> = sites.values().collect();
        names.sort();
        names.dedup();
        let index: BTreeMap<&String, usize> =
            names.into_iter().enumerate().map(|(i, n)| (n, i)).collect();
        let categories: Arc<HashMap<NodeKey, usize>> = Arc::new(
            sites
                .iter()
                .map(|(key, site)| (*key, index[site]))
                .collect(),
        );
        self.grammar_categories = Some((key, Arc::clone(&categories)));
        categories
    }

    pub(crate) fn grammar_class(&self, key: NodeKey, frame: &GrammarFrame) -> String {
        let attention = self.attention_of_key(key);
        let site = || {
            format!(
                "gnode-site gnode-cat-{}",
                frame.category.get(&key).copied().unwrap_or(0) % self.category_count()
            )
        };
        let mut class = match attention {
            Attention::Forward if self.selected.contains(&key) => "gnode-body".to_string(),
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
        if !frame.labelled.contains(&key) {
            class.push_str(" gnode-quiet");
        }
        class
    }

    pub(crate) fn grammar_fill(&self, key: NodeKey, frame: &GrammarFrame) -> String {
        let attention = self.attention_of_key(key);
        let bare = matches!(
            self.grammar.suggestions.mark,
            SuggestionMark::Dot | SuggestionMark::Ring
        );
        if self.selected.contains(&key) || (attention == Attention::Suggestion && bare) {
            return String::new();
        }
        let (r, g, b) = self.category_rgb(frame.category.get(&key).copied().unwrap_or(0));
        format!(
            " background-color: rgb({}, {}, {});",
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8
        )
    }

    pub(crate) fn grammar_face_scale(&self, key: NodeKey) -> f32 {
        if self.attention_of_key(key) == Attention::Suggestion {
            SUGGESTION_SCALE
        } else {
            1.0
        }
    }
}

pub(crate) fn link_tone(frame: Option<&GrammarFrame>, from: NodeKey, to: NodeKey) -> f32 {
    match frame {
        Some(frame) if !frame.loud.contains(&from) && !frame.loud.contains(&to) => LINK_QUIET,
        _ => 1.0,
    }
}
