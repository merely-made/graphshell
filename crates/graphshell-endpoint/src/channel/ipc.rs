use std::io;

use ipc_channel::IpcError;
use ipc_channel::ipc::{IpcBytesReceiver, IpcBytesSender, bytes_channel};
use serde::{Deserialize, Serialize};

use super::{Serve, Transport, bad};

#[derive(Serialize, Deserialize)]
pub struct Client {
    tx: IpcBytesSender,
    rx: IpcBytesReceiver,
    max: usize,
}

#[derive(Serialize, Deserialize)]
pub struct Server {
    rx: IpcBytesReceiver,
    tx: IpcBytesSender,
    max: usize,
}

/// A paired client and server with a per-message receive limit in bytes.
/// # Errors
/// Returns the OS error if either direction cannot be opened.
pub fn pair(max: usize) -> io::Result<(Client, Server)> {
    let (client_tx, server_rx) = bytes_channel()?;
    let (server_tx, client_rx) = bytes_channel()?;
    Ok((
        Client {
            tx: client_tx,
            rx: client_rx,
            max,
        },
        Server {
            rx: server_rx,
            tx: server_tx,
            max,
        },
    ))
}

fn recv(rx: &IpcBytesReceiver, max: usize) -> io::Result<Option<Vec<u8>>> {
    match rx.recv() {
        Ok(frame) if frame.len() > max => {
            Err(bad(format!("message of {} bytes, over {max}", frame.len())))
        },
        Ok(frame) => Ok(Some(frame)),
        Err(IpcError::Disconnected) => Ok(None),
        Err(IpcError::Io(e)) => Err(e),
        Err(e) => Err(io::Error::other(e.to_string())),
    }
}

impl Transport for Client {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        self.tx.send(&frame)?;
        recv(&self.rx, self.max)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "provider hung up"))
    }
}

impl Serve for Server {
    fn serve(self, reply: impl AsyncFn(&[u8]) -> io::Result<Vec<u8>>) -> io::Result<()> {
        let Self { rx, tx, max } = self;
        super::messages(move || recv(&rx, max), |frame| tx.send(frame), reply)
    }
}

#[cfg(all(feature = "wrpc", feature = "wit-testkit"))]
#[test]
fn pending_generated_wait_observes_delivery_hangup_and_illegal_pipelining() {
    super::pending::exercise(pair, |client, frame| client.tx.send(frame));
}
