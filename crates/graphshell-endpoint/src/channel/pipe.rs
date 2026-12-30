use std::io::{self, PipeReader, PipeWriter, Read, Write};

use super::{Serve, Transport, bad};

pub struct Client {
    tx: PipeWriter,
    rx: PipeReader,
    max: usize,
}

pub struct Server {
    rx: PipeReader,
    tx: PipeWriter,
    max: usize,
}

/// A paired client and server with a per-message receive limit in bytes.
/// # Errors
/// Returns the OS error if either direction cannot be opened.
pub fn pair(max: usize) -> io::Result<(Client, Server)> {
    let (server_rx, client_tx) = io::pipe()?;
    let (client_rx, server_tx) = io::pipe()?;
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

fn write_frame(w: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    let len = u32::try_from(frame.len()).map_err(|_| bad("frame over 4 GiB".into()))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(frame)?;
    w.flush()
}

fn read_frame(r: &mut impl Read, max: usize) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0; 4];
    if r.read(&mut len[..1])? == 0 {
        return Ok(None);
    }
    r.read_exact(&mut len[1..])?;
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        return Err(bad(format!("frame of {len} bytes, over {max}")));
    }
    let mut frame = vec![0; len];
    r.read_exact(&mut frame)?;
    Ok(Some(frame))
}

impl Transport for Client {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        write_frame(&mut self.tx, &frame)?;
        read_frame(&mut self.rx, self.max)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "provider hung up"))
    }
}

impl Serve for Server {
    fn serve(self, reply: impl AsyncFn(&[u8]) -> io::Result<Vec<u8>>) -> io::Result<()> {
        let Self {
            mut rx,
            mut tx,
            max,
        } = self;
        super::messages(
            move || read_frame(&mut rx, max),
            |frame| write_frame(&mut tx, frame),
            reply,
        )
    }
}

#[test]
fn disconnect_interrupts_a_pending_invocation() {
    use std::{sync::mpsc, time::Duration};
    let (mut client, server) = pair(32).unwrap();
    let (entered, started) = mpsc::channel();
    let (done, ended) = mpsc::channel();
    let task = std::thread::spawn(move || {
        let result = server.serve(async |_| {
            entered.send(()).unwrap();
            std::future::pending().await
        });
        done.send(result).unwrap();
    });
    write_frame(&mut client.tx, &[1]).unwrap();
    started.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(client);
    ended.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    task.join().unwrap();
}

#[test]
fn partial_length_is_not_a_clean_hangup() {
    assert!(read_frame(&mut &[1, 2][..], 32).is_err());
}

#[cfg(all(feature = "wrpc", feature = "wit-testkit"))]
#[test]
fn pending_generated_wait_observes_delivery_hangup_and_illegal_pipelining() {
    super::pending::exercise(pair, |client, frame| write_frame(&mut client.tx, frame));
}
