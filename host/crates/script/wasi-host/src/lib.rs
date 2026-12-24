//! WASI commands and services belong to runs, not to the panes observing them.
mod command;
mod link;
mod network;
pub mod options;
pub use guest_sandbox::WATCHDOG_TICK;
mod output;
mod program;
mod requests;
mod runs;
mod service;

pub use command::{Binding, Command, Directory, Exit, Inputs};
pub use guest_sandbox::{Budget, MAX_COMPONENT_BYTES};
pub use http;
pub use network::{Malformed, Network, Origin, Reach, Sockets};
pub use requests::{REQUESTS_AT_ONCE, RequestId};
pub use runs::{Close, ClosePolicy, RunBook, RunId, Snapshot, ViewId};
pub use service::{Answer, End, Service};
pub use wasi_artifact::{Artifact, Hash, HashFn, Identity, Role};

const _: () = assert!(MAX_COMPONENT_BYTES == wasi_artifact::MAX_COMPONENT_BYTES);
