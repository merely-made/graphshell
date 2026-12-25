use std::collections::HashMap;

use kernel::geometry::PortableSize;
use kernel::graph::NodeKey;
use serde::{Deserialize, Serialize};

use crate::signals::IntelligenceSignals;

#[derive(Clone)]
pub struct ProjectionRequest<'a> {
    pub graph: &'a kernel::graph::Graph,
    pub signals: &'a IntelligenceSignals,
    pub intent: ViewIntent,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewIntent {
    pub form_factor: FormFactor,
    pub dimension: ProjectionDimension,
    pub focus: Option<NodeKey>,
    pub filter: Option<NodeFilter>,
    pub target_size: TargetSize,
    #[serde(default)]
    pub axis_values: Option<HashMap<NodeKey, AxisValue>>,
    #[serde(default)]
    pub extents: Option<HashMap<NodeKey, (f32, f32)>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AxisValue {
    Numeric(f64),
    Categorical(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FormFactor {
    #[default]
    Canvas,
    Orrery,
    Volvelle,
    Astroid,
    Minimap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ProjectionDimension {
    #[default]
    TwoD,
    TwoPointFive,
    Isometric,
    ThreeD,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeFilter {
    Neighborhood { center: NodeKey, hops: u32 },
    Tagged(Vec<String>),
    Explicit(Vec<NodeKey>),
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub enum TargetSize {
    #[default]
    Default,
    Pixels { width: u32, height: u32 },
    Logical { width: f32, height: f32 },
}

impl ViewIntent {
    pub fn canvas_pixels(width: u32, height: u32) -> Self {
        Self {
            form_factor: FormFactor::Canvas,
            dimension: ProjectionDimension::TwoD,
            focus: None,
            filter: None,
            target_size: TargetSize::Pixels { width, height },
            axis_values: None,
            extents: None,
        }
    }

    pub fn minimap(width: f32, height: f32) -> Self {
        Self {
            form_factor: FormFactor::Minimap,
            dimension: ProjectionDimension::TwoD,
            focus: None,
            filter: None,
            target_size: TargetSize::Logical { width, height },
            axis_values: None,
            extents: None,
        }
    }

    pub fn with_focus(mut self, focus: NodeKey) -> Self {
        self.focus = Some(focus);
        self
    }

    pub fn with_filter(mut self, filter: NodeFilter) -> Self {
        self.filter = Some(filter);
        self
    }

    pub fn with_axis_values(mut self, values: HashMap<NodeKey, AxisValue>) -> Self {
        self.axis_values = Some(values);
        self
    }
}

impl TargetSize {
    pub fn logical_size(self) -> PortableSize {
        match self {
            TargetSize::Default => PortableSize::new(480.0, 360.0),
            TargetSize::Pixels { width, height } => PortableSize::new(width as f32, height as f32),
            TargetSize::Logical { width, height } => PortableSize::new(width, height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_intent_canvas_pixels_builder_sets_pixel_target() {
        let intent = ViewIntent::canvas_pixels(800, 600);
        assert_eq!(intent.form_factor, FormFactor::Canvas);
        assert_eq!(intent.dimension, ProjectionDimension::TwoD);
        assert!(intent.focus.is_none());
        assert_eq!(
            intent.target_size,
            TargetSize::Pixels {
                width: 800,
                height: 600
            }
        );
    }

    #[test]
    fn view_intent_minimap_builder_sets_minimap_form_factor() {
        let intent = ViewIntent::minimap(120.0, 90.0);
        assert_eq!(intent.form_factor, FormFactor::Minimap);
        assert_eq!(
            intent.target_size,
            TargetSize::Logical {
                width: 120.0,
                height: 90.0
            }
        );
    }

    #[test]
    fn target_size_default_logical_size_is_reference() {
        let s = TargetSize::Default.logical_size();
        assert_eq!(s.width, 480.0);
        assert_eq!(s.height, 360.0);
    }
}
