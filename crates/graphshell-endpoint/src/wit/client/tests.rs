use super::*;
use crate::values::Convert;
use crate::wit::testkit::{Bell, CountdownGate, FixtureEndpoint};
use chirograph::{CapabilityProfile, PresentationCapability, ProtocolVersion, SessionOpen};
use std::task::{Context, Poll, Waker};

type Provider = Service<FixtureEndpoint, CountdownGate>;

fn service(scope: u8) -> Arc<Provider> {
    Arc::new(Service {
        server: Arc::new(Mutex::new(WitServer::new(
            FixtureEndpoint::belled(Bell::default()),
            CountdownGate::new(100),
        ))),
        first: 1,
        scope: [scope; 16],
    })
}

fn open() -> w::SessionOpen {
    SessionOpen {
        version: ProtocolVersion::V1,
        capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
    }
    .convert()
    .unwrap()
}

struct Link(Arc<Provider>);
impl Transport for Link {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        block_on(dispatch(&self.0, &frame))
    }
}

// Intercept a real, generated invocation before its first byte reaches the provider.
#[derive(Default)]
struct Capture {
    frame: Vec<u8>,
}
impl Transport for Capture {
    fn call(&mut self, frame: Vec<u8>) -> io::Result<Vec<u8>> {
        self.frame = frame;
        Err(io::Error::other("interrupted"))
    }
}

#[test]
fn release_refuses_foreign_or_unknown_handles_and_does_not_close_a_successor() {
    let a = service(1);
    let b = service(2);
    let mut calls = Calls::new(Link(a.clone()));
    let (first, _) = calls.open(None, open()).unwrap();
    let (foreign, _) = Calls::new(Link(b.clone())).open(None, open()).unwrap();
    let unknown = ResourceOwn::from([[1; 16].as_slice(), &99u64.to_le_bytes()].concat());
    let refused = calls.close(foreign).unwrap_err();
    assert!(matches!(refused, w::Failure::Refused(_)));
    assert_eq!(calls.close(unknown), Err(refused.clone()));
    assert_eq!(calls.close(ResourceOwn::from(vec![])), Err(refused));
    assert_eq!(a.server.lock().unwrap().open_sessions(), 1);
    assert_eq!(b.server.lock().unwrap().open_sessions(), 1);

    calls.close(first.clone()).unwrap();
    assert_eq!(a.server.lock().unwrap().gate.closed.len(), 1);
    let (next, _) = calls.open(None, open()).unwrap();
    calls.close(first).unwrap();
    assert_eq!(a.server.lock().unwrap().gate.closed.len(), 1);
    calls.take_notice(&next).unwrap();
    calls.close(next).unwrap();
    assert_eq!(a.server.lock().unwrap().gate.closed.len(), 2);
}

#[test]
fn a_lost_reply_is_not_success_and_retry_verifies_the_release() {
    struct Lost(Link);
    impl Transport for Lost {
        fn call(&mut self, request: Vec<u8>) -> io::Result<Vec<u8>> {
            let _ = self.0.call(request)?;
            Err(io::Error::other("lost reply"))
        }
    }
    let provider = service(1);
    let mut calls = Calls::new(Link(provider.clone()));
    let (session, _) = calls.open(None, open()).unwrap();
    let mut lost = Calls::new(Lost(Link(provider.clone())));
    assert!(matches!(
        lost.close(session.clone()),
        Err(w::Failure::Disconnected(_))
    ));
    assert_eq!(provider.server.lock().unwrap().gate.closed.len(), 1);
    calls.close(session).unwrap();
    assert_eq!(provider.server.lock().unwrap().gate.closed.len(), 1);
}

#[test]
fn dispatch_validates_before_open_or_release() {
    let provider = service(1);
    let mut capture = Calls::new(Capture::default());
    assert!(capture.open(None, open()).is_err());
    let mut frame = capture.0.frame;
    frame.push(0);
    assert!(block_on(dispatch(&provider, &frame)).is_err());
    assert_eq!(provider.server.lock().unwrap().open_sessions(), 0);

    let mut calls = Calls::new(Link(provider.clone()));
    let (session, _) = calls.open(None, open()).unwrap();
    let mut capture = Calls::new(Capture::default());
    assert!(capture.close(session).is_err());
    let mut frame = capture.0.frame;
    for len in 0..frame.len() {
        assert!(block_on(dispatch(&provider, &frame[..len])).is_err());
    }
    frame.push(0);
    assert!(block_on(dispatch(&provider, &frame)).is_err());
    let server = provider.server.lock().unwrap();
    assert_eq!(server.open_sessions(), 1);
    assert!(server.gate.closed.is_empty());
}

#[test]
fn pending_call_keeps_its_arguments_and_release_wakes_it_without_stalling_a_sibling() {
    let provider = service(1);
    let mut calls = Calls::new(Link(provider.clone()));
    let (one, _) = calls.open(None, open()).unwrap();
    let (two, _) = calls.open(None, open()).unwrap();
    let mut capture = Calls::new(Capture::default());
    assert!(capture.wait_notice(&one).is_err());
    let mut wait = std::pin::pin!(dispatch(&provider, &capture.0.frame));
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Signal(AtomicBool);
    impl std::task::Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let signal = Arc::new(Signal(AtomicBool::new(false)));
    let waker = Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    for _ in 0..2 {
        assert!(wait.as_mut().poll(&mut cx).is_pending());
    }
    assert_eq!(calls.take_notice(&two), Ok(None));
    assert!(!signal.0.load(Ordering::SeqCst));
    calls.close(one).unwrap();
    assert!(signal.0.load(Ordering::SeqCst));
    assert!(matches!(wait.as_mut().poll(&mut cx), Poll::Ready(Ok(_))));
    assert_eq!(calls.take_notice(&two), Ok(None));
    calls.close(two).unwrap();
    assert_eq!(provider.server.lock().unwrap().open_sessions(), 0);
}

#[test]
fn discovery_framing_and_direct_provider_agree() {
    struct Meter {
        provider: Link,
        bytes: (usize, usize),
    }
    impl Transport for Meter {
        fn call(&mut self, request: Vec<u8>) -> io::Result<Vec<u8>> {
            let sent = request.len();
            let reply = self.provider.call(request)?;
            self.bytes = (sent, reply.len());
            Ok(reply)
        }
    }
    let provider = service(1);
    let direct = provider.server.lock().unwrap().discover(None).unwrap();
    let mut calls = Calls::new(Meter {
        provider: Link(provider),
        bytes: (0, 0),
    });
    assert_eq!(calls.discover(None).unwrap(), direct);
    println!(
        "discover(none), wRPC request and response before OS envelope: {:?}",
        calls.0.bytes
    );
}
