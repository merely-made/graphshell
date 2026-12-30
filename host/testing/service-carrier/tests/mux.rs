//! Drive both directions even while an established stream is blocked.
use crate::door::Socket;
use crate::service::{IN_FLIGHT, Routes};
use crate::wire::{self, Mux};
use std::future::poll_fn;
use std::io;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt, TokioAsyncReadCompatExt};
use wit_bindgen_wrpc::futures::{StreamExt, stream::FuturesUnordered};
use yamux::{Config, Connection, Mode};

fn driver<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    socket: S,
    mode: Mode,
) -> Connection<Compat<S>> {
    let mut config = Config::default();
    config.set_max_num_streams(IN_FLIGHT);
    config.set_max_connection_receive_window(Some(IN_FLIGHT * yamux::DEFAULT_CREDIT as usize));
    Connection::new(socket.compat(), config, mode)
}

pub fn client(mut socket: Socket) -> (Mux, JoinHandle<()>) {
    let (open, mut next) = mpsc::channel::<oneshot::Sender<Socket>>(IN_FLIGHT);
    let task = tokio::spawn(async move {
        let mut conn = driver(&mut socket, Mode::Client);
        loop {
            tokio::select! {
                request = next.recv() => {
                    let Some(answer) = request else { break };
                    let stream = poll_fn(|cx| conn.poll_new_outbound(cx)).await.unwrap();
                    let _ = answer.send(Box::new(stream.compat()));
                }
                inbound = poll_fn(|cx| conn.poll_next_inbound(cx)) => {
                    assert!(inbound.is_none(), "unexpected inbound stream");
                    return;
                }
            }
        }
        poll_fn(|cx| conn.poll_close(cx)).await.unwrap();
        drop(conn);
        // No callers remain. poll_close flushed GO_AWAY and shut down
        // writing, but the peer may still be flushing control frames.
        // Keep the read half until peer EOF. Run::finish bounds this join.
        tokio::io::copy(&mut socket, &mut tokio::io::sink())
            .await
            .unwrap();
    });
    (Mux(open), task)
}

pub async fn serve(socket: Socket, routes: Routes) -> io::Result<()> {
    let mut conn = driver(socket, Mode::Server);
    let mut pending = FuturesUnordered::new();
    loop {
        tokio::select! {
            stream = poll_fn(|cx| conn.poll_next_inbound(cx)) => {
                let Some(stream) = stream else { return Ok(()) };
                let stream = stream.map_err(io::Error::other)?;
                if pending.len() >= IN_FLIGHT { return Err(io::Error::other("too many calls")); }
                pending.push(wire::serve(Box::new(stream.compat()), &routes, true));
            }
            Some(result) = pending.next(), if !pending.is_empty() => {
                // yamux returns WriteZero to the writer of a reset stream.
                // A failed invocation must not close unrelated streams. The
                // connection driver above still reports transport failures.
                if let Err(error) = result && error.kind() != io::ErrorKind::WriteZero {
                    return Err(error);
                }
            }
        }
    }
}

#[tokio::test]
async fn connection_close_keeps_the_read_half_for_crossing_writes() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // Force the peer's last write to cross the client's shutdown. A client
    // which drops the whole socket after flushing GO_AWAY breaks this write.
    tokio::time::timeout(crate::door::DEADLINE, async {
        let (socket, mut peer) = tokio::io::duplex(256);
        let (mux, task) = client(Box::new(socket));
        drop(mux);
        let mut terminal = Vec::new();
        peer.read_to_end(&mut terminal).await.unwrap();
        assert!(!terminal.is_empty());
        peer.write_all(&terminal).await.unwrap();
        peer.shutdown().await.unwrap();
        task.await.unwrap();
    })
    .await
    .expect("peer close must drain");
}
