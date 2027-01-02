//! Exercise the real generated wait and provider cleanup across each
//! unary transport. Synchronize at the provider, not by sleeping.
use super::{Serve, Transport};
use crate::values::Convert;
use crate::wit::testkit::{Bell, CountdownGate, FixtureEndpoint};
use crate::wit::{Calls, Failure, MAX_FRAME, SessionCalls, SessionGate, WitServer, serve};
use chirograph::{
    CapabilityProfile, PresentationCapability, ProjectionSession, ProtocolVersion, SessionOpen,
    SessionOpened,
};
use std::{io, sync::mpsc, task::Waker, thread, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Watched {
    gate: CountdownGate,
    parked: mpsc::Sender<()>,
    closed: mpsc::Sender<ProjectionSession>,
}

impl SessionGate for Watched {
    fn open(&mut self, open: SessionOpen) -> Result<(ProjectionSession, SessionOpened), Failure> {
        self.gate.open(open)
    }
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure> {
        self.gate.recheck(session)
    }
    fn wake_on_lapse(&mut self, session: &ProjectionSession, waker: &Waker) -> bool {
        self.parked.send(()).unwrap();
        self.gate.wake_on_lapse(session, waker)
    }
    fn closed(&mut self, session: &ProjectionSession) {
        self.gate.closed(session);
        self.closed.send(session.clone()).unwrap();
    }
}

struct Link<F>(F);
impl<F: FnMut(Vec<u8>) -> io::Result<Vec<u8>> + Send> Transport for Link<F> {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        self.0(frame)
    }
}

#[derive(Clone, Copy)]
enum Action {
    Notify,
    Disconnect,
    Pipeline,
}

pub(super) fn exercise<C: Transport, S: Serve + Send + 'static>(
    pair: fn(usize) -> io::Result<(C, S)>,
    send: fn(&mut C, &[u8]) -> io::Result<()>,
) {
    for action in [Action::Notify, Action::Disconnect, Action::Pipeline] {
        let (mut client, end) = pair(MAX_FRAME).unwrap();
        let (parked, waiting) = mpsc::channel();
        let (closed, closures) = mpsc::channel();
        let (done, ended) = mpsc::channel();
        let bell = Bell::default();
        let endpoint = FixtureEndpoint::belled(bell.clone());
        let provider = thread::spawn(move || {
            let gate = Watched {
                gate: CountdownGate::new(100),
                parked,
                closed,
            };
            let result = serve(WitServer::new(endpoint, gate), end);
            done.send(result.map(|s| s.open_sessions())).unwrap();
        });
        let open = || {
            SessionOpen {
                version: ProtocolVersion::V1_4,
                capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
            }
            .convert()
            .unwrap()
        };
        let (one, two) = {
            let mut calls = Calls::new(Link(|frame| client.call(frame)));
            (
                calls.open(None, open()).unwrap().0,
                calls.open(None, open()).unwrap().0,
            )
        };
        if matches!(action, Action::Notify) {
            thread::scope(|scope| {
                let task = scope.spawn(move || {
                    let mut calls = Calls::new(client);
                    let notice = calls.wait_notice(&one).unwrap();
                    assert_eq!((notice.epoch, notice.revision), (7, 11));
                    calls.close(one).unwrap();
                    calls.close(two).unwrap();
                });
                waiting.recv_timeout(TIMEOUT).unwrap();
                bell.ring(7, 11);
                assert_eq!(ended.recv_timeout(TIMEOUT).unwrap().unwrap(), 0);
                task.join().unwrap();
            });
        } else {
            // Intercept the generated request *only* to split the blocking
            // call at send. Leave its response unread, as a lost client would.
            let mut frame = Vec::new();
            let mut capture = Calls::new(Link(|bytes| {
                frame = bytes;
                Err(io::ErrorKind::WouldBlock.into())
            }));
            assert!(capture.wait_notice(&one).is_err());
            send(&mut client, &frame).unwrap();
            waiting.recv_timeout(TIMEOUT).unwrap();
            if matches!(action, Action::Pipeline) {
                send(&mut client, &frame).unwrap();
                assert_eq!(
                    ended.recv_timeout(TIMEOUT).unwrap().unwrap_err().kind(),
                    io::ErrorKind::InvalidData
                );
            } else {
                drop(client);
                assert_eq!(ended.recv_timeout(TIMEOUT).unwrap().unwrap(), 0);
            }
        }
        provider.join().unwrap();
        let closed: Vec<_> = closures.try_iter().collect();
        assert_eq!(closed.len(), 2);
        assert_ne!(closed[0], closed[1]);
    }
}
