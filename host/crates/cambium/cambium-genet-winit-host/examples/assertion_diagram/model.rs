// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use cambium::{GenetCtx, GenetElement, View, el, text};
use cambium_genet_winit_host::Harness;
use taproot::{Selector, matching_classes};

/// Use the same text, wrapping, padding and border during measurement and display.
pub const NODE_CSS: &str = r#"
.diagram-box {
    display: inline-block; box-sizing: border-box; white-space: pre;
    font-family: Arial, sans-serif; line-height: 1.5; text-align: center;
    padding: 15px 30px; border: 1px solid #77909b; border-radius: 5px;
    color: #192f38; background-color: #edf3f4;
}
"#;

pub struct Node {
    pub id: String,
    pub lines: Vec<String>,
    pub rect: [f32; 4],
}

pub struct Edge {
    pub id: String,
    pub label: String,
    pub route: [(f32, f32); 4],
    pub label_at: (f32, f32),
}

pub struct Diagram {
    pub width: u32,
    pub height: u32,
    pub font_px: f32,
    pub nodes: [Node; 2],
    pub edges: Vec<Edge>,
}

// Line breaks exported by Mermaid 0.3.1 for flowchart LR, A -->|cites| B,
// A -->|quotes| B. Each ID below is the graph's recorded assertion handle.
const LABELS: [&str; 2] = [
    "An editorial history of the\nchanges made to this\nunusually long document\ntitle",
    "Source",
];
const ASSERTIONS: [(&str, &str); 2] = [
    ("01a22528dd21-dc40ff8eb71b9d64-0000000000000001", "cites"),
    ("01a22528dd2c-dc40ff8eb71b9d64-0000000000000002", "quotes"),
];

fn measurement_view(px: &f32) -> impl View<f32, (), GenetCtx, Element = GenetElement> + use<> {
    let labels: Vec<_> = LABELS
        .into_iter()
        .map(|label| el("span", text(label)).attr("class", "diagram-box"))
        .collect();
    el("div", labels).attr("style", format!("font-size:{px}px"))
}

fn measure(font_px: f32) -> [(f32, f32); 2] {
    let mut host = Harness::new(NODE_CSS, font_px, measurement_view);
    host.layout_at(2048., 1024.);
    let dom = host.runner().dom();
    let ids = matching_classes(&dom.borrow(), &Selector::class("diagram-box"));
    let [a, b] = ids.as_slice() else {
        panic!("expected two measured diagram nodes")
    };
    [a, b].map(|id| {
        let (_, _, width, height) = host.painted_rect(*id).expect("measured Genet border box");
        (width, height)
    })
}

impl Diagram {
    pub fn new(font_px: f32) -> Self {
        Self::place(font_px, measure(font_px), ASSERTIONS)
    }

    /// A single left-to-right pair with two parallel assertions. The native
    /// border boxes determine both node placement and the connector ports.
    fn place(font_px: f32, sizes: [(f32, f32); 2], assertions: [(&str, &str); 2]) -> Self {
        let pad = 24.;
        let gap = 148.;
        let center_y = pad + sizes[0].1.max(sizes[1].1) / 2.;
        let left_port = pad + sizes[0].0;
        let right_port = left_port + gap;
        let nodes = [0, 1].map(|i| {
            let (w, h) = sizes[i];
            let x = [pad, right_port][i];
            Node {
                id: ["A", "B"][i].into(),
                lines: LABELS[i].lines().map(str::to_owned).collect(),
                rect: [x, center_y - h / 2., w, h],
            }
        });
        let edges = assertions
            .iter()
            .enumerate()
            .map(|(i, &(id, label))| {
                // The two ports lie at the quarters of the shorter box's height.
                let y = center_y + (i as f32 - 0.5) * sizes[0].1.min(sizes[1].1) / 2.;
                Edge {
                    id: id.into(),
                    label: label.into(),
                    route: [
                        (pad + sizes[0].0 / 2., center_y),
                        (left_port, y),
                        (right_port, y),
                        (right_port + sizes[1].0 / 2., center_y),
                    ],
                    label_at: ((left_port + right_port) / 2., y),
                }
            })
            .collect();
        Self {
            width: (right_port + sizes[1].0 + pad).ceil() as u32,
            height: (2. * center_y).ceil() as u32,
            font_px,
            nodes,
            edges,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_carries_the_given_handles_even_with_identical_captions() {
        let input = [("second", "cites"), ("first", "cites")];
        let narrow = Diagram::place(14., [(200., 110.), (80., 54.)], input);
        let wide = Diagram::place(14., [(270., 110.), (80., 54.)], input);
        for (i, (id, _)) in input.iter().enumerate() {
            assert_eq!(&wide.edges[i].id, id);
            for port in [1, 2] {
                assert_eq!(
                    wide.edges[i].route[port].0 - narrow.edges[i].route[port].0,
                    70.
                );
            }
        }
        assert_ne!(wide.edges[0].route[1].1, wide.edges[1].route[1].1);
    }
}
