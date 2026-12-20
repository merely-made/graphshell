use crate::template::Span;
use crate::{SceneFacts, SceneInput};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanTarget {
    pub lane: u16,
    pub span: Span,
    pub extent: u32,
    pub ticks_per_unit: u16,
}

impl SceneInput {
    #[must_use]
    pub fn span_target(&self, key: &str) -> Option<SpanTarget> {
        match &self.facts {
            SceneFacts::MetreGrid(grid) => grid.lines.iter().enumerate().find_map(|(row, line)| {
                (0..line.syllables.len())
                    .find(|i| key == format!("{}/syllable/{i}", line.key))
                    .and_then(|i| grid.placement(row, i))
                    .map(|span| SpanTarget {
                        lane: row as u16,
                        span,
                        extent: grid.extent(),
                        ticks_per_unit: 1,
                    })
            }),
            SceneFacts::TemplatedSequence(seq) => seq
                .occurrences
                .iter()
                .find(|o| o.key == key)
                .and_then(|o| o.placement.as_ref())
                .map(|p| SpanTarget {
                    lane: p.lane,
                    span: p.span,
                    extent: seq.template.extent,
                    ticks_per_unit: seq.template.ticks_per_unit,
                }),
            _ => None,
        }
    }
}
