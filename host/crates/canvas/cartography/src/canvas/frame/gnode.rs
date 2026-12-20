use super::*;
use crate::canvas::grammar_view::GrammarFrame;

impl Canvas {
    pub(super) fn gnode_presentation(
        &self,
        key: NodeKey,
        pos: PortablePoint,
        grammar: &Option<GrammarFrame>,
    ) -> Option<(String, String)> {
        let body = self.node_billboard_at(key, pos)?;
        let bounds = body.screen_rect();
        let mut style = format!(
            "transform: translate({}px, {}px) scale({}); z-index: {}; width: {}px; height: {}px; border-radius: {}px;",
            bounds.min.x,
            bounds.min.y,
            body.zoom,
            body.depth as i32,
            body.local_side,
            body.local_side,
            body.corner_radius,
        );
        if let Some(frame) = grammar {
            style.push_str(&self.grammar_fill(key, frame));
        }
        let state_class = if self.selected.contains(&key) {
            "gnode-selected"
        } else {
            match self.node_states.get(&key) {
                Some(NodeState::Open) => "gnode-open",
                Some(NodeState::Closed) => "gnode-closed",
                _ => "gnode-idle",
            }
        };
        let shape_class = match body.silhouette {
            NodeShape::RoundedSquare if grammar.is_none() => " gnode-rounded",
            NodeShape::Circle if grammar.is_none() => " gnode-circle",
            NodeShape::Diamond => " gnode-diamond",
            NodeShape::Hexagon => " gnode-hexagon",
            _ => "",
        };
        let representation_class = self.node_representation_class(key);
        let class = match grammar {
            Some(frame) => {
                format!(
                    "{}{shape_class}{representation_class}",
                    self.grammar_class(key, frame)
                )
            },
            None => format!("{state_class}{shape_class}{representation_class}"),
        };
        Some((style, class))
    }
}
