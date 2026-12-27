mod cross;
#[cfg(feature = "ipc")]
pub mod ipc;
#[cfg(any(unix, windows))]
pub mod pipe;
mod value;
mod wait;

pub use cross::Cross;
pub use value::*;
pub use wait::block_on;

use std::io;

pub trait Transport {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>>;
}

pub trait Serve {
    fn serve(self, reply: impl FnMut(&[u8]) -> io::Result<Vec<u8>>) -> io::Result<()>;
}
