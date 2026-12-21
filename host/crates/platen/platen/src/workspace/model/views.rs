use super::*;

impl<P: WorkspacePreferences> FormeWorkspace<P> {
    pub fn limits(&self) -> FormeLimits {
        self.limits
    }

    pub fn set_limits(&mut self, limits: FormeLimits) -> Result<(), String> {
        let old = std::mem::replace(&mut self.limits, limits);
        if let Err(reason) = self.validate(self.document.graph_id) {
            self.limits = old;
            return Err(reason);
        }
        Ok(())
    }

    pub(in crate::workspace) fn validate_bindings(&self, graph: &Graph) -> Result<(), String> {
        if self
            .view_documents
            .keys()
            .any(|id| graph.get_node_by_id(*id).is_some())
        {
            return Err("Workbench view identity collides with a member".into());
        }
        Ok(())
    }

    pub(in crate::workspace) fn validate_edit(&self, original: &Self) -> Result<(), String> {
        if self.document.id != original.document.id
            || self.document.graph_id != original.document.graph_id
        {
            return Err("An arrangement edit cannot replace its Forme identity".into());
        }
        if self.limits != original.limits {
            return Err("An arrangement edit cannot replace its workspace limits".into());
        }
        let previous = original.last_tile_id();
        if self.last_tile_id() < previous
            || original.tile_ids.iter().any(|(view, id)| {
                self.tile_ids.get(view) != Some(id)
                    || self.document_for_view(*view) != original.document_for_view(*view)
            })
            || self
                .tile_ids
                .iter()
                .any(|(view, id)| *id <= previous && !original.tile_ids.contains_key(view))
        {
            return Err("An arrangement edit cannot replace a remembered tile identity".into());
        }
        self.validate(original.document.graph_id)
    }

    pub(in crate::workspace) fn last_tile_id(&self) -> u64 {
        self.tile_ids
            .values()
            .copied()
            .max()
            .max(self.retired_through)
            .unwrap_or(0)
    }

    pub(in crate::workspace) fn retire_through(&mut self, id: u64) {
        if id > self.last_tile_id() {
            self.retired_through = Some(id);
        }
    }

    pub fn document_for_view(&self, view: Uuid) -> Uuid {
        self.view_documents.get(&view).copied().unwrap_or(view)
    }

    pub fn view_for_document(&self, member: Uuid) -> Option<Uuid> {
        let members = self.geometry.as_ref()?.members();
        self.preferences
            .focused_reading()
            .filter(|view| self.document_for_view(*view) == member && members.contains(view))
            .or_else(|| {
                members
                    .into_iter()
                    .find(|&view| self.document_for_view(view) == member)
            })
    }

    pub fn region(&self) -> WorkspaceRegion {
        let mut region = self.view_region();
        let focus = self
            .preferences
            .focused_reading()
            .filter(|view| region.cells.iter().any(|cell| cell.member == *view));
        let mut seen = HashSet::new();
        region.cells.retain_mut(|cell| {
            let view = cell.member;
            cell.member = self.document_for_view(view);
            if focus.is_some_and(|id| id != view && self.document_for_view(id) == cell.member) {
                return false;
            }
            seen.insert(cell.member)
        });
        region
    }

    pub fn open(&mut self, member: Uuid, graph: &Graph) -> Result<(), String> {
        self.open_view(self.view_for_document(member).unwrap_or(member), graph)
    }

    pub fn open_view(&mut self, view: Uuid, graph: &Graph) -> Result<(), String> {
        self.place(view, None, None, graph)
    }

    pub fn read(&mut self, member: Uuid, graph: &Graph) -> Result<(), String> {
        let view = self.view_for_document(member).unwrap_or(member);
        self.place(view, self.preferences.focused_reading(), None, graph)
    }

    pub fn duplicate_view(&mut self, view: Uuid, graph: &Graph) -> Result<Uuid, String> {
        let duplicate = Uuid::new_v4();
        self.duplicate_view_as(view, duplicate, graph)?;
        Ok(duplicate)
    }

    pub fn duplicate_view_as(
        &mut self,
        source: Uuid,
        duplicate: Uuid,
        graph: &Graph,
    ) -> Result<(), String> {
        if self.tile_ids.contains_key(&duplicate) || graph.get_node_by_id(duplicate).is_some() {
            return Err("This view identity is already in use".into());
        }
        self.place(duplicate, None, Some(source), graph)
    }

    fn place(
        &mut self,
        view: Uuid,
        stack: Option<Uuid>,
        source: Option<Uuid>,
        graph: &Graph,
    ) -> Result<(), String> {
        self.validate_bindings(graph)?;
        let document = self.document_for_view(source.unwrap_or(view));
        graph
            .get_node_by_id(document)
            .ok_or("the access is no longer present")?;
        let mut layout = self.layout();
        let already_open = layout.has_tile(view);
        if let Some(source) = source {
            if !layout.duplicate_view_as(source, view) {
                return Err("Could not duplicate this view".into());
            }
        } else if already_open {
            layout.activate(view);
        } else if let Some(origin) = stack.filter(|id| layout.has_tile(*id)) {
            layout.open_in_slot_of(view, origin);
            layout.move_to_stack_index_of(view, origin, usize::MAX);
        } else if !layout.open_view_in_slot_of(view, document, None) {
            return Err("Could not open this view".into());
        }
        let mut candidate = self.clone();
        if !self.tile_ids.contains_key(&view) {
            self.limits.check_ids(self.tile_ids.len() + 1)?;
            let next = self
                .last_tile_id()
                .checked_add(1)
                .ok_or("Workbench tile identity limit reached")?;
            candidate.tile_ids.insert(view, next);
        }
        if already_open {
            candidate.geometry = layout.geometry();
        } else {
            candidate.keep_layout(&layout);
        }
        if let Some(source) = source {
            candidate.preferences.duplicated_view(source, view);
        }
        candidate.preferences.set_focused_reading(Some(view));
        if source.is_none() {
            candidate.preferences.visit_reading(view);
        }
        candidate.validate(self.document.graph_id)?;
        *self = candidate;
        Ok(())
    }
}
