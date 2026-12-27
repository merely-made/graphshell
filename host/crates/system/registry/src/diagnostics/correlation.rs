#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DiagnosticCorrelation {
    pub run: String,
    pub source: String,
    pub operation: String,
}

impl DiagnosticCorrelation {
    pub(crate) fn accounted_bytes(&self) -> Option<usize> {
        [
            self.run.as_str(),
            self.source.as_str(),
            self.operation.as_str(),
        ]
        .into_iter()
        .try_fold(0usize, |sum, value| {
            sum.checked_add(8)?.checked_add(value.len())
        })
    }
}
