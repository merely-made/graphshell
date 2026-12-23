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
        let mut style = String::with_capacity(192);
        for (before, value, places) in [
            ("transform: translate(", bounds.min.x, 4),
            ("px, ", bounds.min.y, 4),
            ("px) scale(", body.zoom, 6),
            ("); z-index: ", body.depth.trunc(), 0),
            ("; width: ", body.local_side, 4),
            ("px; height: ", body.local_side, 4),
            ("px; border-radius: ", body.corner_radius, 4),
        ] {
            style.push_str(before);
            push_decimal(&mut style, value, places);
        }
        style.push_str("px;");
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

/// Writes `value` with up to `places` decimals. Every node is written on every moving frame,
/// and the standard formatter's search for the shortest exact form is most of that cost.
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
