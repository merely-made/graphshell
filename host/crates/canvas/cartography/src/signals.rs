use std::collections::BTreeMap;

use kernel::graph::NodeKey;
use serde::{Deserialize, Serialize};

#[cfg(feature = "signals")]
mod produce;
#[cfg(feature = "signals")]
pub use produce::*;

pub const ORDER_TIMELINE: &str = "order.timeline";
pub const ORDER_RECENCY: &str = "order.recency";
pub const WEIGHT_RECENCY: &str = "weight.recency";
pub const COORDS_SPECTRAL: &str = "coords.spectral";
pub const COORDS_HOST: &str = "coords.host";
pub const WEIGHT_DEGREE: &str = "weight.degree";
pub const RINGS_FOCUS: &str = "rings.focus";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IntelligenceSignals {
    signals: BTreeMap<String, Signal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Signal {
    Groups(ClusterSet),
    Pairs(AffinityScores),
    Nodes(BridgeNodes),
    Weights(ImportanceWeights),
    Coords(NodeEmbeddings),
    Rings(NodeRings),
    Order(NodeOrder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalKind {
    Groups,
    Pairs,
    Nodes,
    Weights,
    Coords,
    Rings,
    Order,
}

impl Signal {
    pub fn kind(&self) -> SignalKind {
        match self {
            Signal::Groups(_) => SignalKind::Groups,
            Signal::Pairs(_) => SignalKind::Pairs,
            Signal::Nodes(_) => SignalKind::Nodes,
            Signal::Weights(_) => SignalKind::Weights,
            Signal::Coords(_) => SignalKind::Coords,
            Signal::Rings(_) => SignalKind::Rings,
            Signal::Order(_) => SignalKind::Order,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalFault {
    Missing {
        id: String,
    },
    Mistyped {
        id: String,
        expected: SignalKind,
        found: SignalKind,
    },
}

impl std::fmt::Display for SignalFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignalFault::Missing { id } => write!(f, "channel {id} is missing"),
            SignalFault::Mistyped {
                id,
                expected,
                found,
            } => write!(f, "channel {id} is {found:?}, not {expected:?}"),
        }
    }
}

macro_rules! typed_read {
    ($(#[$doc:meta])* $name:ident, $variant:ident, $ty:ty) => {
        $(#[$doc])*
        pub fn $name(&self, id: &str) -> Result<&$ty, SignalFault> {
            match self.signals.get(id) {
                Some(Signal::$variant(value)) => Ok(value),
                Some(other) => Err(SignalFault::Mistyped {
                    id: id.to_string(),
                    expected: SignalKind::$variant,
                    found: other.kind(),
                }),
                None => Err(SignalFault::Missing { id: id.to_string() }),
            }
        }
    };
}

impl IntelligenceSignals {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, id: impl Into<String>, signal: Signal) {
        self.signals.insert(id.into(), signal);
    }

    pub fn with(mut self, id: impl Into<String>, signal: Signal) -> Self {
        self.insert(id, signal);
        self
    }

    pub fn get(&self, id: &str) -> Option<&Signal> {
        self.signals.get(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.signals.keys().map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }

    typed_read!(
        groups, Groups, ClusterSet
    );
    typed_read!(
        pairs, Pairs, AffinityScores
    );
    typed_read!(
        nodes, Nodes, BridgeNodes
    );
    typed_read!(
        weights, Weights, ImportanceWeights
    );
    typed_read!(
        coords, Coords, NodeEmbeddings
    );
    typed_read!(
        rings, Rings, NodeRings
    );
    typed_read!(
        order, Order, NodeOrder
    );
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeRings {
    pub rings: Vec<(NodeKey, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeOrder {
    pub order: Vec<NodeKey>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClusterSet {
    pub clusters: Vec<Cluster>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cluster {
    pub id: String,
    pub label: Option<String>,
    pub members: Vec<NodeKey>,
    pub confidence: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AffinityScores {
    pub pairs: Vec<((NodeKey, NodeKey), f32)>,
}

impl AffinityScores {
    pub fn lookup(&self, from: NodeKey, to: NodeKey) -> Option<f32> {
        self.pairs
            .iter()
            .find(|((a, b), _)| (*a == from && *b == to) || (*a == to && *b == from))
            .map(|(_, score)| *score)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BridgeNodes {
    pub bridges: Vec<NodeKey>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportanceWeights {
    pub weights: Vec<(NodeKey, f32)>,
}

impl ImportanceWeights {
    pub fn lookup(&self, node: NodeKey) -> Option<f32> {
        self.weights
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, w)| *w)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeEmbeddings {
    pub coords: Vec<(NodeKey, (f32, f32))>,
}

impl NodeEmbeddings {
    pub fn lookup(&self, node: NodeKey) -> Option<(f32, f32)> {
        self.coords
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, xy)| *xy)
    }

    pub fn is_empty(&self) -> bool {
        self.coords.is_empty()
    }

    pub fn len(&self) -> usize {
        self.coords.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intelligence_signals_default_holds_no_channel() {
        let s = IntelligenceSignals::default();
        assert!(s.is_empty());
        assert_eq!(
            s.coords(COORDS_SPECTRAL),
            Err(SignalFault::Missing {
                id: COORDS_SPECTRAL.into()
            })
        );
    }

    #[test]
    fn a_keyed_signal_reads_by_id_and_reports_a_missing_or_mistyped_channel() {
        let a = NodeKey::new(0);
        let signals = IntelligenceSignals::new()
            .with(ORDER_TIMELINE, Signal::Order(NodeOrder { order: vec![a] }))
            .with(
                WEIGHT_DEGREE,
                Signal::Weights(ImportanceWeights {
                    weights: vec![(a, 2.0)],
                }),
            );
        assert_eq!(signals.order(ORDER_TIMELINE).unwrap().order, vec![a]);
        assert_eq!(signals.weights(WEIGHT_DEGREE).unwrap().lookup(a), Some(2.0));
        assert_eq!(
            signals.rings(ORDER_TIMELINE),
            Err(SignalFault::Mistyped {
                id: ORDER_TIMELINE.into(),
                expected: SignalKind::Rings,
                found: SignalKind::Order,
            })
        );
        assert_eq!(
            signals.rings(RINGS_FOCUS),
            Err(SignalFault::Missing {
                id: RINGS_FOCUS.into()
            })
        );
        assert_eq!(
            signals.ids().collect::<Vec<_>>(),
            vec![ORDER_TIMELINE, WEIGHT_DEGREE]
        );
    }

    #[test]
    fn keyed_signals_round_trip_as_a_map_by_id() {
        let a = NodeKey::new(3);
        let signals = IntelligenceSignals::new().with(
            RINGS_FOCUS,
            Signal::Rings(NodeRings {
                rings: vec![(a, 1)],
            }),
        );
        let json = serde_json::to_string(&signals).unwrap();
        assert!(json.starts_with("{\"rings.focus\":"), "{json}");
        let back: IntelligenceSignals = serde_json::from_str(&json).unwrap();
        assert_eq!(back, signals);
    }

    #[test]
    fn node_embeddings_lookup_returns_recorded_coord() {
        let a = NodeKey::new(0);
        let b = NodeKey::new(1);
        let embeddings = NodeEmbeddings {
            coords: vec![(a, (0.5, -0.3))],
        };
        assert_eq!(embeddings.lookup(a), Some((0.5, -0.3)));
        assert_eq!(embeddings.lookup(b), None);
        assert!(!embeddings.is_empty());
        assert_eq!(embeddings.len(), 1);
    }

    #[test]
    fn affinity_scores_lookup_returns_reverse_pair_when_forward_missing() {
        let a = NodeKey::new(0);
        let b = NodeKey::new(1);
        let scores = AffinityScores {
            pairs: vec![((a, b), 0.75)],
        };
        assert_eq!(scores.lookup(a, b), Some(0.75));
        assert_eq!(scores.lookup(b, a), Some(0.75));
    }

    #[test]
    fn affinity_scores_lookup_returns_none_for_unrecorded_pair() {
        let a = NodeKey::new(0);
        let b = NodeKey::new(1);
        let c = NodeKey::new(2);
        let scores = AffinityScores {
            pairs: vec![((a, b), 0.75)],
        };
        assert_eq!(scores.lookup(a, c), None);
    }

    #[test]
    fn importance_weights_lookup_returns_recorded_weight() {
        let a = NodeKey::new(0);
        let weights = ImportanceWeights {
            weights: vec![(a, 0.9)],
        };
        assert_eq!(weights.lookup(a), Some(0.9));
        assert_eq!(weights.lookup(NodeKey::new(1)), None);
    }
}
