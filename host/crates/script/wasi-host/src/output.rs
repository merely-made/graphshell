//! Both WASI generations append to the same bounded capture. Reading it
//! advances a view-local byte offset, never a shared stream position.
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};

use bytes::Bytes;
use guest_sandbox::wasmtime;
use tokio::io::AsyncWrite;
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::p2::{OutputStream, Pollable, StreamError, StreamResult};

use crate::{Exit, Snapshot};

#[derive(Default)]
pub(crate) struct Cursor {
    stdout: usize,
    stderr: usize,
}

#[derive(Clone)]
pub(crate) struct Pipes {
    pub out: Capture,
    pub err: Capture,
}

impl Pipes {
    pub fn new(limit: usize) -> Self {
        Self {
            out: Capture::new(limit),
            err: Capture::new(limit),
        }
    }

    pub fn read(&self, cursor: &mut Cursor, max: usize, exit: Option<&Exit>) -> Snapshot {
        let out = self.out.next(&mut cursor.stdout, max);
        let err = self.err.next(&mut cursor.stderr, max);
        Snapshot {
            stdout: out.bytes,
            stderr: err.bytes,
            at_capacity: out.full || err.full,
            exit: exit.filter(|_| out.drained && err.drained).cloned(),
        }
    }
}

struct Chunk {
    bytes: Vec<u8>,
    drained: bool,
    full: bool,
}

#[derive(Clone)]
pub(crate) struct Capture {
    limit: usize,
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl Capture {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            bytes: Arc::default(),
        }
    }

    fn buffer(&self) -> MutexGuard<'_, Vec<u8>> {
        self.bytes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self, offset: &mut usize, max: usize) -> Chunk {
        let buffer = self.buffer();
        let end = offset.saturating_add(max).min(buffer.len());
        let bytes = buffer[*offset..end].to_vec();
        *offset = end;
        Chunk {
            bytes,
            drained: end == buffer.len(),
            full: buffer.len() == self.limit,
        }
    }
}

impl IsTerminal for Capture {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for Capture {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(self.clone())
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(self.clone())
    }
}

// P2 grants a write permit up front. A full capture stays closed even
// when a reader advances: bytes must still be available to the next view.
#[wasmtime_wasi::async_trait]
impl Pollable for Capture {
    async fn ready(&mut self) {}
}

impl OutputStream for Capture {
    fn check_write(&mut self) -> StreamResult<usize> {
        match self.limit - self.buffer().len() {
            0 => Err(StreamError::Closed),
            remaining => Ok(remaining),
        }
    }

    fn write(&mut self, bytes: Bytes) -> StreamResult<()> {
        let mut buffer = self.buffer();
        if bytes.len() > self.limit - buffer.len() {
            return Err(StreamError::Trap(wasmtime::Error::msg(
                "write exceeds output capture limit",
            )));
        }
        buffer.extend_from_slice(&bytes);
        Ok(())
    }

    fn flush(&mut self) -> StreamResult<()> {
        Ok(())
    }
}

// P3 uses AsyncWrite and can accept a prefix of one write.
impl AsyncWrite for Capture {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut buffer = self.buffer();
        let len = bytes.len().min(self.limit - buffer.len());
        buffer.extend_from_slice(&bytes[..len]);
        Poll::Ready(Ok(len))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}
