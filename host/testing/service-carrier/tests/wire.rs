//! Unary delivery on an already-open byte stream. Upstream decodes the
//! header and the root close. Do not add a second RPC or length envelope.
use crate::door::{DEADLINE, Socket};
use crate::service::Routes;
use graphshell_endpoint::channel::Transport;
use graphshell_endpoint::wit::MAX_FRAME;
use std::io;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use wit_bindgen_wrpc::{
    bytes::BytesMut,
    tokio_util::codec::Decoder,
    wrpc_core::{FrameDecoder, HeaderDecoder},
};

#[derive(Clone, Default)]
pub struct Count(Arc<AtomicUsize>);
impl Count {
    pub fn bytes(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}
struct Meter(Socket, Count);

pub fn metered(socket: Socket) -> (Socket, Count) {
    let count = Count::default();
    (Box::new(Meter(socket, count.clone())), count)
}
impl AsyncRead for Meter {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}
impl AsyncWrite for Meter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = std::task::ready!(Pin::new(&mut self.0).poll_write(cx, buf))?;
        self.1.0.fetch_add(written, Ordering::Relaxed);
        Poll::Ready(Ok(written))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

// Preserve the original frames for the existing generated dispatchers.
// One outstanding call per stream: trailing data is a protocol violation.
async fn read(socket: &mut Socket, request: bool) -> io::Result<Option<(String, Vec<u8>)>> {
    let mut raw = Vec::new();
    let mut input = BytesMut::new();
    let mut scratch = [0; 4096];
    let mut header = HeaderDecoder::default();
    let mut frames = FrameDecoder::new(0);
    let mut instance = (!request).then(String::new);
    loop {
        let capacity = scratch.len().min(MAX_FRAME - raw.len());
        if capacity == 0 {
            return Err(invalid("invocation exceeds budget"));
        }
        let n = socket.read(&mut scratch[..capacity]).await?;
        if n == 0 {
            return if raw.is_empty() {
                Ok(None)
            } else {
                Err(invalid("truncated invocation"))
            };
        }
        raw.extend_from_slice(&scratch[..n]);
        input.extend_from_slice(&scratch[..n]);
        if instance.is_none() {
            let Some(decoded) = header.decode(&mut input).map_err(io::Error::other)? else {
                continue;
            };
            instance = Some(decoded.instance);
        }
        while let Some(frame) = frames.decode(&mut input).map_err(io::Error::other)? {
            if frame.is_empty() {
                if !input.is_empty() {
                    return Err(invalid("trailing frames"));
                }
                return Ok(Some((instance.unwrap(), raw)));
            }
        }
    }
}

pub async fn serve(mut socket: Socket, routes: &Routes, single: bool) -> io::Result<()> {
    while let Some((name, bytes)) = read(&mut socket, true).await? {
        if name == "test:bounded/keyframes@0.1" {
            let probe = routes
                .large
                .as_ref()
                .ok_or_else(|| invalid("unbound transfer"))?;
            probe.send(&bytes, &mut socket).await?;
            if single {
                return socket.shutdown().await;
            }
            continue;
        }
        // Losing the caller cancels the pending call instead of stranding a
        // provider task. A Yamux reset cancels only this invocation.
        let mut byte = [0u8];
        let response = tokio::select! {
            result = routes.dispatch(&name, bytes) => result?,
            next = socket.read(&mut byte) => return match next? {
                0 => Ok(()),
                _ => Err(invalid("pipelined call on a unary stream")),
            }
        };
        if response.len() > MAX_FRAME {
            return Err(invalid("response exceeds budget"));
        }
        socket.write_all(&response).await?;
        socket.flush().await?;
        if single {
            return socket.shutdown().await;
        }
    }
    Ok(())
}

pub type Open = mpsc::Sender<oneshot::Sender<Socket>>;
#[derive(Clone)]
pub struct Mux(pub Open);
impl Mux {
    pub async fn stream(&self) -> io::Result<Socket> {
        let (tx, rx) = oneshot::channel();
        self.0
            .send(tx)
            .await
            .map_err(|_| io::ErrorKind::BrokenPipe)?;
        rx.await.map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}
pub enum Client {
    Plain(Socket),
    Mux(Mux),
}

async fn exchange(socket: &mut Socket, bytes: &[u8]) -> io::Result<Vec<u8>> {
    if bytes.len() > MAX_FRAME {
        return Err(invalid("request exceeds budget"));
    }
    socket.write_all(bytes).await?;
    socket.flush().await?;
    let (_, reply) = read(socket, false)
        .await?
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    Ok(reply)
}

impl Transport for Client {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        // The application adapters are blocking. Their callers always run
        // on a blocking worker, never the driver of the connection.
        Handle::current().block_on(async {
            timeout(DEADLINE, async {
                match self {
                    Client::Plain(socket) => exchange(socket, &frame).await,
                    Client::Mux(mux) => {
                        let mut socket = mux.stream().await?;
                        let reply = exchange(&mut socket, &frame).await?;
                        if socket.read(&mut [0]).await? != 0 {
                            return Err(invalid("second reply"));
                        }
                        Ok(reply)
                    },
                }
            })
            .await?
        })
    }
}
