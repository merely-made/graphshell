pub(crate) use pandect::graph_session::LegacyTransactionBackend;

use mere::session::SessionGraph;
use pandect::SessionError;

pub(crate) fn apply_one<G: SessionGraph>(
    graph: &mut G,
    position: usize,
    delta: G::Edit,
) -> Result<(), SessionError> {
    graph
        .apply(delta)
        .map_err(|reason| SessionError::Validation(format!("edit {position} refused: {reason}")))
}
