mod preview;

#[cfg(test)]
use super::fence::FormeLoadGate;
use super::model::{FormeWorkspace, NoPreferences, WorkspacePreferences};
use crate::{FormeLimits, projection_geometry::TreeGeometry};
use backstep::History;
use incipit::forme::Arrangement;
use kernel::graph::Graph;
pub use preview::{DropEffect, DropProposal};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

const HISTORY_LIMIT: usize = 32;
const RECORD_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct LayoutState {
    arrangement: Arrangement,
    #[serde(default, with = "crate::saved_geometry")]
    geometry: Option<TreeGeometry>,
    bounds: [f32; 4],
}
impl LayoutState {
    fn capture<P: WorkspacePreferences>(workspace: &FormeWorkspace<P>) -> Self {
        Self {
            arrangement: workspace.document.arrangement.clone(),
            geometry: workspace.geometry.clone(),
            bounds: workspace.bounds,
        }
    }
    fn restore<P: WorkspacePreferences>(&self, workspace: &mut FormeWorkspace<P>) {
        workspace.document.arrangement = self.arrangement.clone();
        workspace.geometry = self.geometry.clone();
        workspace.bounds = self.bounds;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SavedRecord<P> {
    #[serde(flatten)]
    workspace: FormeWorkspace<P>,
    history_version: u16,
    layout_undo: Vec<LayoutState>,
    layout_redo: Vec<LayoutState>,
}
impl<P: WorkspacePreferences> SavedRecord<P> {
    fn new(workspace: FormeWorkspace<P>) -> Self {
        Self {
            workspace,
            history_version: 1,
            layout_undo: Vec::new(),
            layout_redo: Vec::new(),
        }
    }
    fn validate(&self, graph_id: Uuid) -> Result<(), String> {
        self.workspace.validate(graph_id)?;
        if self.history_version != 1
            || self.layout_undo.len() > HISTORY_LIMIT
            || self.layout_redo.len() > HISTORY_LIMIT
        {
            return Err("unsupported or oversized Forme layout history".into());
        }
        for state in self.layout_undo.iter().chain(&self.layout_redo) {
            let mut workspace = self.workspace.clone();
            state.restore(&mut workspace);
            workspace.validate(graph_id)?;
        }
        Ok(())
    }
}
struct Draft<P> {
    workspace: FormeWorkspace<P>,
    history: History<LayoutState, String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SaveKind<P = NoPreferences> {
    Apply,
    Personal(Uuid),
    Undo,
    Redo,
    Visibility,
    Preferences {
        saved_base: P,
        saved_value: P,
        draft_base: Option<P>,
        draft_value: Option<P>,
        update_timestamp: bool,
    },
}
#[derive(Clone)]
pub struct PreparedSave<P = NoPreferences> {
    next: SavedRecord<P>,
    kind: SaveKind<P>,
    token: Uuid,
    baseline: Option<Vec<u8>>,
    encoded: Arc<OnceLock<Result<Vec<u8>, String>>>,
}
impl<P: WorkspacePreferences + Serialize> PreparedSave<P> {
    pub fn graph_id(&self) -> Uuid {
        self.next.workspace.document.graph_id
    }
    pub fn baseline(&self) -> Option<&[u8]> {
        self.baseline.as_deref()
    }
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        self.encoded
            .get_or_init(|| {
                self.next.validate(self.next.workspace.document.graph_id)?;
                let bytes = serde_json::to_vec(&self.next).map_err(|e| e.to_string())?;
                if bytes.len() > RECORD_LIMIT {
                    return Err("Forme history exceeds 4 MiB".into());
                }
                Ok(bytes)
            })
            .clone()
    }
}
pub struct FormeSession<P: WorkspacePreferences = NoPreferences> {
    saved: SavedRecord<P>,
    baseline: Option<Vec<u8>>,
    draft: Option<Draft<P>>,
    personal: Option<(Uuid, FormeWorkspace<P>)>,
    retired_through: u64,
    busy: bool,
    pending: Option<Uuid>,
}
impl<P: WorkspacePreferences + Serialize + for<'de> Deserialize<'de>> FormeSession<P> {
    pub fn new(workspace: FormeWorkspace<P>) -> Self {
        Self {
            saved: SavedRecord::new(workspace),
            baseline: None,
            draft: None,
            personal: None,
            retired_through: 0,
            busy: false,
            pending: None,
        }
    }
    pub fn view(&self) -> &FormeWorkspace<P> {
        self.draft
            .as_ref()
            .map(|draft| &draft.workspace)
            .or_else(|| self.personal.as_ref().map(|(_, candidate)| candidate))
            .unwrap_or(&self.saved.workspace)
    }
    pub fn committed(&self) -> &FormeWorkspace<P> {
        &self.saved.workspace
    }
    pub fn baseline(&self) -> Option<&[u8]> {
        self.baseline.as_deref()
    }
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn dirty(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| {
            LayoutState::capture(&d.workspace) != LayoutState::capture(&self.saved.workspace)
        })
    }
    pub fn can_undo(&self) -> bool {
        !self.busy
            && self.personal.is_none()
            && self
                .draft
                .as_ref()
                .map_or(!self.saved.layout_undo.is_empty(), |d| d.history.can_undo())
    }
    pub fn can_redo(&self) -> bool {
        !self.busy
            && self.personal.is_none()
            && self
                .draft
                .as_ref()
                .map_or(!self.saved.layout_redo.is_empty(), |d| d.history.can_redo())
    }
    pub fn preferences_update(
        &self,
        update_timestamp: bool,
        update: impl Fn(&mut P),
    ) -> SaveKind<P> {
        let mut saved_value = self.saved.workspace.preferences.clone();
        update(&mut saved_value);
        let draft_base = self
            .draft
            .as_ref()
            .map(|draft| draft.workspace.preferences.clone());
        let draft_value = self.draft.as_ref().map(|draft| {
            let mut value = draft.workspace.preferences.clone();
            update(&mut value);
            value
        });
        SaveKind::Preferences {
            saved_base: self.saved.workspace.preferences.clone(),
            saved_value,
            draft_base,
            draft_value,
            update_timestamp,
        }
    }
    fn idle(&self) -> Result<(), String> {
        if self.busy {
            Err("Wait for the Forme save to finish".into())
        } else {
            Ok(())
        }
    }
    pub fn pending_personal(&self) -> Option<SaveKind<P>> {
        self.personal
            .as_ref()
            .map(|(token, _)| SaveKind::Personal(*token))
    }
    fn editable(&self) -> Result<FormeWorkspace<P>, String> {
        self.idle()?;
        if self.personal.is_some() {
            return Err("Retry or discard the unsaved personal layout first".into());
        }
        let mut next = self.saved.workspace.clone();
        next.retire_through(self.retired_through);
        next.locked = false;
        Ok(next)
    }
    pub fn personal_edit(
        &mut self,
        change: impl FnOnce(&mut FormeWorkspace<P>) -> Result<(), String>,
    ) -> Result<SaveKind<P>, String> {
        if self.editing() {
            return Err("Apply or discard the Forme draft before personal edits".into());
        }
        let mut next = self.editable()?;
        change(&mut next)?;
        next.locked = true;
        next.validate_edit(&self.saved.workspace)?;
        let token = Uuid::new_v4();
        self.personal = Some((token, next));
        Ok(SaveKind::Personal(token))
    }
    pub fn unlock(&mut self) -> Result<(), String> {
        self.idle()?;
        if self.draft.is_none() {
            let workspace = self.editable()?;
            self.draft = Some(Draft {
                workspace,
                history: History::new().with_cap(200).with_window(400),
            });
        }
        Ok(())
    }
    pub fn edit(
        &mut self,
        key: Option<String>,
        now_ms: u64,
        change: impl FnOnce(&mut FormeWorkspace<P>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.idle()?;
        let draft = self
            .draft
            .as_mut()
            .ok_or("Unlock the forme to change its arrangement")?;
        let mut next = draft.workspace.clone();
        change(&mut next)?;
        next.validate_edit(&draft.workspace)?;
        let before = LayoutState::capture(&draft.workspace);
        if LayoutState::capture(&next) != before {
            draft.history.record(before, key, now_ms);
        }
        draft.workspace = next;
        Ok(())
    }
    pub fn draft_undo(&mut self, redo: bool) -> Result<bool, String> {
        self.idle()?;
        let draft = self.draft.as_mut().ok_or("No Forme draft is open")?;
        let current = LayoutState::capture(&draft.workspace);
        let state = if redo {
            draft.history.redo(current)
        } else {
            draft.history.undo(current)
        };
        if let Some(state) = state {
            state.restore(&mut draft.workspace);
            Ok(true)
        } else {
            Ok(false)
        }
    }
    pub fn break_gesture(&mut self) {
        if let Some(d) = &mut self.draft {
            d.history.break_run();
        }
    }
    pub fn discard(&mut self) -> Result<(), String> {
        self.idle()?;
        self.retired_through = self.retired_through.max(self.view().last_tile_id());
        self.draft = None;
        self.personal = None;
        self.saved.workspace.locked = true;
        Ok(())
    }
    pub fn prepare_save(
        &mut self,
        kind: SaveKind<P>,
        now_ms: u64,
    ) -> Result<PreparedSave<P>, String> {
        self.idle()?;
        if self.personal.is_some() && self.pending_personal().as_ref() != Some(&kind) {
            return Err("Retry or discard the unsaved personal layout first".into());
        }
        let mut next = self.saved.clone();
        match kind.clone() {
            SaveKind::Personal(token) => {
                let (_, candidate) = self
                    .personal
                    .as_ref()
                    .filter(|(id, _)| *id == token)
                    .ok_or("Personal edit is stale")?;
                next.workspace = candidate.clone();
            },
            SaveKind::Apply => {
                let draft = self.draft.as_ref().ok_or("No Forme draft is open")?;
                if self.dirty() {
                    next.layout_undo.push(LayoutState::capture(&next.workspace));
                    if next.layout_undo.len() > HISTORY_LIMIT {
                        next.layout_undo.remove(0);
                    }
                    next.layout_redo.clear();
                }
                next.workspace = draft.workspace.clone();
            },
            SaveKind::Undo | SaveKind::Redo => {
                if self.editing() {
                    return Err("Apply or discard the Forme draft before saved undo".into());
                }
                let current = LayoutState::capture(&next.workspace);
                let (from, to) = if kind == SaveKind::Undo {
                    (&mut next.layout_undo, &mut next.layout_redo)
                } else {
                    (&mut next.layout_redo, &mut next.layout_undo)
                };
                let state = from.pop().ok_or("No saved Forme change to restore")?;
                to.push(current);
                state.restore(&mut next.workspace);
            },
            SaveKind::Preferences {
                saved_base,
                saved_value: preferences,
                draft_base,
                draft_value,
                ..
            } => {
                let current_draft = self
                    .draft
                    .as_ref()
                    .map(|draft| draft.workspace.preferences.clone());
                if self.saved.workspace.preferences != saved_base || current_draft != draft_base {
                    return Err("Preferences changed since this save was prepared".into());
                }
                next.workspace.preferences = preferences;
                if let (Some(draft), Some(preferences)) = (&self.draft, draft_value) {
                    let mut candidate = draft.workspace.clone();
                    candidate.preferences = preferences;
                    candidate.validate(candidate.document.graph_id)?;
                }
            },
            SaveKind::Visibility => next.workspace.visible = !next.workspace.visible,
        }
        next.workspace.retire_through(self.retired_through);
        next.workspace.locked = true;
        if !matches!(
            kind,
            SaveKind::Preferences {
                update_timestamp: false,
                ..
            }
        ) {
            if next.workspace.document.created_at_ms == 0 {
                next.workspace.document.created_at_ms = now_ms;
            }
            next.workspace.document.updated_at_ms = now_ms;
        }
        next.validate(next.workspace.document.graph_id)?;
        self.busy = true;
        let token = Uuid::new_v4();
        self.pending = Some(token);
        Ok(PreparedSave {
            next,
            kind,
            token,
            baseline: self.baseline.clone(),
            encoded: Arc::default(),
        })
    }
    pub fn finish_save(
        &mut self,
        proposal: PreparedSave<P>,
        result: Result<(), String>,
    ) -> Result<(), String> {
        if self.pending != Some(proposal.token) {
            return Err("Forme save belongs to another or completed request".into());
        }
        self.pending = None;
        self.busy = false;
        result?;
        let written = proposal.bytes()?;
        match proposal.kind {
            SaveKind::Personal(_) => self.personal = None,
            SaveKind::Preferences {
                draft_value: preferences,
                ..
            } => {
                if let (Some(draft), Some(preferences)) = (&mut self.draft, preferences) {
                    draft.workspace.preferences = preferences;
                }
            },
            SaveKind::Visibility => {
                if let Some(draft) = &mut self.draft {
                    draft.workspace.visible = proposal.next.workspace.visible;
                }
            },
            _ => self.draft = None,
        }
        self.saved = proposal.next;
        self.baseline = Some(written);
        Ok(())
    }
    pub fn from_bytes(bytes: Option<&[u8]>, graph_id: Uuid, graph: &Graph) -> Result<Self, String> {
        Self::from_bytes_with_limits(bytes, graph_id, graph, FormeLimits::default())
    }
    pub fn from_bytes_with_limits(
        bytes: Option<&[u8]>,
        graph_id: Uuid,
        graph: &Graph,
        limits: FormeLimits,
    ) -> Result<Self, String> {
        let mut saved = match bytes {
            Some(bytes) if bytes.len() > RECORD_LIMIT => {
                return Err("Forme record exceeds 4 MiB".into());
            },
            Some(bytes) => serde_json::from_slice::<SavedRecord<P>>(bytes)
                .map_err(|e| format!("Invalid Forme history: {e}"))?,
            None => SavedRecord::new(FormeWorkspace::<P>::new(graph_id)),
        };
        saved.workspace.set_limits(limits)?;
        saved.workspace.validate_bindings(graph)?;
        saved.validate(graph_id)?;
        saved.workspace.reconcile(graph);
        for state in saved.layout_undo.iter_mut().chain(&mut saved.layout_redo) {
            let mut workspace = saved.workspace.clone();
            state.restore(&mut workspace);
            workspace.reconcile(graph);
            *state = LayoutState::capture(&workspace);
        }
        saved.workspace.locked = true;
        saved.validate(graph_id)?;
        Ok(Self {
            saved,
            baseline: bytes.map(<[u8]>::to_vec),
            draft: None,
            personal: None,
            retired_through: 0,
            busy: false,
            pending: None,
        })
    }
}

#[cfg(test)]
mod tests;
