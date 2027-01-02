use super::*;

impl CausalEndpoint {
    pub(super) fn cards(&self, scope: &str, view: &DomainView) -> Result<Vec<SessionsCard>, String> {
        if scope == MERE_MEDIA {
            return Ok(vec![self.media.card()?]);
        }
        let current = lines(&self.mere, view);
        let mut cards = Vec::new();
        if scope == MERE_SESSIONS {
            let mut root = card(
                self.mere.domain.to_string(),
                self.mere.domain.to_string(),
                Vec::new(),
                Vec::new(),
                vec![lifecycle_action(
                    MINT_SESSION_INTENT,
                    "Mint a session",
                    "Begin an empty session.",
                )],
            )?;
            root.add([CardValueV1 {
                label: session_item::MERE_ID_LABEL.into(),
                value: self.mere.id.to_string(),
            }])?;
            cards.push(root);
            let forks = forks(view);
            let position = self.position(scope, view);
            let attached = self.selected(view, &current).ok().map(|(id, _, _)| id);
            for (&id, &(line, head)) in &current {
                let state = &view.revisions[&head].state;
                let mut badges = Vec::new();
                if view.heads[&line].len() > 1 {
                    badges.push("Concurrent edit".into());
                }
                if attached == Some(id) {
                    badges.push("Attached".into());
                }
                if state.trashed {
                    badges.push(session_item::TRASHED_BADGE.into());
                }
                if forks.contains(&line) {
                    badges.push(session_item::FORK_BADGE.into());
                }
                let mut actions = vec![lifecycle_action(
                    ATTACH_SESSION_INTENT,
                    "Attach",
                    "Open this session.",
                )];
                if state.trashed {
                    actions.push(lifecycle_action(
                        RESTORE_SESSION_INTENT,
                        "Restore",
                        "Restore this session.",
                    ));
                } else {
                    actions.push(lifecycle_action(
                        FORK_SESSION_INTENT,
                        "Fork",
                        "Start a session from this revision.",
                    ));
                    actions.push(lifecycle_action(
                        TRASH_SESSION_INTENT,
                        "Trash",
                        "Move this session to trash.",
                    ));
                }
                let graphs = shared(view, &line)
                    .iter()
                    .map(|base| self.disclose(id, &view.revisions[base].state, true, position))
                    .collect::<Result<_, _>>()?;
                let mut held = card(
                    id.as_uuid().to_string(),
                    "Session".into(),
                    badges,
                    graphs,
                    actions,
                )?;
                held.add([
                    CardValueV1 {
                        label: session_item::LINE_LABEL.into(),
                        value: line.as_uuid().to_string(),
                    },
                    CardValueV1 {
                        label: session_item::HEAD_LABEL.into(),
                        value: blake3::Hash::from_bytes(head).to_string(),
                    },
                ])?;
                cards.push(held);
            }
            for (id, reason) in &view.rejected {
                let hash = blake3::Hash::from_bytes(*id).to_string();
                cards.push(card(
                    hash,
                    reason.clone(),
                    vec!["Rejected edit".into()],
                    Vec::new(),
                    Vec::new(),
                )?);
            }
            for item in &view.pending {
                let hash = blake3::Hash::from_bytes(item.operation).to_string();
                cards.push(card(
                    hash,
                    "Waiting for causal history".into(),
                    vec![format!("{} missing", item.missing.len())],
                    Vec::new(),
                    Vec::new(),
                )?);
            }
        } else if scope == MERE_GRAPH {
            if current.is_empty() {
                return Ok(cards);
            }
            let (alias, line, head) = self.selected(view, &current)?;
            let state = &view.revisions[&head].state;
            let (epoch, revision) = self.position(scope, view);
            let mut values = vec![CardValueV1 {
                label: session_item::HEAD_LABEL.into(),
                value: blake3::Hash::from_bytes(head).to_string(),
            }];
            let graph = match self.change(alias, view, head, (epoch, revision))? {
                Some(change) => {
                    values.push(CardValueV1 {
                        label: FROM_LABEL.into(),
                        value: change.from.clone(),
                    });
                    serde_json::to_vec(&change).map_err(|e| e.to_string())?
                },
                None => self.disclose(alias, state, state.trashed, (epoch, revision))?,
            };
            let mut actions = vec![AdvertisedAction {
                payload_schema: HOLD_SCHEMA.into(),
                ..lifecycle_action(
                    HOLD_INTENT,
                    "Keep this version",
                    "Ask for later versions as the edits since this one.",
                )
            }];
            let mut offer = |intent, label, detail| {
                actions.push(AdvertisedAction {
                    payload_schema: session_item::APPLY_EDITS_SCHEMA.into(),
                    ..lifecycle_action(intent, label, detail)
                });
            };
            if !state.trashed {
                offer(
                    session_item::APPLY_EDITS_INTENT,
                    "Apply edits",
                    "Edit this revision.",
                );
                if live(view, &line).len() > 1 {
                    offer(
                        RESOLVE_HEADS_INTENT,
                        "Resolve concurrent edits",
                        "Continue from this revision, with these edits, in place of every concurrent one.",
                    );
                }
            }
            let mut held = card(
                alias.as_uuid().to_string(),
                "Session".into(),
                Vec::new(),
                vec![graph],
                actions,
            )?;
            held.add(values)?;
            cards.push(held);
        } else {
            return Err("unknown causal mere projection".into());
        }
        Ok(cards)
    }
}

impl SessionsCard {
    fn add(&mut self, values: impl IntoIterator<Item = CardValueV1>) -> Result<(), String> {
        let mut body: PortableCardV1 =
            serde_json::from_slice(&self.bytes).map_err(|e| e.to_string())?;
        body.values.extend(values);
        self.bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub(super) fn card(
    source: String,
    title: String,
    badges: Vec<String>,
    media: Vec<Vec<u8>>,
    actions: Vec<AdvertisedAction>,
) -> Result<SessionsCard, String> {
    let bytes = serde_json::to_vec(&PortableCardV1 {
        title: title.clone(),
        badges,
        values: Vec::new(),
        media: media.iter().map(|b| ContentHash::of(b)).collect(),
    })
    .map_err(|e| e.to_string())?;
    Ok(SessionsCard {
        source,
        label: title,
        bytes,
        actions,
        kind: None,
        media,
    })
}
