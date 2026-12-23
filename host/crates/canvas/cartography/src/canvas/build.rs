use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kernel::geometry::PortablePoint;
use kernel::graph::RelationClaim;
use kernel::graph::apply::{self as graph_apply};
use kernel::graph::{FieldExtent, FieldId, Graph, NodeKey};
use layout_dom_api::{LayoutDom, LayoutDomMut, LocalName, Namespace, QualName};
use paint_list_api::{
    ColorF, CommonPlacement, DashPattern, ExtendMode, GradientStop, LayoutPoint, LayoutRect,
    LayoutSize, PaintCmd, PathCommand, PathData, RadialGradientItem, RadialGradientPayload,
    RectItem, StrokeCap, StrokeItem, StrokeJoin,
};
use seiche::LayoutView;

use crate::canvas::scene_paint::ScenePaintStyle;
use crate::signals::{BridgeNodes, ClusterSet};
use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};

use crate::canvas::NodeShape;
use crate::canvas::palette;

const GNODE_BOX: &str = "position: absolute; left: 0; top: 0; width: 36px; height: 36px; box-sizing: border-box; \
     font-size: 15px; transform-origin: 0 0;";

fn build_node_sheet() -> Vec<String> {
    let mut sheet = vec![
        "div { display: block; }".to_string(),
        format!(
            ".stage {{ position: relative; {} }}",
            palette::custom_property_declarations()
        ),
        format!(
            ".gnode {{ {GNODE_BOX} background-color: var(--node-idle-bg); color: var(--node-idle-fg); }}"
        ),
        format!(
            ".gnode-selected {{ {GNODE_BOX} background-color: var(--node-selected-bg); color: var(--node-selected-fg); }}"
        ),
        format!(
            ".gnode-open {{ {GNODE_BOX} background-color: var(--node-open-bg); color: var(--node-open-fg); }}"
        ),
        format!(
            ".gnode-closed {{ {GNODE_BOX} background-color: var(--node-closed-bg); color: var(--node-closed-fg); }}"
        ),
        format!(
            ".gnode-idle {{ {GNODE_BOX} background-color: var(--node-idle-bg); color: var(--node-idle-fg); }}"
        ),
        ".gnode-representation-glyph .gcaption { display: none; }".to_string(),
        ".gnode-representation-live-pane { box-shadow: 0 0 0 3px var(--node-caption-fg), 0 0 16px var(--node-caption-fg); }".to_string(),
        ".gnode-representation-live-pane .gcaption { font-weight: 700; }".to_string(),
        format!(
            ".gnode-body {{ {GNODE_BOX} background-color: var(--node-selected-bg); \
             color: var(--node-selected-fg); box-shadow: 0 0 0 2px var(--node-caption-fg), 0 4px 10px rgba(0, 0, 0, 0.35); }}"
        ),
        format!(".gnode-site {{ {GNODE_BOX} color: rgb(20, 22, 30); }}"),
        ".gnode-kept { box-shadow: 0 4px 10px rgba(0, 0, 0, 0.35); }".to_string(),
        ".gnode-retained { border-bottom: 2px solid var(--node-caption-fg); }".to_string(),
        ".gnode-suggestion { opacity: 0.6; }".to_string(),
        ".gnode-quiet .gcaption { display: none; }".to_string(),
        ".gnode-mark-dot { background-color: var(--node-caption-fg); }".to_string(),
        ".gnode-mark-ring { background-color: transparent; border: 2px solid var(--node-caption-fg); }"
            .to_string(),
        ".gnode-mark-word .gcaption { display: block; }".to_string(),
        ".gcaption { position: absolute; top: 100%; margin-top: 2px; left: 50%; width: 180px; \
            margin-left: -90px; z-index: 0; transform: scale(1); transform-origin: 50% 0; text-align: center; white-space: nowrap; overflow: hidden; \
            color: var(--node-caption-fg); font-size: 14px; line-height: 18px; }"
            .to_string(),
        ".gnode-unlabelled .gcaption { visibility: hidden; }".to_string(),
        ".gbadge { position: absolute; left: 0; top: 0; height: 18px; padding: 0 6px; \
            border-radius: 9px; font-size: 12px; line-height: 18px; white-space: nowrap; \
            background-color: var(--node-selected-bg); color: var(--node-selected-fg); }"
            .to_string(),
    ];
    for (class, shape) in [
        ("gnode-diamond", NodeShape::Diamond),
        ("gnode-hexagon", NodeShape::Hexagon),
    ] {
        let outline = shape.outline().expect("a polygonal silhouette");
        let points: Vec<String> = outline
            .iter()
            .map(|(x, y)| format!("{}% {}%", (x + 0.5) * 100.0, (y + 0.5) * 100.0))
            .collect();
        sheet.push(format!(
            ".{class} {{ clip-path: polygon({}); }}",
            points.join(", ")
        ));
    }
    sheet.extend(CATEGORY_PALETTE.iter().enumerate().map(|(i, (r, g, b))| {
        format!(
            ".gnode-cat-{i} {{ background-color: rgb({}, {}, {}); }}",
            (r * 255.0).round(),
            (g * 255.0).round(),
            (b * 255.0).round()
        )
    }));
    sheet
}

static NODE_SHEET_STRINGS: LazyLock<Vec<String>> = LazyLock::new(build_node_sheet);

pub(crate) static NODE_SHEET: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| NODE_SHEET_STRINGS.iter().map(String::as_str).collect());

pub(crate) fn sample_graph() -> Graph {
    let mut graph = Graph::new();
    let count = 12usize;
    let radius = 220.0_f32;
    let mut keys = Vec::with_capacity(count);
    for i in 0..count {
        let theta = (i as f32) / (count as f32) * std::f32::consts::TAU;
        let pos = PortablePoint::new(radius * theta.cos(), radius * theta.sin());
        let key = graph_apply::add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(i as u128 + 1)),
            format!("mere://node/{i}"),
            pos,
        );
        keys.push(key);
    }
    for i in 0..count {
        let _ =
            graph_apply::assert_relation(&mut graph, keys[i], keys[(i + 1) % count], hyperlink());
    }
    for i in (2..count).step_by(3) {
        let _ = graph_apply::assert_relation(&mut graph, keys[0], keys[i], hyperlink());
    }
    graph
}

pub(crate) fn hyperlink() -> RelationClaim {
    RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK)
}

pub(crate) fn dedup_edges(graph: &Graph) -> Vec<(NodeKey, NodeKey)> {
    let mut seen = HashSet::new();
    graph
        .projected_relations()
        .filter_map(|(_, r)| {
            let pair = if r.from <= r.to {
                (r.from, r.to)
            } else {
                (r.to, r.from)
            };
            seen.insert(pair).then_some((r.from, r.to))
        })
        .collect()
}

pub(crate) fn dedup_edges_weighted(graph: &Graph) -> Vec<(NodeKey, NodeKey, u32)> {
    let mut index: HashMap<(NodeKey, NodeKey), usize> = HashMap::new();
    let mut edges: Vec<(NodeKey, NodeKey, u32)> = Vec::new();
    for (_, r) in graph.projected_relations() {
        let pair = if r.from <= r.to {
            (r.from, r.to)
        } else {
            (r.to, r.from)
        };
        let is_statement = !r.kind.is_traversal();
        match index.get(&pair) {
            Some(&i) => {
                if is_statement {
                    edges[i].2 += 1;
                }
            },
            None => {
                index.insert(pair, edges.len());
                edges.push((r.from, r.to, u32::from(is_statement)));
            },
        }
    }
    for e in &mut edges {
        if e.2 == 0 {
            e.2 = 1;
        }
    }
    edges
}

pub(crate) fn build_pool_dom(
    graph: &Graph,
) -> (ScriptedDom, HashMap<NodeKey, DomNodeId>, DomNodeId) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();

    let stage = dom.create_element(qual("div"));
    dom.set_attribute(stage, qual("class"), "stage");
    dom.set_attribute(stage, qual("style"), &stage_style(None));
    dom.append_child(root, stage);

    let mut gnode_of = HashMap::new();
    for (key, _node) in graph.nodes() {
        let gnode = create_gnode(&mut dom, &graph.node_display_label(key), "");
        dom.append_child(stage, gnode);
        gnode_of.insert(key, gnode);
    }
    (dom, gnode_of, stage)
}

fn create_gnode(dom: &mut ScriptedDom, label: &str, caption_style: &str) -> DomNodeId {
    let gnode = dom.create_element(qual("div"));
    dom.set_attribute(gnode, qual("class"), "gnode");
    dom.set_attribute(gnode, qual("style"), "transform: translate(0px, 0px);");
    let caption = dom.create_element(qual("div"));
    dom.set_attribute(caption, qual("class"), "gcaption");
    set_style(dom, caption, caption_style);
    let label = dom.create_text(&crate::canvas::frame::labels::caption_text(label));
    dom.append_child(caption, label);
    dom.append_child(gnode, caption);
    gnode
}

pub(crate) fn sync_pool_dom(
    dom: &mut ScriptedDom,
    graph: &Graph,
    gnode_of: &mut HashMap<NodeKey, DomNodeId>,
    stage: DomNodeId,
    after: Option<DomNodeId>,
    caption_style: &str,
) {
    gnode_of.retain(|key, gnode| {
        let live = graph.get_node(*key).is_some();
        if !live {
            dom.remove(*gnode);
        }
        live
    });
    let keys: Vec<NodeKey> = graph.nodes().map(|(key, _)| key).collect();
    let mut next = after;
    for key in keys.into_iter().rev() {
        let label = graph.node_display_label(key);
        let gnode = match gnode_of.get(&key) {
            Some(gnode) => {
                let caption = dom.dom_children(*gnode).next();
                let label = crate::canvas::frame::labels::caption_text(&label);
                if let Some(caption) = caption
                    && dom
                        .dom_children(caption)
                        .next()
                        .and_then(|text| dom.text(text))
                        != Some(label.as_str())
                {
                    crate::canvas::frame::labels::set_caption(dom, caption, &label);
                }
                *gnode
            },
            None => {
                let gnode = create_gnode(dom, &label, caption_style);
                dom.insert_before(stage, gnode, next);
                gnode_of.insert(key, gnode);
                gnode
            },
        };
        next = Some(gnode);
    }
}

pub(crate) fn stage_style(caption: Option<[u8; 3]>) -> String {
    let identity = "transform: translate(0px, 0px) scale(1);";
    match caption {
        Some(ink) => format!("{identity} --node-caption-fg: {};", palette::rgb(ink)),
        None => identity.to_string(),
    }
}

pub(crate) const HIDDEN: &str = "display: none;";
const UNSEEN: &str = " visibility: hidden;";

/// Hides a box that has been shown without dropping its layout.
pub(crate) fn hide_box(dom: &mut ScriptedDom, node: DomNodeId) {
    let shown = dom.attribute(node, &Namespace::from(""), &LocalName::from("style"));
    let style = match shown {
        Some(style) if style == HIDDEN || style.ends_with(UNSEEN) => return,
        Some(style) if style.contains("width:") => format!("{style}{UNSEEN}"),
        _ => HIDDEN.to_string(),
    };
    set_style(dom, node, &style);
}

pub(crate) fn set_style(dom: &mut ScriptedDom, node: DomNodeId, style: &str) {
    let name = qual("style");
    if dom.attribute(node, &name.ns, &name.local) != Some(style) {
        dom.set_attribute(node, name, style);
    }
}

pub(crate) fn set_class(dom: &mut ScriptedDom, node: DomNodeId, class: &str) {
    let name = qual("class");
    if dom.attribute(node, &name.ns, &name.local) != Some(class) {
        dom.set_attribute(node, name, class);
    }
}

pub(crate) fn qual(local: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(local))
}

pub(crate) fn marquee_rect_cmds(a: (f32, f32), b: (f32, f32)) -> Vec<PaintCmd> {
    let rect = LayoutRect::new(
        LayoutPoint::new(a.0.min(b.0), a.1.min(b.1)),
        LayoutPoint::new(a.0.max(b.0), a.1.max(b.1)),
    );
    vec![PaintCmd::DrawRect(RectItem {
        placement: CommonPlacement::new(rect),
        color: ColorF::new(0.30, 0.50, 0.92, 0.18),
    })]
}

pub(crate) fn surface_bg() -> ColorF {
    ColorF::new(0.067, 0.078, 0.100, 1.0)
}

pub(crate) fn dark_scene_style() -> ScenePaintStyle {
    ScenePaintStyle {
        node_color: ColorF::new(0.50, 0.68, 0.92, 1.0),
        default_node_radius: 18.0,
        edge_color: ColorF::new(0.56, 0.61, 0.72, 0.65),
        edge_width: 1.5,
    }
}

pub(crate) fn background_cmds(w: u32, h: u32, color: ColorF) -> Vec<PaintCmd> {
    let rect = LayoutRect::new(LayoutPoint::zero(), LayoutPoint::new(w as f32, h as f32));
    vec![PaintCmd::DrawRect(RectItem {
        placement: CommonPlacement::new(rect),
        color,
    })]
}

pub(crate) fn cluster_color(index: usize) -> ColorF {
    let (r, g, b) = CATEGORY_PALETTE[index % CATEGORY_PALETTE.len()];
    ColorF::new(r, g, b, 0.85)
}

pub(crate) const CATEGORY_PALETTE: [(f32, f32, f32); 8] = [
    (0.36, 0.72, 0.96),
    (0.96, 0.55, 0.36),
    (0.56, 0.86, 0.46),
    (0.86, 0.50, 0.90),
    (0.96, 0.80, 0.34),
    (0.45, 0.84, 0.80),
    (0.92, 0.46, 0.60),
    (0.66, 0.66, 0.96),
];

pub(crate) fn circle_path(center: LayoutPoint, radius: f32, segments: usize) -> PathData {
    let mut commands = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let theta = (i as f32 / segments as f32) * std::f32::consts::TAU;
        let pt = LayoutPoint::new(
            center.x + radius * theta.cos(),
            center.y + radius * theta.sin(),
        );
        commands.push(if i == 0 {
            PathCommand::MoveTo(pt)
        } else {
            PathCommand::LineTo(pt)
        });
    }
    PathData { commands }
}

pub(crate) fn community_ring_overlay(
    view: &LayoutView,
    community: &ClusterSet,
    radius_of: impl Fn(NodeKey) -> f32,
) -> Vec<PaintCmd> {
    let mut cmds = Vec::new();
    for (i, cluster) in community.clusters.iter().enumerate() {
        let color = cluster_color(i);
        for &key in &cluster.members {
            let Some(p) = view.position_of(key) else {
                continue;
            };
            let r = radius_of(key) + 6.0;
            let center = LayoutPoint::new(p.x, p.y);
            let bounds = LayoutRect::new(
                LayoutPoint::new(center.x - r, center.y - r),
                LayoutPoint::new(center.x + r, center.y + r),
            );
            cmds.push(PaintCmd::DrawStroke(StrokeItem {
                placement: CommonPlacement::new(bounds),
                path: circle_path(center, r, 24),
                color,
                width: 2.5,
                cap: StrokeCap::Round,
                join: StrokeJoin::Round,
                dash: None,
            }));
        }
    }
    cmds
}

pub(crate) fn bridge_ring_overlay(
    view: &LayoutView,
    bridges: &BridgeNodes,
    radius_of: impl Fn(NodeKey) -> f32,
) -> Vec<PaintCmd> {
    let mut cmds = Vec::new();
    let color = ColorF::new(1.0, 1.0, 1.0, 0.92);
    for &key in &bridges.bridges {
        let Some(p) = view.position_of(key) else {
            continue;
        };
        let r = radius_of(key) + 9.0;
        let center = LayoutPoint::new(p.x, p.y);
        let bounds = LayoutRect::new(
            LayoutPoint::new(center.x - r, center.y - r),
            LayoutPoint::new(center.x + r, center.y + r),
        );
        cmds.push(PaintCmd::DrawStroke(StrokeItem {
            placement: CommonPlacement::new(bounds),
            path: circle_path(center, r, 24),
            color,
            width: 3.5,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            dash: None,
        }));
    }
    cmds
}

pub(crate) fn field_overlay(
    graph: &Graph,
    active: Option<FieldId>,
    hidden: &HashSet<FieldId>,
) -> Vec<PaintCmd> {
    let mut cmds = Vec::new();
    for field in graph.fields() {
        if !field.is_active() || hidden.contains(&field.id) {
            continue;
        }
        let FieldExtent::Region {
            min_x,
            min_y,
            max_x,
            max_y,
        } = field.extent
        else {
            continue;
        };
        let (w, h) = (max_x - min_x, max_y - min_y);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let rect = LayoutRect::new(
            LayoutPoint::new(min_x, min_y),
            LayoutPoint::new(max_x, max_y),
        );
        let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        let radius = w.min(h) / 2.0;
        cmds.push(PaintCmd::DrawRadialGradient(RadialGradientItem {
            placement: CommonPlacement::new(rect),
            gradient: RadialGradientPayload {
                center: LayoutPoint::new(cx, cy),
                radius: LayoutSize::new(radius, radius),
                extend_mode: ExtendMode::Clamp,
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: ColorF::new(0.42, 0.62, 0.98, 0.20),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: ColorF::new(0.42, 0.62, 0.98, 0.0),
                    },
                ],
            },
            tile_size: LayoutSize::new(w, h),
            tile_spacing: LayoutSize::zero(),
        }));
        if active == Some(field.id) {
            let corner = |x: f32, y: f32| LayoutPoint::new(x, y);
            cmds.push(PaintCmd::DrawStroke(StrokeItem {
                placement: CommonPlacement::new(rect),
                path: PathData {
                    commands: vec![
                        PathCommand::MoveTo(corner(min_x, min_y)),
                        PathCommand::LineTo(corner(max_x, min_y)),
                        PathCommand::LineTo(corner(max_x, max_y)),
                        PathCommand::LineTo(corner(min_x, max_y)),
                        PathCommand::LineTo(corner(min_x, min_y)),
                    ],
                },
                color: ColorF::new(0.62, 0.74, 0.98, 0.65),
                width: 1.5,
                cap: StrokeCap::Round,
                join: StrokeJoin::Round,
                dash: Some(DashPattern {
                    intervals: vec![7.0, 5.0],
                    offset: 0.0,
                }),
            }));
        }
    }
    cmds
}
