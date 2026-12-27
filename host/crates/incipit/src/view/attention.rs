use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraSnapshot {
    pub coefficients: [f64; 6],
}

impl CameraSnapshot {
    pub const IDENTITY: Self = Self {
        coefficients: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }
}

impl Default for CameraSnapshot {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AttentionState {
    #[serde(default)]
    pub camera: Option<CameraSnapshot>,
    #[serde(default)]
    pub focus: Option<String>,
    #[serde(default)]
    pub mirror_tiles: bool,
}

impl AttentionState {
    pub fn is_empty(&self) -> bool {
        self.camera.is_none() && self.focus.is_none() && !self.mirror_tiles
    }
}
