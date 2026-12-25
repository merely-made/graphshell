use kernel::graph::{EdgeKey, NodeKey};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Overlay {
    ClusterHalo {
        cluster_id: String,
        members: Vec<NodeKey>,
        label: Option<String>,
        confidence: f32,
    },
    ActivityHeat { node: NodeKey, intensity: f32 },
    BridgeEmphasis { node: NodeKey, weight: f32 },
    ImportanceScale { node: NodeKey, factor: f32 },
    EdgeWeight { edge: EdgeKey, weight: f32 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_variants_are_debuggable() {
        let overlays = vec![
            Overlay::ClusterHalo {
                cluster_id: "c1".into(),
                members: Vec::new(),
                label: Some("Work".into()),
                confidence: 0.85,
            },
            Overlay::ActivityHeat {
                node: NodeKey::new(0),
                intensity: 0.5,
            },
            Overlay::BridgeEmphasis {
                node: NodeKey::new(0),
                weight: 0.9,
            },
            Overlay::ImportanceScale {
                node: NodeKey::new(0),
                factor: 1.5,
            },
            Overlay::EdgeWeight {
                edge: EdgeKey::new(0),
                weight: 0.7,
            },
        ];
        for overlay in &overlays {
            let _ = format!("{overlay:?}");
        }
        assert_eq!(overlays.len(), 5);
    }
}
