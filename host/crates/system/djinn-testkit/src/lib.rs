pub mod guard;
pub mod load;
pub mod receipt;
pub mod resident;
pub mod run;
pub mod status;
pub mod sys;
pub mod walls;

pub use receipt::{Bound, Receipt, verify};
pub use resident::{Resident, Unlock};
pub use run::{Controls, HarnessError, Run, RunConfig};
pub use status::{ResidentEvent, ResidentStatus};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or(0)
}
