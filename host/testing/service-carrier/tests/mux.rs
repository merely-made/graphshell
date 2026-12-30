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

type Driver = Connection<Compat<Socket>>;
fn driver(socket: Socket, mode: Mode) -> Driver {
    let mut config = Config::default();
    config.set_max_num_streams(IN_FLIGHT);
    config.set_max_connection_receive_window(Some(IN_FLIGHT * yamux::DEFAULT_CREDIT as usize));
    Connection::new(socket.compat(), config, mode)
}

pub fn client(socket: Socket) -> (Mux, JoinHandle<()>) {
    let mut conn = driver(socket, Mode::Client);
    let (open, mut next) = mpsc::channel::<oneshot::Sender<Socket>>(IN_FLIGHT);
    let task = tokio::spawn(async move {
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
