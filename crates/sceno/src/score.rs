use serde::{Deserialize, Serialize};

use crate::{Footprint, Rect, Representation, Size2, SourceRef, Vec2};

pub const SCORE_VERSION: u16 = 6;

const RETURNING_ANCHOR_SINCE: u16 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreVersionError {
    pub found: u16,
    pub reader: u16,
}

impl std::fmt::Display for ScoreVersionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "score version {} is newer than this reader's {}",
            self.found, self.reader
        )
    }
}

impl std::error::Error for ScoreVersionError {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "ScoreWire")]
pub struct Score {
    pub version: u16,
    pub arrangement: Arrangement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<crate::Frame>,
    pub items: Vec<ScoreItem>,
    #[serde(default)]
    pub holds: Vec<HeldPlacement>,
    pub generation: u64,
}

#[derive(Deserialize)]
struct ScoreWire {
    version: u16,
    arrangement: Arrangement,
    #[serde(default)]
    frame: Option<crate::Frame>,
    items: Vec<ScoreItem>,
    #[serde(default)]
    holds: Vec<HeldPlacement>,
    generation: u64,
}

impl TryFrom<ScoreWire> for Score {
    type Error = ScoreVersionError;

    fn try_from(wire: ScoreWire) -> Result<Self, Self::Error> {
        Score::read(wire, SCORE_VERSION)
    }
}

impl Score {
    fn read(wire: ScoreWire, reader: u16) -> Result<Self, ScoreVersionError> {
        if wire.version > reader {
            return Err(ScoreVersionError {
                found: wire.version,
                reader,
            });
        }
        let mut holds = wire.holds;
        if wire.version < RETURNING_ANCHOR_SINCE && reader >= RETURNING_ANCHOR_SINCE {
            for held in &mut holds {
                if held.hold == Hold::Anchored {
                    held.hold = Hold::Seeded;
                }
            }
        }
        Ok(Self {
            version: reader,
            arrangement: wire.arrangement,
            frame: wire.frame,
            items: wire.items,
            holds,
            generation: wire.generation,
        })
    }

    pub fn received(self) -> Result<Self, ScoreVersionError> {
        ScoreWire {
            version: self.version,
            arrangement: self.arrangement,
            frame: self.frame,
            items: self.items,
            holds: self.holds,
            generation: self.generation,
        }
        .try_into()
    }

    pub fn new(arrangement: Arrangement) -> Self {
        Self {
            version: SCORE_VERSION,
            arrangement,
            frame: None,
            items: Vec::new(),
            holds: Vec::new(),
            generation: 0,
        }
    }

    pub fn hold_for(&self, source: &SourceRef) -> Option<&HeldPlacement> {
        self.holds.iter().find(|held| &held.source == source)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    Seeded,
    Anchored,
    Pinned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldPlacement {
    pub source: SourceRef,
    pub at: Vec2,
    pub hold: Hold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HonoredHold {
    pub instance: crate::InstanceId,
    pub placement: HeldPlacement,
}

impl HeldPlacement {
    pub fn pinned(source: SourceRef, at: Vec2) -> Self {
        Self {
            source,
            at,
            hold: Hold::Pinned,
        }
    }

    pub fn seeded(source: SourceRef, at: Vec2) -> Self {
        Self {
            source,
            at,
            hold: Hold::Seeded,
        }
    }

    pub fn anchored(source: SourceRef, at: Vec2) -> Self {
        Self {
            source,
            at,
            hold: Hold::Anchored,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AxisValue {
    Numeric(f64),
    Categorical(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Placement {
    #[default]
    Ordinal,
    Cell { column: i32, row: i32 },
    Coordinate(Vec2),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreItem {
    pub source: SourceRef,
    pub ordinal: u32,
    pub footprint: Footprint,
    pub representation: Representation,
    pub placement: Placement,
    pub layer: i16,
    pub visible: bool,
    #[serde(default)]
    pub axis: Option<AxisValue>,
    #[serde(default)]
    pub embedding: Option<Vec2>,
    #[serde(default)]
    pub weight: Option<f32>,
}

#[cfg(test)]
#[path = "score/tests.rs"]
mod tests;

#[path = "score/arrangements.rs"]
mod arrangements;

pub use arrangements::{
    Arrangement, Embedded, EmbeddingFallback, Geographic, Grid, Hulls, IterationDepth, Kanban,
    LSystem, LSystemGrammar, Penrose, PenroseVariant, Radial, RadialAngularPolicy,
    RadialUnreachablePolicy, Spiral, SpiralCurve, Stack, SubdivisionCount, Timeline,
    TimelineFallback, UnusedVertexPolicy,
};
