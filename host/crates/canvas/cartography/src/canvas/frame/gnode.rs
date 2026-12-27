use std::fmt::Write;

use super::bodies::ScreenBody;
use super::labels::{self, UNLABELLED};
use super::*;
use crate::canvas::grammar_view::QUIET;
use crate::canvas::node_looks::marks;

#[derive(Default)]
pub(super) struct ElementUpdates {
    pub hidden: Vec<DomNodeId>,
    pub shown: Vec<(DomNodeId, String, String)>,
    pub captions: Vec<(DomNodeId, String)>,
}

impl Canvas {
    fn gnode_style(&self, item: &ScreenBody, rank: usize) -> String {
        let body = item.body;
        let bounds = item.bounds;
        let mut style = String::with_capacity(192);
        for (before, value, places) in [
            ("transform: translate(", bounds.min.x, 4),
            ("px, ", bounds.min.y, 4),
            ("px) scale(", body.zoom, 6),
            ("); z-index: ", (rank + 1) as f32, 0),
            ("; width: ", body.local_side, 4),
            ("px; height: ", body.local_side, 4),
            ("px; border-radius: ", body.corner_radius, 4),
        ] {
            style.push_str(before);
            push_decimal(&mut style, value, places);
        }
        style.push_str("px;");
        if self.graph_grammar
            && let Some([r, g, b]) = self.grammar_fill(item.marks, item.look.category)
        {
            let _ = write!(style, " background-color: rgb({r}, {g}, {b});");
        }
        style
    }

    fn gnode_class(&self, item: &ScreenBody) -> String {
        let mut class = if self.graph_grammar {
            self.grammar_class(item.marks, item.look.category)
        } else if item.has(marks::SELECTED) {
            "gnode-selected".to_string()
        } else {
            match item.look.state {
                NodeState::Open => "gnode-open",
                NodeState::Closed => "gnode-closed",
                NodeState::Idle => "gnode-idle",
            }
            .to_string()
        };
        class.push_str(match item.body.silhouette {
            NodeShape::RoundedSquare if !self.graph_grammar => " gnode-rounded",
            NodeShape::Circle if !self.graph_grammar => " gnode-circle",
            NodeShape::Diamond => " gnode-diamond",
            NodeShape::Hexagon => " gnode-hexagon",
            _ => "",
        });
        class.push_str(item.look.rung.class());
        if item.has(marks::LABELLED) {
            class = class.replace(QUIET, "");
        } else {
            class.push_str(UNLABELLED);
        }
        class
    }

    pub(super) fn seat_elements(
        &mut self,
        bodies: &[ScreenBody],
        chosen: &[usize],
    ) -> ElementUpdates {
        let keys: Vec<_> = chosen
            .iter()
            .filter_map(|&i| self.map_scene.page(bodies[i].instance))
            .collect();
        self.tier_seat(&keys);
        let mut updates = ElementUpdates::default();
        let mut held = vec![false; self.node_tier.dom.len()];
        for &index in chosen {
            let item = &bodies[index];
            let Some(page) = self.map_scene.page(item.instance) else {
                continue;
            };
            let Some(slot) = self.node_tier.assigner.slot(page) else {
                continue;
            };
            held[slot] = true;
            let (style, class) = (self.gnode_style(item, index), self.gnode_class(item));
            let label = labels::caption_text(&self.map_label(item.instance));
            let element = &mut self.node_tier.dom[slot];
            element.hidden = false;
            updates.shown.push((element.gnode, style, class));
            if element.label != label {
                updates.captions.push((element.caption, label.clone()));
                element.label = label;
            }
        }
        for (element, held) in self.node_tier.dom.iter_mut().zip(held) {
            if !held && !element.hidden {
                updates.hidden.push(element.gnode);
                element.hidden = true;
            }
        }
        updates
    }
}

fn push_decimal(out: &mut String, value: f32, places: u32) {
    use std::fmt::Write;
    if !value.is_finite() || value.abs() > 1e9 {
        let _ = write!(out, "{value}");
        return;
    }
    let unit = 10_u64.pow(places);
    let scaled = (f64::from(value.abs()) * unit as f64).round() as u64;
    if value < 0.0 && scaled > 0 {
        out.push('-');
    }
    let _ = write!(out, "{}", scaled / unit);
    let mut rest = scaled % unit;
    if rest == 0 {
        return;
    }
    out.push('.');
    let mut place = unit / 10;
    while rest > 0 {
        out.push(char::from(b'0' + (rest / place) as u8));
        rest %= place;
        place /= 10;
    }
}

#[cfg(test)]
mod tests {
    use super::push_decimal;

    #[test]
    fn decimals_read_back_within_half_of_the_last_place() {
        for (value, places, text) in [
            (0.0, 4, "0"),
            (-0.00001, 4, "0"),
            (12.5, 4, "12.5"),
            (-1301.0625, 4, "-1301.0625"),
            (0.05, 4, "0.05"),
            (1.0 / 3.0, 6, "0.333333"),
            (9.99999, 4, "10"),
            (-3.0, 0, "-3"),
        ] {
            let mut out = String::new();
            push_decimal(&mut out, value, places);
            assert_eq!(out, text);
        }
        for step in 0..4000_i16 {
            let value = f32::from(step) * 0.731 - 1400.0;
            let mut out = String::new();
            push_decimal(&mut out, value, 4);
            let read: f32 = out.parse().unwrap();
            assert!((read - value).abs() <= 0.0002, "{value} became {out}");
        }
    }
}
