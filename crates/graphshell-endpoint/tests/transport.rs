#![cfg(feature = "rpc-channel")]
use std::io;

use graphshell_endpoint::channel::{Serve, Transport};

async fn echo(frame: &[u8]) -> io::Result<Vec<u8>> {
    Ok(frame.iter().rev().copied().collect())
}

fn exercise(mut client: impl Transport, server: impl Serve + Send + 'static, max: usize) {
    let served = std::thread::spawn(move || server.serve(echo));
    assert_eq!(client.call(vec![1, 2, 3]).unwrap(), vec![3, 2, 1]);
    assert_eq!(client.call(Vec::new()).unwrap(), Vec::<u8>::new());
    assert_eq!(client.call(vec![9; max]).unwrap(), vec![9; max]);
    drop(client);
    served
        .join()
        .unwrap()
        .expect("a hang-up ends the channel cleanly");
}

#[cfg(any(unix, windows))]
#[test]
fn pipes_carry_frames() {
    let (client, server) = graphshell_endpoint::channel::pipe::pair(1 << 16).unwrap();
    exercise(client, server, 1 << 16);
}

#[cfg(any(unix, windows))]
#[test]
fn pipes_refuse_an_oversized_frame() {
    let (mut client, server) = graphshell_endpoint::channel::pipe::pair(16).unwrap();
    let served = std::thread::spawn(move || server.serve(echo));
    assert!(client.call(vec![0; 17]).is_err());
    assert!(served.join().unwrap().is_err());
}

#[cfg(feature = "wit-ipc")]
mod ipc {
    use super::*;
    use graphshell_endpoint::channel::ipc::{Server, pair};
    use ipc_channel::ipc::channel;

    #[test]
    fn ipc_carries_frames() {
        let (client, server) = pair(1 << 16).unwrap();
        exercise(client, server, 1 << 16);
    }

    #[test]
    fn a_passed_end_serves() {
        let (client, server) = pair(1 << 16).unwrap();
        let (tx, rx) = channel::<Server>().unwrap();
        tx.send(server).unwrap();
        let server = rx.recv().unwrap();
        exercise(client, server, 1 << 16);
    }

    #[test]
    fn ipc_refuses_an_oversized_frame() {
        let (mut client, server) = pair(16).unwrap();
        let served = std::thread::spawn(move || server.serve(echo));
        assert!(client.call(vec![0; 17]).is_err());
        assert!(served.join().unwrap().is_err());
    }
}
