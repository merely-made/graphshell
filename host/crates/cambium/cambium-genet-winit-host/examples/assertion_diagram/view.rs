// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use cambium::{
    GRAPH_CANVAS_SWATCH_CSS, GenetCtx, GenetElement, GraphCanvasEvent, GraphCanvasNode,
    GraphCanvasRelation, GraphCanvasSubgraph, GraphCanvasSwatch, View, button, el, graph_canvas,
};
use sceno::LinkMarks;
use sprigging::{ColorF, GraphCanvas};

use super::State;
use super::model::{Diagram, NODE_CSS};

#[path = "paired_view.rs"]
mod paired_view;

pub use paired_view::paired;

pub const LEAF_KEY: u64 = 1;

pub fn stylesheet() -> String {
    [
        GRAPH_CANVAS_SWATCH_CSS,
        NODE_CSS,
        DIAGRAM_CSS,
        paired_view::PAIRED_CSS,
    ]
    .join("\n")
}

const DIAGRAM_CSS: &str = r#"
.diagram-app {
    box-sizing: border-box;
    min-height: 100vh;
    padding: 22px;
    background-color: #eef2f3;
    color: #172a33;
    font-family: Arial, sans-serif;
    font-size: 15px;
}
.diagram-app h1 {
    margin: 0 0 16px;
    font-size: 24px;
}
.assertion-diagram {
    position: relative;
}
.assertion-diagram .graph-canvas-swatch {
    border: 0;
    border-radius: 8px;
    background-color: #fff;
    box-shadow: inset 0 0 0 1px #becbd0;
}
.assertion-diagram .graph-canvas-swatch-targets {
    display: none;
}
.assertion-diagram .graph-canvas-swatch-relation {
    color: #175d74;
}
.assertion-diagram .diagram-box {
    position: absolute;
    border-color: #879eaa;
    background-color: #e6eef1;
    border-radius: 6px;
    pointer-events: none;
}
.diagram-edge-label {
    position: absolute;
    z-index: 1;
    transform: translate(-50%, -50%);
    background-color: #fff;
    border: 1px solid #879eaa;
    border-radius: 12px;
    padding: 2px 9px;
    line-height: 1.2;
    pointer-events: none;
    white-space: nowrap;
}
.diagram-edge-label.selected {
    color: #fff;
    background-color: #175d74;
    border-color: #175d74;
}
.diagram-tools {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-top: 12px;
}
.diagram-tools [role="status"] {
    font-family: Consolas, monospace;
    font-size: 12px;
}
.diagram-tools button {
    background-color: #fff;
    color: #172a33;
    border: 1px solid #879eaa;
    border-radius: 4px;
    padding: 6px 10px;
    white-space: nowrap;
    flex-shrink: 0;
    cursor: pointer;
}
"#;

fn swatch(diagram: &Diagram, selected: Option<&str>) -> GraphCanvasSwatch<String, ()> {
    let mut swatch = GraphCanvasSwatch::new(
        LEAF_KEY,
        GraphCanvasSubgraph {
            nodes: Vec::new(),
            edges: Vec::new(),
        },
    )
    .with_size(diagram.width, diagram.height)
    .with_label("Assertions between the two resources")
    .with_expand(false);
    swatch.node_radius = 0.0;
    swatch.edge_width = 1.5;

    for node in &diagram.nodes {
        let [x, y, width, height] = node.rect;
        let position = swatch.graph_position_at((x + width / 2.0, y + height / 2.0));
        swatch.graph.nodes.push(GraphCanvasNode {
            id: node.id.clone(),
            kind: (),
            position,
            label: node.lines.join(" "),
            key: None,
        });
        swatch = swatch.with_node_footprint(node.id.clone(), width, height);
    }

    let [from, to] = &diagram.nodes;
    let relations = diagram
        .edges
        .iter()
        .map(|edge| GraphCanvasRelation {
            id: edge.id.clone(),
            link_key: None,
            marks: LinkMarks {
                forward: true,
                ..LinkMarks::default()
            },
            strength: 1.0,
            from: from.id.clone(),
            to: to.id.clone(),
            kind: edge.label.clone(),
            label: edge.id.clone(),
            route: edge
                .route
                .iter()
                .map(|&point| swatch.graph_position_at(point))
                .collect(),
            visible: true,
            emphasized: selected == Some(edge.id.as_str()),
        })
        .collect();
    swatch.with_relations(relations)
}

pub fn paint_leaf(state: &State) -> GraphCanvas {
    let mut leaf = swatch(&state.diagram, state.selected.as_deref()).paint_leaf(|()| ColorF {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    });
    leaf.edge_color = ColorF {
        r: 0.29,
        g: 0.43,
        b: 0.49,
        a: 1.0,
    };
    leaf.selection_color = ColorF {
        r: 0.09,
        g: 0.36,
        b: 0.45,
        a: 1.0,
    };
    leaf
}

fn chart(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let diagram = &state.diagram;
    let selected = state.selected.as_deref();
    let swatch = swatch(diagram, selected);
    let canvas = graph_canvas(&swatch, |state: &mut State, event| {
        if let GraphCanvasEvent::RelationActivate(id) = event {
            state.open_wire(id);
        }
    });
    let nodes: Vec<_> = diagram
        .nodes
        .iter()
        .map(|node| {
            let rect = swatch
                .projected_node_footprint(&node.id)
                .expect("every diagram node has a swatch footprint");
            el::<_, State, ()>("div", node.lines.join("\n"))
                .attr("class", "diagram-box")
                .attr("data-key", node.id.clone())
                .attr(
                    "style",
                    format!(
                        "left:{}px;top:{}px;width:{}px;height:{}px;font-size:{}px;",
                        rect.left, rect.top, rect.width, rect.height, diagram.font_px
                    ),
                )
        })
        .collect();
    let labels: Vec<_> = diagram
        .edges
        .iter()
        .map(|edge| {
            let (x, y) = edge.label_at;
            let class = if selected == Some(edge.id.as_str()) {
                "diagram-edge-label selected"
            } else {
                "diagram-edge-label"
            };
            el::<_, State, ()>("span", edge.label.clone())
                .attr("class", class)
                .attr("aria-hidden", "true")
                .attr("style", format!("left:{x}px;top:{y}px;"))
        })
        .collect();

    el("div", (canvas, nodes, labels))
        .attr("class", "assertion-diagram")
        .attr("data-key", "assertion-diagram")
        .attr(
            "style",
            format!("width:{}px;height:{}px;", diagram.width, diagram.height),
        )
}

fn wire_selection(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let selected = state.selected.as_deref();
    el(
        "div",
        (
            el(
                "span",
                state
                    .diagram
                    .edges
                    .iter()
                    .find(|edge| Some(edge.id.as_str()) == selected)
                    .map_or_else(
                        || "Select a connection".to_string(),
                        |edge| format!("{}  {}", edge.label, edge.id),
                    ),
            )
            .attr("role", "status")
            .attr("data-key", "selected-assertion"),
            button("Clear selection", |state: &mut State, _| state.clear_wire())
                .attr("type", "button")
                .attr("aria-label", "Clear wire selection")
                .attr("data-key", "clear-assertion"),
        ),
    )
    .attr("class", "diagram-tools")
}

pub fn view(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    el(
        "main",
        (
            el("h1", "Assertion diagram"),
            chart(state),
            wire_selection(state),
        ),
    )
    .attr("class", "diagram-app")
}
