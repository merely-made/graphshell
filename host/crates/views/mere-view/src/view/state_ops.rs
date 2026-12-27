use super::*;

impl MereViewState {
    pub fn apply(&mut self, event: MereViewEvent) {
        match event {
            #[cfg(feature = "front-canvas")]
            MereViewEvent::CameraPointer(phase, at) => self.front.pointer(phase, at),
            #[cfg(feature = "front-canvas")]
            MereViewEvent::CameraZoom(at, dy) => self.front.zoom(at, dy),
            #[cfg(feature = "front-canvas")]
            MereViewEvent::Fit => self.front.fit(),
            #[cfg(feature = "front-canvas")]
            MereViewEvent::Inspect { key, reveal } => self.front.inspect(key, reveal),
            MereViewEvent::Hover(key) => {
                match key.as_deref().and_then(archive_of_node) {
                    Some(archive) => self.apply(MereViewEvent::ArchivePopover(
                        archive.to_string(),
                        DetailPopoverEvent::Hover(true),
                    )),
                    None => {
                        if let Some((open, _)) = self.archive_popover.clone() {
                            self.apply(MereViewEvent::ArchivePopover(
                                open,
                                DetailPopoverEvent::Hover(false),
                            ));
                        }
                    },
                }
                self.hovered = key;
            },
            MereViewEvent::Focus(key) => {
                if key.is_some() {
                    self.focus_return = None;
                }
                self.focused = key;
            },
            MereViewEvent::Expand(card) => {
                self.focus_return = match (self.expanded, card) {
                    (Some(closed), None) => Some(card_node_key(closed)),
                    _ => None,
                };
                self.expanded = card;
            },
            MereViewEvent::ArchivePopover(key, event) => {
                let mut popover = match self.archive_popover.take() {
                    Some((open, popover)) if open == key => popover,
                    Some((open, popover))
                        if popover.mode == DetailPopoverMode::Pinned
                            && matches!(event, DetailPopoverEvent::Hover(_)) =>
                    {
                        self.archive_popover = Some((open, popover));
                        return;
                    },
                    _ => DetailPopoverState::default(),
                };
                popover.apply(event);
                if popover.return_focus {
                    popover.return_focus = false;
                    self.focus_return = Some(archive_node_key(&key));
                } else if popover.mode == DetailPopoverMode::Pinned {
                    self.focus_return = None;
                }
                self.archive_popover =
                    (popover.mode != DetailPopoverMode::Hidden).then_some((key, popover));
            },
            MereViewEvent::MergeDraft { key, seed, command } => {
                self.merge_drafts
                    .entry(key)
                    .or_insert_with(|| TextInput::new(seed))
                    .apply(command);
            },
            MereViewEvent::SelectArchive(key) => {
                if self.selected_archives.contains(&key) {
                    self.selected_archives.retain(|selected| selected != &key);
                } else {
                    self.selected_archives.push(key);
                }
            },
        }
    }

    pub fn apply_and_lay_out(
        &mut self,
        event: MereViewEvent,
        model: &MereViewModel,
        width: u32,
        height: u32,
    ) {
        self.apply(event);
        self.lay_out(model, width, height);
    }

    pub fn lay_out(&mut self, model: &MereViewModel, width: u32, height: u32) {
        self.selected_archives.retain(|key| {
            model
                .archive
                .as_ref()
                .is_some_and(|archive| archive.entries.iter().any(|entry| &entry.key == key))
        });
        if let Some(card) = self.expanded
            && !card_listed(model, card)
        {
            self.expanded = None;
        }
        if let Some((key, _)) = &self.archive_popover
            && !model
                .archive
                .as_ref()
                .is_some_and(|archive| archive.entries.iter().any(|entry| &entry.key == key))
        {
            self.archive_popover = None;
        }
        self.merge_drafts.retain(|key, _| {
            model
                .merge
                .as_ref()
                .is_some_and(|merge| merge.conflicts.iter().any(|conflict| &conflict.key == key))
        });
        if model.hide_graph {
            return;
        }
        let size = catalog_area(model, self.canvas_only, self.expanded, width, height);
        let nodes: Vec<String> = model.graph.nodes.iter().map(|n| n.key.clone()).collect();
        let relations: Vec<(String, String)> = model
            .graph
            .relations
            .iter()
            .map(|r| (r.from.clone(), r.to.clone()))
            .collect();
        let laid = &self.laid;
        if laid.layout == model.layout
            && laid.size == size
            && laid.nodes == nodes
            && laid.relations == relations
        {
            #[cfg(feature = "front-physics")]
            if model.physics {
                self.front.advance();
            }
            return;
        }
        let positions = lay_out(&model.graph, &model.layout, size.0, size.1);
        self.laid = Laid {
            layout: model.layout.clone(),
            size,
            nodes,
            relations,
            positions,
        };
    }

    /// Apply an explicitly chosen arrangement to this view only. Coordinates
    /// are fractions of the layout extent, independent of zoom or viewport.
    /// The local layout stays intact when the overlay is replaced or cleared.
    pub fn set_placements(&mut self, mut placements: HashMap<String, (f32, f32)>) {
        placements.retain(|_, (x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y));
        self.placements = placements;
    }

    pub fn position(&self, key: &str) -> Option<(f32, f32)> {
        let local = self.laid.positions.get(key)?;
        Some(*self.placements.get(key).unwrap_or(local))
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::model::{NodeEntry, NodeState};

    #[test]
    fn explicit_placements_are_view_local_and_fall_back_on_removal() {
        let mut model = MereViewModel::default();
        model.graph.nodes.push(NodeEntry {
            key: "passage".into(),
            label: "Passage".into(),
            state: NodeState::Available,
        });
        let mut state = MereViewState::default();
        state.lay_out(&model, 720, 480);
        let initial = state.position("passage").expect("laid out");
        let other = state.clone();
        state.set_placements(HashMap::from([
            ("passage".into(), (0.15, 0.75)),
            ("undisclosed".into(), (0.4, 0.7)),
        ]));
        assert_eq!(state.position("passage"), Some((0.15, 0.75)));
        assert_eq!(state.position("undisclosed"), None);
        assert_eq!(other.position("passage"), Some(initial));
        state.lay_out(&model, 600, 320);
        assert_eq!(state.position("passage"), Some((0.15, 0.75)));
        state.lay_out(&model, 720, 480);
        state.set_placements(HashMap::from([("passage".into(), (f32::NAN, 1.0))]));
        assert_eq!(state.position("passage"), Some(initial));
    }
}
