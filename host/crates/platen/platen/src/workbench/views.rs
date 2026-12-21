use super::{Pane, TileLayout};
use crate::FormeLimits;
use uuid::Uuid;

impl TileLayout {
    pub fn document_for_view(&self, view: Uuid) -> Uuid {
        self.view_documents.get(&view).copied().unwrap_or(view)
    }

    pub fn view_for_document(&self, member: Uuid) -> Option<Uuid> {
        self.slot_views()
            .flat_map(|slot| slot.members.iter().copied())
            .find(|&view| self.document_for_view(view) == member)
    }

    pub fn open_view_in_slot_of(&mut self, view: Uuid, member: Uuid, peer: Option<Uuid>) -> bool {
        if self.has_tile(view)
            || self.view_documents.contains_key(&member)
            || self
                .view_documents
                .get(&view)
                .is_some_and(|previous| *previous != member)
            || (view != member
                && (view.is_nil()
                    || self.remembered_members.contains(&view)
                    || self.view_documents.values().any(|id| *id == view)))
        {
            return false;
        }
        match peer {
            Some(target) if !self.open_in_slot_of(view, target) => return false,
            None => self.push_column(Pane::leaf(view)),
            _ => {},
        }
        if view != member {
            self.view_documents.insert(view, member);
        }
        true
    }

    pub fn duplicate_view(&mut self, view: Uuid) -> Option<Uuid> {
        let duplicate = Uuid::new_v4();
        self.duplicate_view_as(view, duplicate).then_some(duplicate)
    }

    pub fn duplicate_view_as(&mut self, source: Uuid, duplicate: Uuid) -> bool {
        if !self.has_tile(source)
            || self.view_documents.contains_key(&duplicate)
            || self.document_for_view(source) == duplicate
        {
            return false;
        }
        self.open_view_in_slot_of(duplicate, self.document_for_view(source), Some(source))
    }

    pub fn validate_limits(&self, limits: FormeLimits) -> Result<(), String> {
        let geometry = self.geometry();
        let mut views = limits.validate(geometry.as_ref(), &self.view_documents)?;
        if self
            .remembered_members
            .iter()
            .any(|id| self.view_documents.contains_key(id))
        {
            return Err("Remembered workbench member cannot become a duplicate".into());
        }
        views.extend(self.remembered_members.iter().copied());
        views.extend(self.view_documents.keys().copied());
        limits.check_ids(views.len())
    }

    pub fn try_edit<R>(
        &mut self,
        limits: FormeLimits,
        edit: impl FnOnce(&mut Self) -> R,
    ) -> Result<R, String> {
        let mut candidate = self.clone();
        let result = edit(&mut candidate);
        if self
            .view_documents
            .iter()
            .any(|(view, member)| candidate.view_documents.get(view) != Some(member))
        {
            return Err("Cannot replace a remembered workbench binding".into());
        }
        candidate
            .remembered_members
            .extend(self.remembered_members.iter().copied());
        let open: std::collections::HashSet<_> = candidate.open_members().into_iter().collect();
        for view in self.open_members() {
            if self.document_for_view(view) != candidate.document_for_view(view) {
                return Err("Cannot replace an open workbench binding".into());
            }
            if !self.view_documents.contains_key(&view) && !open.contains(&view) {
                candidate.remembered_members.insert(view);
            }
        }
        candidate.validate_limits(limits)?;
        *self = candidate;
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
