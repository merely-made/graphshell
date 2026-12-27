use super::*;

impl MereView<'_> {
    pub fn graph_size(&self) -> (u32, u32) {
        graph_area(self.model, self.width, self.height, self.state.canvas_only)
    }

    pub fn overmap_height(&self) -> u32 {
        overmap_band(self.model, self.width, body_height(self.width, self.height))
    }

    pub fn layout(&self) -> &str {
        if self.model.layout.is_empty() {
            DEFAULT_LAYOUT
        } else {
            &self.model.layout
        }
    }

    pub fn swatch(&self) -> GraphCanvasSwatch<String, MereNodeKind> {
        let GraphModel { nodes, relations } = &self.model.graph;
        let labels: HashMap<&str, &str> = nodes
            .iter()
            .map(|node| (node.key.as_str(), node.label.as_str()))
            .collect();
        let nodes = nodes
            .iter()
            .map(|node| GraphCanvasNode {
                id: node.key.clone(),
                kind: MereNodeKind::Graph(node.state),
                position: self.state.position(&node.key).unwrap_or((0.5, 0.5)),
                label: match node.state.word() {
                    Some(word) => format!("{}, {word}", node.label),
                    None => node.label.clone(),
                },
                key: Some(node.key.clone()),
            })
            .collect();
        let relations = relations
            .iter()
            .filter_map(|relation| {
                let from = labels.get(relation.from.as_str())?;
                let to = labels.get(relation.to.as_str())?;
                Some(GraphCanvasRelation {
                    link_key: None,
                    marks: Default::default(),
                    strength: 1.0,
                    id: relation.key.clone(),
                    from: relation.from.clone(),
                    to: relation.to.clone(),
                    kind: relation.provenance.token().to_string(),
                    label: format!("{from} to {to}"),
                    route: Vec::new(),
                    visible: true,
                    emphasized: false,
                })
            })
            .collect();
        let (width, height) = self.graph_size();
        let mut swatch = GraphCanvasSwatch::new(
            self.leaf_key,
            GraphCanvasSubgraph {
                nodes,
                edges: Vec::new(),
            },
        )
        .with_size(width, height)
        .with_label(format!("Graph of {}", self.model.title))
        .with_expand(false)
        .with_node_labels(true)
        .with_label_culling(true)
        .with_relations(relations)
        .with_relation_lines(
            [
                (Provenance::Extracted, RelationLine::Solid),
                (Provenance::Authored, RelationLine::Heavy),
                (Provenance::Suggested, RelationLine::Dashed),
                (Provenance::Other(SAVED_FROM.into()), RelationLine::Dotted),
                (Provenance::Other(ON_SHELF.into()), RelationLine::Dotted),
            ]
            .into_iter()
            .map(|(kind, line)| (kind.token().to_string(), line))
            .collect(),
        );
        swatch = super::super::folds::project(swatch, &self.state.folds);
        swatch.hit_size = SEPARATION;
        swatch.focus = self.state.focused.clone();
        swatch.hovered = self.state.hovered.clone();
        #[cfg(feature = "front-canvas")]
        let catalog = (swatch.graph.nodes.len(), swatch.relations.len());
        if self.tier_height() > 0 {
            swatch = self.with_tier(swatch);
        }
        #[cfg(feature = "front-canvas")]
        self.state.front.project(
            &mut swatch,
            self.model,
            self.layout(),
            self.tier_height(),
            catalog,
        );
        swatch
    }

    #[cfg(not(feature = "front-canvas"))]
    pub fn paint_leaf(&self, palette: impl Fn(&MereNodeKind) -> ColorF) -> cambium::GraphCanvas {
        self.swatch().paint_leaf(palette)
    }

    #[cfg(feature = "front-canvas")]
    pub fn paint_leaf(&self, palette: impl Fn(&MereNodeKind) -> ColorF) -> super::front::FrontLeaf {
        let swatch = self.swatch();
        self.state.front.leaf(&swatch, palette)
    }
}
