pub mod channels;
mod correlation;
pub mod descriptor;
pub mod emit;
#[cfg(feature = "ux-lint")]
pub mod ux_lint;
pub use correlation::DiagnosticCorrelation;

pub use descriptor::*;
pub use emit::*;
