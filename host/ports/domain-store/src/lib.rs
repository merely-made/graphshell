mod attached;
mod fetches;
mod kept;
#[cfg(feature = "places")]
pub mod places;
mod sessions;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod versions;
mod watch;
mod worker;

use std::sync::Arc;

use mere_records::keyed::Records;
use mere_resident::domain_client::Versions;
use serde_json::Value;

pub use attached::{Attached, DomainUse, Embedded, Resident, SESSION};
pub use fetches::Fetches;
pub use kept::{Kept, Reload};
pub use mere_resident::domain_client::{DomainClient, Seen, Session};
pub use mere_resident::resident_reservoir::{choices, client, common, imports, live};
pub use sessions::{Edits, SessionDomain};
pub use versions::{Side, Step};
pub use watch::Watch;

pub type Change = Box<dyn Fn(&[Versions<Records>]) -> Result<Step, String> + Send>;

pub trait RecordMere: Send + Sync {
    fn lines(&self) -> Result<Vec<Versions<Records>>, String>;
    fn update(&self, change: Change) -> Result<Records, String>;
    fn moved(&self) -> Result<bool, String>;
    fn store(&self, body: Vec<u8>) -> Result<Value, String>;
    fn body(&self, reference: Value) -> Result<Vec<u8>, String>;
}

pub type Select = Arc<dyn Fn(&Records) -> bool + Send + Sync>;

pub trait RecordDomain: RecordMere + Clone {
    fn only(&self, title: &str, select: Select) -> Self;
    fn discard(&self) -> Result<(), String>;
}

pub trait OtherDevices: Send + Sync {
    fn difference(&self) -> Option<String>;
    fn waiting(&self) -> Result<bool, String>;
    fn admit(&self, reload: Reload<'_>) -> Result<(), String>;
    fn choose(&self, side: Side, reload: Reload<'_>) -> Result<(), String>;
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests;
