use chirograph::{AdvertisedAction, CardValueV1, IntentEffect, PortableCardV1};
use crate::GraphSession;
use mere_overmap::wire::{
    APPLY_EDITS_INTENT, APPLY_EDITS_SCHEMA, REDO_INTENT, SET_ATTENTION_INTENT,
    SET_ATTENTION_SCHEMA, SET_VIEW_INTENT, SET_VIEW_SCHEMA, STEP_SCHEMA, UNDO_INTENT, advertised,
};
use muniment::Backend;

pub fn actions() -> Vec<AdvertisedAction> {
    vec![
        advertised(
            APPLY_EDITS_INTENT,
            "Apply edits",
            "Apply edits in stable-id form to this session as one change, under your name.",
            APPLY_EDITS_SCHEMA,
            IntentEffect::DomainTruth,
        ),
        advertised(
            UNDO_INTENT,
            "Undo",
            "Undo your latest change still in effect; what others changed since stays.",
            STEP_SCHEMA,
            IntentEffect::DomainTruth,
        ),
        advertised(
            REDO_INTENT,
            "Redo",
            "Redo your most recent undo.",
            STEP_SCHEMA,
            IntentEffect::DomainTruth,
        ),
        advertised(
            SET_VIEW_INTENT,
            "Change a view",
            "Keep one of your views of this session: its folds and layout.",
            SET_VIEW_SCHEMA,
            IntentEffect::Curation,
        ),
        advertised(
            SET_ATTENTION_INTENT,
            "Keep your place",
            "Keep your focus and camera in one of your views, on this device only.",
            SET_ATTENTION_SCHEMA,
            IntentEffect::Curation,
        ),
    ]
}

pub fn card<B: Backend>(session: &GraphSession<B>) -> PortableCardV1 {
    let manifest = session.manifest();
    PortableCardV1 {
        title: manifest
            .display_name
            .clone()
            .unwrap_or_else(|| "Session".to_string()),
        values: vec![
            CardValueV1 {
                label: "Session".to_string(),
                value: session.id().as_uuid().to_string(),
            },
            CardValueV1 {
                label: "Changes".to_string(),
                value: session.changes().len().to_string(),
            },
        ],
        badges: if manifest.codicil_read_only {
            vec!["Read-only thaw; editing forks".into()]
        } else {
            Vec::new()
        },
        media: Vec::new(),
    }
}
