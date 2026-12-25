use super::*;
use chirograph::PortableCardV1;
use mere::session::{OnRefusal, SessionGraph};
use mere_overmap::wire::graph_change::{
    FROM_LABEL, HELD, HOLD_SCHEMA, HoldV1, SESSION_GRAPH_CHANGE_SCHEMA, SessionGraphChangeV1,
};
use scenotime::{Revision, SceneEpoch};

/// The attached session as the resident last disclosed it.
#[derive(Clone)]
pub(super) struct Stood {
    pub application: String,
    pub session: SessionId,
    pub read_only: bool,
    pub at: (SceneEpoch, Revision),
    pub head: Option<String>,
    pub graph: Arc<Graph>,
}

/// The versions the resident knows this door has, the latest used last.
#[derive(Clone, Default)]
pub(super) struct Held(Vec<(SessionId, String, Arc<Graph>)>);

impl Held {
    pub fn read(&self, card: &PortableCardV1, bytes: &[u8]) -> Result<Stood, String> {
        let value = |label| {
            let found = card.values.iter().find(|value| value.label == label);
            found.map(|value| value.value.clone())
        };
        let head = value(wire::HEAD_LABEL);
        let Some(from) = value(FROM_LABEL) else {
            let whole: wire::SessionGraphV1 = serde_json::from_slice(bytes).map_err(err)?;
            return Ok(Stood {
                application: whole.application.clone(),
                session: whole.session,
                read_only: whole.read_only,
                at: (whole.epoch, whole.revision),
                head,
                graph: Arc::new(whole.into_graph()?),
            });
        };
        let change: SessionGraphChangeV1 = serde_json::from_slice(bytes).map_err(err)?;
        if change.schema != SESSION_GRAPH_CHANGE_SCHEMA || change.from != from {
            return Err(format!("unknown session change schema {:?}", change.schema));
        }
        let same = |(session, head, _): &&(_, _, _)| *session == change.session && *head == from;
        let base = self.0.iter().find(same);
        let (_, _, base) = base.ok_or("the resident sent edits to a version not held here")?;
        let mut graph = base.clone();
        for edits in &change.edits {
            let graph = Arc::make_mut(&mut graph);
            let mut carry = Graph::carry_from(graph);
            kernel::time::with_replay_time(edits.at_ms, || {
                graph.replay_carried(&mut carry, &edits.entries, OnRefusal::Stop)
            })
            .map_err(err)?;
        }
        Ok(Stood {
            application: change.application,
            session: change.session,
            read_only: change.read_only,
            at: (change.epoch, change.revision),
            head,
            graph,
        })
    }

    /// What to hold once the resident knows of this version too.
    pub fn with(&self, stood: &Stood) -> Option<(Self, HoldV1)> {
        let head = stood.head.clone()?;
        let mut held = self.0.clone();
        let earlier = held.iter().position(|(session, ..)| *session == stood.session);
        if earlier.is_some_and(|at| held[at].1 == head) {
            return None;
        }
        earlier.map(|at| held.remove(at));
        if held.len() == HELD {
            held.remove(0);
        }
        held.push((stood.session, head, stood.graph.clone()));
        let heads = held.iter().map(|(session, head, _)| (*session, head.clone()));
        let hold = HoldV1 {
            schema: HOLD_SCHEMA.into(),
            heads: heads.collect(),
        };
        Some((Self(held), hold))
    }
}
