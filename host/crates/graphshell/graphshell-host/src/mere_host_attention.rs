use super::*;
use incipit::view::{AttentionState, VIEW_INTENT_SCHEMA_V1};
use muniment::{Codec, JsonCodec, WriteOp};

pub(super) fn decode_view(state: &ViewState) -> Option<ViewIntent> {
    state
        .decode(VIEW_INTENT_SCHEMA)
        .or_else(|| state.decode(VIEW_INTENT_SCHEMA_V1))
}

pub(super) fn refuse_old_views<B: Backend>(session: &GraphSession<B>) -> Result<(), MereHostError> {
    for (key, state) in session.views() {
        if state.schema != VIEW_INTENT_SCHEMA && state.schema != VIEW_INTENT_SCHEMA_V1 {
            continue;
        }
        let Err(error) = serde_json::from_value::<ViewIntent>(state.value.clone()) else {
            continue;
        };
        if let Some(form) = mere::model::old_form::form_in(&error.to_string()) {
            let view = format!("view {}/{}", key.app(), key.view());
            return Err(MereHostError::InvalidSnapshot(kernel::old_form::refusal(
                &view, form,
            )));
        }
    }
    Ok(())
}

fn slot_key(root_graph: uuid::Uuid) -> String {
    format!("graphs/{root_graph}/views/v1/attention")
}

fn entry(via: &str, view: &str) -> Result<String, MereHostError> {
    ViewKey::new(via, view)?;
    Ok(format!("{via}/{view}"))
}

impl<B: Backend> MereHost<B> {
    pub fn attention(&self, via: &str, view: &str) -> Option<AttentionState> {
        self.attention.get(&entry(via, view).ok()?).cloned()
    }

    pub(super) fn attention_of_app(&self) -> BTreeMap<String, AttentionState> {
        let prefix = format!("{}/", self.via);
        self.attention
            .iter()
            .filter_map(|(key, state)| Some((key.strip_prefix(&prefix)?.to_owned(), state.clone())))
            .collect()
    }
}

impl<B: Backend + Clone> MereHost<B> {
    fn attention_slot(&self) -> String {
        slot_key(*self.graph_session.manifest().root_graph_id.as_uuid())
    }

    pub async fn load_attention(&mut self) -> Result<(), MereHostError> {
        self.attention = self
            .slots
            .load(&self.attention_slot())
            .await?
            .unwrap_or_default();
        Ok(())
    }

    pub async fn set_attention(
        &mut self,
        via: &str,
        view: &str,
        state: AttentionState,
    ) -> Result<(), MereHostError> {
        self.ensure_storing()?;
        let key = entry(via, view)?;
        let mut next = self.attention.clone();
        if state.is_empty() {
            next.remove(&key);
        } else {
            next.insert(key, state);
        }
        self.slots.save(&self.attention_slot(), &next).await?;
        self.attention = next;
        self.projection_revision = self.projection_revision.wrapping_add(1);
        Ok(())
    }
}

const STANDALONE: (&str, &str) = ("graphshell", "graphshell.mere");
const TURNSTONE: (&str, &str) = ("turnstone", "turnstone.mere");

impl<B: LegacyTransactionBackend + Clone> MereHost<B> {
    pub async fn handoff_turnstone_view(&mut self) -> Result<(), MereHostError> {
        if self.is_observing()
            || self.graph_session.ensure_writable().is_err()
            || self.graph_session.manifest().trashed.is_some()
        {
            return Ok(());
        }

        let backend = self.slots.backend();
        let slot = self.attention_slot();
        let layout_marker = format!(
            "{slot}-turnstone/layout/{}",
            self.graph_session.id().as_uuid()
        );
        let focus_marker = format!("{slot}-turnstone/focus");
        let prior = backend.get(&slot).await?;
        let mut attention: BTreeMap<String, AttentionState> = prior
            .as_deref()
            .map(JsonCodec::decode)
            .transpose()?
            .unwrap_or_default();
        let layout = self
            .view(STANDALONE.0, STANDALONE.1)
            .and_then(|view| view.strategy);
        let layout = match layout {
            Some(layout) if backend.get(&layout_marker).await?.is_none() => Some(layout),
            _ => None,
        };
        let focus = attention
            .get(&entry(STANDALONE.0, STANDALONE.1)?)
            .and_then(|state| state.focus.clone());
        let focus = match focus {
            Some(focus) if backend.get(&focus_marker).await?.is_none() => Some(focus),
            _ => None,
        };
        if layout.is_none() && focus.is_none() {
            self.bump_if(self.attention != attention);
            self.attention = attention;
            return Ok(());
        }

        let mut extra = CommitExtra {
            expect: vec![(slot.clone(), prior)],
            ..CommitExtra::default()
        };
        if layout.is_some() {
            record_handoff(&mut extra, layout_marker);
        }
        if focus.is_some() {
            record_handoff(&mut extra, focus_marker);
        }
        let destination = ViewKey::new(TURNSTONE.0, TURNSTONE.1)?;
        let layout = layout.filter(|_| self.graph_session.view(&destination).is_none());
        let key = entry(TURNSTONE.0, TURNSTONE.1)?;
        if let std::collections::btree_map::Entry::Vacant(target) = attention.entry(key)
            && let Some(focus) = focus
        {
            target.insert(AttentionState {
                focus: Some(focus),
                ..Default::default()
            });
            extra.ops.push(WriteOp::Put {
                key: slot,
                value: JsonCodec::encode(&attention)?,
            });
        }

        let changed = layout.is_some() || self.attention != attention;
        let author = author_of(&self.selected_persona, TURNSTONE.0);
        self.graph_session
            .transact_change_with(
                wall_clock_now(),
                false,
                |_| extra,
                |candidate| {
                    if let Some(strategy) = layout {
                        let view = ViewIntent {
                            strategy: Some(strategy),
                            ..Default::default()
                        };
                        candidate.set_view_now(author, destination, encode_view(&view))?;
                    }
                    Ok(())
                },
            )
            .await?;
        self.attention = attention;
        self.bump_if(changed);
        Ok(())
    }
}

fn record_handoff(extra: &mut CommitExtra, marker: String) {
    extra.expect.push((marker.clone(), None));
    extra.ops.push(WriteOp::Put {
        key: marker,
        value: b"true".to_vec(),
    });
}
