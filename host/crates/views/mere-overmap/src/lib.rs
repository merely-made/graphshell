pub(crate) type DroppedChoice = pandect::DroppedChoice<kernel::graph::Graph>;
pub(crate) type MergeConflict = pandect::MergeConflict<kernel::graph::Graph>;

pub mod graph_history;
pub mod wire;

#[cfg(all(feature = "saved-views", not(target_arch = "wasm32")))]
pub mod saved_views;

#[cfg(feature = "view")]
pub mod route;
#[cfg(feature = "view")]
pub mod route_session;

#[cfg(all(feature = "resident", not(target_arch = "wasm32")))]
pub mod materialization;

pub fn validate_graph_material(
    envelope: &wire::SessionGraphV1,
    application: &str,
    session: pandect::SessionId,
    epoch: scenotime::SceneEpoch,
    revision: scenotime::Revision,
) -> Result<(), String> {
    if envelope.schema != wire::SESSION_GRAPH_SCHEMA
        || envelope.application != application
        || envelope.session != session
        || envelope.epoch != epoch
        || envelope.revision != revision
    {
        return Err(
            "The graph material has another application, session or acknowledged position.".into(),
        );
    }
    Ok(())
}

mod record_fields;
pub mod owner_window;
