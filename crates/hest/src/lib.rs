pub mod actions;
pub mod batch;
pub mod catalogue;
pub mod declarations;
mod invocation;
pub mod menu;
pub use invocation::{Invocation, Outcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EffectClass {
    Curation,
    DomainTruth,
    ExternalEffect,
}
