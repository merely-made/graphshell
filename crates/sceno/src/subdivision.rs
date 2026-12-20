use serde::{Deserialize, Serialize};

use crate::{Rect, Size2, Vec2};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Partition {
    pub bounds: Rect,
    pub whole: Option<f32>,
    pub form: PartitionForm,
    pub gap: f32,
}

impl Default for Partition {
    fn default() -> Self {
        Self {
            bounds: Rect::new(Vec2::new(-400.0, -250.0), Size2::new(800.0, 500.0)),
            whole: None,
            form: PartitionForm::default(),
            gap: 8.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartitionForm {
    #[default]
    Tiles,
    Rings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Crystal {
    pub origin: Vec2,
    pub tile: Size2,
    pub smallest_side: f32,
    pub spacing: f32,
}

impl Default for Crystal {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            tile: Size2::new(160.0, 100.0),
            smallest_side: 32.0,
            spacing: 16.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setscape {
    pub bounds: Rect,
    pub sets: Vec<String>,
}

impl Default for Setscape {
    fn default() -> Self {
        Self {
            bounds: Rect::new(Vec2::new(-400.0, -300.0), Size2::new(800.0, 600.0)),
            sets: Vec::new(),
        }
    }
}

pub const SET_SEPARATOR: char = '|';

pub const SET_CORE_WEIGHT: f32 = 0.5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mosaic {
    pub origin: Vec2,
    pub unit_area: f32,
    pub aspect: f32,
    pub gap: f32,
    pub header: f32,
    pub group_order: Vec<String>,
}

impl Default for Mosaic {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            unit_area: 9_000.0,
            aspect: 1.6,
            gap: 5.0,
            header: 22.0,
            group_order: Vec::new(),
        }
    }
}
