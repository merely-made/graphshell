#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceExtent<Cursor> {
    pub earliest: Cursor,
    pub current: Cursor,
}

pub trait SourceTime {
    type Cursor: Clone + Eq;
    type Snapshot;

    fn source_extent(&self) -> SourceExtent<Self::Cursor>;

    fn source_ticks(&self, max_points: usize) -> Vec<Self::Cursor>;

    fn source_snapshot(&self, cursor: &Self::Cursor) -> Option<Self::Snapshot>;
}
