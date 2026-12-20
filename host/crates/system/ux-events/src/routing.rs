use serde::{Deserialize, Serialize};

use kernel::graph::{GraphViewId, NodeKey};
use kernel::pane::ToolPaneState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolSurfaceReturnTarget {
    Graph(GraphViewId),
    Node(NodeKey),
    Tool(ToolPaneState),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_surface_return_target_variants_distinct() {
        let a = ToolSurfaceReturnTarget::Tool(ToolPaneState::Diagnostics);
        let b = ToolSurfaceReturnTarget::Tool(ToolPaneState::Settings);
        assert_ne!(a, b);
    }

    #[test]
    fn tool_surface_return_target_serde_tool_variant() {
        let target = ToolSurfaceReturnTarget::Tool(ToolPaneState::FileTree);
        let json = serde_json::to_string(&target).unwrap();
        let decoded: ToolSurfaceReturnTarget = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, target);
    }

    #[test]
    fn tool_surface_return_target_node_variant_roundtrips_nodekey() {
        let target = ToolSurfaceReturnTarget::Node(NodeKey::new(42));
        let json = serde_json::to_string(&target).unwrap();
        let decoded: ToolSurfaceReturnTarget = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, target);
    }
}
