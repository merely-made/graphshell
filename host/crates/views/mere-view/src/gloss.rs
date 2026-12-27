use accesskit::{Node, NodeId, Role};
use incipit::forme::GraphMemberId;
use inker::{Block, EngineDocument, inline_text};
use kernel::graph::Graph;
use cartography::canvas::NodeState;
use uxtree::{UxTree, node_id_for_path};

const MAX_OUTLINE_DEPTH: usize = 8;

pub const OUTLINE_ROW_H: f32 = 22.0;
pub const OUTLINE_HEADER_H: f32 = 18.0;

#[derive(Clone, Debug, PartialEq)]
pub enum GlossRowIntent {
    Select(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlossOutlineNode {
    pub member: GraphMemberId,
    pub url: String,
    pub state: NodeState,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlossOutlineRow {
    pub depth: usize,
    pub label: String,
    pub node: Option<GlossOutlineNode>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlossOutlineSnapshot {
    pub rows: Vec<GlossOutlineRow>,
    pub metrics: crate::glossary::GraphMetrics,
}

pub fn cap_outline_rows(
    mut rows: Vec<GlossOutlineRow>,
    available_height: f32,
) -> Vec<GlossOutlineRow> {
    let before = rows.len();
    rows.retain(|r| r.depth <= MAX_OUTLINE_DEPTH);
    let mut hidden = before - rows.len();

    let budget = ((available_height - OUTLINE_HEADER_H).max(0.0) / OUTLINE_ROW_H).floor() as usize;
    let needs_summary = hidden > 0 || rows.len() > budget;
    let visible_budget = if needs_summary {
        budget.saturating_sub(1)
    } else {
        budget
    };
    if rows.len() > visible_budget {
        hidden += rows.len() - visible_budget;
        rows.truncate(visible_budget);
    }
    if needs_summary && budget > 0 {
        rows.push(GlossOutlineRow {
            depth: 0,
            label: format!("+{hidden} more"),
            node: None,
        });
    }
    rows
}

pub fn build_outline_snapshot(
    graph: &Graph,
    mut node_presentation: impl FnMut(GraphMemberId) -> (NodeState, bool),
    available_height: f32,
) -> GlossOutlineSnapshot {
    let rows = crate::glossary::outline_rows(graph)
        .into_iter()
        .map(|row| GlossOutlineRow {
            depth: row.depth,
            label: row.label,
            node: row.url.and_then(|url| {
                let (_, found) = graph.get_node_by_url(&url)?;
                let member = found.id;
                let (state, selected) = node_presentation(member);
                Some(GlossOutlineNode {
                    member,
                    url,
                    state,
                    selected,
                })
            }),
        })
        .collect();
    GlossOutlineSnapshot {
        rows: cap_outline_rows(rows, available_height),
        metrics: crate::glossary::graph_metrics(graph),
    }
}

pub fn project_outline(doc: &EngineDocument) -> UxTree {
    let mut nodes = Vec::new();
    let root_path = format!("gloss/outline/{}", doc.address);
    let root_id = node_id_for_path(&root_path);

    let mut child_ids = Vec::new();
    for (idx, block) in doc.blocks.iter().enumerate() {
        project_outline_block(block, idx, &root_path, &mut nodes, &mut child_ids);
    }

    let mut root = Node::new(Role::Group);
    root.set_label("Outline");
    root.set_children(child_ids);
    nodes.push((root_id, root));

    tracing::debug!(
        address = %doc.address,
        heading_count = nodes.len() - 1,
        "projected EngineDocument outline into gloss subtree"
    );

    UxTree {
        root: root_id,
        nodes,
    }
}

fn project_outline_block(
    block: &Block,
    source_index: usize,
    root_path: &str,
    nodes: &mut Vec<(NodeId, Node)>,
    child_ids: &mut Vec<NodeId>,
) {
    match block {
        Block::Presented { block, .. } => {
            project_outline_block(block, source_index, root_path, nodes, child_ids);
        },
        Block::Heading { level, spans } => {
            let path = format!("{root_path}/heading/{source_index}");
            let acc_id = node_id_for_path(&path);
            let mut acc_node = Node::new(Role::Heading);
            acc_node.set_label(inline_text(spans));
            acc_node.set_level((*level as usize).saturating_sub(1));
            nodes.push((acc_id, acc_node));
            child_ids.push(acc_id);
        },
        _ => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inker::InlineSpan;

    fn doc_with_headings() -> EngineDocument {
        EngineDocument {
            address: "doc:test".to_string(),
            title: Some("Test".to_string()),
            content_type: "text/markdown".to_string(),
            lang: None,
            diagnostics: Vec::new(),
            provenance: Default::default(),
            trust: Default::default(),
            navigation: Default::default(),
            blocks: vec![
                Block::Heading {
                    level: 1,
                    spans: vec![InlineSpan::Text("Introduction".to_string())],
                },
                Block::Paragraph {
                    spans: vec![InlineSpan::Text("body".to_string())],
                },
                Block::Heading {
                    level: 2,
                    spans: vec![InlineSpan::Text("Background".to_string())],
                },
                Block::Heading {
                    level: 1,
                    spans: vec![InlineSpan::Text("Architecture".to_string())],
                },
            ],
        }
    }

    #[test]
    fn root_is_outline_group() {
        let tree = project_outline(&doc_with_headings());
        let (_, root) = tree.nodes.iter().find(|(id, _)| *id == tree.root).unwrap();
        assert_eq!(root.role(), Role::Group);
        assert_eq!(root.label(), Some("Outline"));
    }

    #[test]
    fn each_heading_projects_with_level() {
        let tree = project_outline(&doc_with_headings());
        let headings: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Heading)
            .map(|(_, n)| (n.label().unwrap_or("").to_string(), n.level()))
            .collect();
        assert_eq!(headings.len(), 3);
        assert!(headings.contains(&("Introduction".to_string(), Some(0))));
        assert!(headings.contains(&("Background".to_string(), Some(1))));
        assert!(headings.contains(&("Architecture".to_string(), Some(0))));
    }

    #[test]
    fn presented_headings_keep_outline_order_depth_and_source_ids() {
        let mut document = doc_with_headings();
        document.blocks = vec![
            Block::Presented {
                presentation: Default::default(),
                block: Box::new(Block::Heading {
                    level: 3,
                    spans: vec![InlineSpan::Text("Wrapped first".to_string())],
                }),
            },
            Block::Heading {
                level: 1,
                spans: vec![InlineSpan::Text("Plain second".to_string())],
            },
            Block::Presented {
                presentation: Default::default(),
                block: Box::new(Block::Heading {
                    level: 2,
                    spans: vec![InlineSpan::Text("Wrapped third".to_string())],
                }),
            },
        ];

        let tree = project_outline(&document);
        let (_, root) = tree.nodes.iter().find(|(id, _)| *id == tree.root).unwrap();
        let expected_ids = [
            node_id_for_path("gloss/outline/doc:test/heading/0"),
            node_id_for_path("gloss/outline/doc:test/heading/1"),
            node_id_for_path("gloss/outline/doc:test/heading/2"),
        ];
        assert_eq!(root.children(), expected_ids);

        let headings: Vec<_> = root
            .children()
            .iter()
            .map(|id| {
                let (_, node) = tree
                    .nodes
                    .iter()
                    .find(|(node_id, _)| node_id == id)
                    .unwrap();
                (node.label().unwrap_or("").to_string(), node.level())
            })
            .collect();
        assert_eq!(
            headings,
            vec![
                ("Wrapped first".to_string(), Some(2)),
                ("Plain second".to_string(), Some(0)),
                ("Wrapped third".to_string(), Some(1)),
            ]
        );
    }

    #[test]
    fn empty_document_emits_root_only() {
        let doc = EngineDocument {
            address: "doc:empty".to_string(),
            title: None,
            content_type: "text/plain".to_string(),
            lang: None,
            diagnostics: Vec::new(),
            provenance: Default::default(),
            trust: Default::default(),
            navigation: Default::default(),
            blocks: vec![],
        };
        let tree = project_outline(&doc);
        assert_eq!(tree.nodes.len(), 1);
    }

    #[test]
    fn cap_outline_rows_adds_summary_when_truncated() {
        let rows = (0..10)
            .map(|idx| GlossOutlineRow {
                depth: 0,
                label: format!("row-{idx}"),
                node: None,
            })
            .collect();
        let capped = cap_outline_rows(rows, OUTLINE_HEADER_H + OUTLINE_ROW_H * 3.0);
        assert_eq!(capped.len(), 3);
        assert_eq!(capped[2].label, "+8 more");
    }
}
