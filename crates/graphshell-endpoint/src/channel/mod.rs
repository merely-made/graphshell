//! Native qualification only. A message is one complete unary wRPC exchange.
//! The OS adapters own message limits and hang-up, not WIT codecs or dispatch.
#[cfg(feature = "wit-ipc")]
pub mod ipc;
#[cfg(all(test, feature = "wrpc", feature = "wit-testkit"))]
mod pending;
#[cfg(any(unix, windows))]
pub mod pipe;

use crate::Cross;
use std::io::{self, Cursor};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use wit_bindgen_wrpc::{
    bytes::{Bytes, BytesMut},
    tokio_util::codec::Decoder,
    wrpc_core::{FrameDecoder, Framed, Header, HeaderDecoder, Invoke},
};

pub use pollster::block_on;

impl Cross<Bytes> for Vec<u8> {
    fn cross(self) -> Bytes {
        self.into()
    }
}
impl Cross<Vec<u8>> for Bytes {
    fn cross(self) -> Vec<u8> {
        self.into()
    }
}

pub trait Transport: Send {
    /// # Errors
    /// Returns an error on a failed send or an absent or oversized reply.
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>>;
}

/// A binding may dispatch several independent calls concurrently. Unary
/// pipe and IPC transports still serialize on each individual connection.
pub trait Serve {
    /// # Errors
    /// Returns the first transport or service error.
    fn serve(self, reply: impl AsyncFn(&[u8]) -> io::Result<Vec<u8>>) -> io::Result<()>;
}

// A quiet notice wait must not keep a dead peer's sessions alive. Receive
// independently, with one slot of backpressure. A unary channel has only
// one outstanding call: unexpected pipelining is a protocol error.
fn messages(
    mut read: impl FnMut() -> io::Result<Option<Vec<u8>>> + Send + 'static,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
    mut reply: impl AsyncFnMut(&[u8]) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let (sender, mut frames) = tokio::sync::mpsc::channel(1);
    std::thread::Builder::new().spawn(move || {
        loop {
            match read() {
                Ok(Some(input)) => {
                    if sender.blocking_send(Ok(input)).is_err() {
                        break;
                    }
                },
                Ok(None) => break,
                Err(e) => {
                    let _ = sender.blocking_send(Err(e));
                    break;
                },
            }
        }
    })?;
    block_on(async {
        while let Some(input) = frames.recv().await {
            let input = input?;
            tokio::select! {
                biased;
                answer = reply(&input) => write(&answer?)?,
                next = frames.recv() => {
                    return match next {
                        None => Ok(()),
                        Some(Err(e)) => Err(e),
                        Some(Ok(_)) => Err(bad("concurrent requests on a unary channel".into())),
                    };
                }
            }
        }
        Ok(())
    })
}

fn bad(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// One closed root per message. In particular an appended invocation cannot
// smuggle an otherwise valid first call past the pre-dispatch check.
fn unary(mut input: BytesMut) -> io::Result<()> {
    let mut decoder = FrameDecoder::new(0);
    while let Some(data) = decoder.decode_eof(&mut input).map_err(io::Error::other)? {
        if data.is_empty() && input.is_empty() {
            return Ok(());
        }
        if data.is_empty() {
            break;
        }
    }
    Err(bad("expected one closed wRPC root".into()))
}

pub type Invocation<'a> = Framed<&'a [u8], &'a mut Vec<u8>>;

/// Validate a bounded upstream invocation before dispatching its arguments.
///
/// # Errors
/// Rejects missing headers, truncated or extra frames, and nested paths.
pub fn request<'a>(
    frame: &'a [u8],
    reply: &'a mut Vec<u8>,
) -> io::Result<(Header, Invocation<'a>)> {
    let mut input = BytesMut::from(frame);
    let header = HeaderDecoder::default()
        .decode_eof(&mut input)
        .map_err(io::Error::other)?
        .ok_or_else(|| bad("missing wRPC header".into()))?;
    let args = &frame[frame.len() - input.len()..];
    unary(input)?;
    Ok((header, Framed::new(reply, args)))
}

// wRPC polls its reader before flushing its writer. Bridge that single
// flush to a blocking, bounded message transport on the caller's thread.
struct Exchange<'a, T> {
    transport: &'a mut T,
    out: Vec<u8>,
    reply: Option<Cursor<Vec<u8>>>,
    waiting: Option<Waker>,
}

impl<T: Transport> AsyncRead for Exchange<'_, T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if let Some(reply) = self.reply.as_mut() {
            return Pin::new(reply).poll_read(cx, buf);
        }
        self.waiting = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl<T: Transport> AsyncWrite for Exchange<'_, T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.reply.is_some() {
            return Poll::Ready(Err(bad("second request".into())));
        }
        self.out.extend_from_slice(buf);
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.out.is_empty() {
            let request = std::mem::take(&mut self.out);
            let response = self.transport.call(request)?;
            unary(BytesMut::from(response.as_slice()))?;
            self.reply = Some(Cursor::new(response));
            if let Some(waker) = self.waiting.take() {
                waker.wake();
            }
        }
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_flush(cx)
    }
}

/// Each generated unary method gets its own upstream framing state.
pub fn caller(transport: &mut impl Transport) -> impl Invoke + '_ {
    let (rx, tx) = tokio::io::split(Exchange {
        transport,
        out: Vec::new(),
        reply: None,
        waiting: None,
    });
    Framed::new(tx, rx)
}
