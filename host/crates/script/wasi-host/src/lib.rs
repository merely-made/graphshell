//! WASI commands belong to runs, not to the panes observing them.
mod command;
pub mod options;
pub use guest_sandbox::WATCHDOG_TICK;
mod output;
mod runs;

pub use command::{Binding, Command, Directory, Exit, Inputs};
pub use guest_sandbox::{Budget, MAX_COMPONENT_BYTES};
pub use runs::{Close, ClosePolicy, RunBook, RunId, Snapshot, ViewId};
pub use wasi_artifact::{Artifact, Hash, HashFn, Identity, Role};

const _: () = assert!(MAX_COMPONENT_BYTES == wasi_artifact::MAX_COMPONENT_BYTES);
