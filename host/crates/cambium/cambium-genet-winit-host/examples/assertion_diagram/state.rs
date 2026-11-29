// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::{model::Diagram, partition, sources};

pub struct State {
    pub diagram: Diagram,
    pub partition: Vec<partition::GroupTile>,
    pub selected: Option<String>,
    pub opened_record: Option<&'static str>,
    pub selected_share: Option<&'static str>,
}

impl State {
    pub fn new(font_px: f32) -> Result<Self, String> {
        let diagram = Diagram::new(font_px);
        let partition = partition::tiles(partition::WIDTH, diagram.height as f32)?;
        Ok(Self {
            diagram,
            partition,
            selected: None,
            opened_record: None,
            selected_share: None,
        })
    }

    pub fn open_wire(&mut self, id: String) {
        let Some(assertion) = sources::ASSERTIONS
            .iter()
            .find(|assertion| assertion.id == id)
        else {
            return;
        };
        self.opened_record = sources::quote_record(assertion).map(|record| record.id);
        self.selected = Some(id);
    }

    pub fn clear_wire(&mut self) {
        if self.selected.take().is_some() {
            self.opened_record = None;
        }
    }

    pub fn open_share(&mut self, id: &'static str) {
        if let Some(tile) = self.partition.iter().find(|tile| tile.source_id == id) {
            self.selected_share = Some(tile.source_id);
        }
    }

    pub fn open_record(&mut self, id: &'static str) {
        let Some(group) = self
            .partition
            .iter()
            .find(|tile| Some(tile.source_id) == self.selected_share)
        else {
            return;
        };
        if group.members.iter().any(|member| member.record_id == id) {
            if self.opened_record != Some(id) {
                self.selected = None;
            }
            self.opened_record = Some(id);
        }
    }
}
