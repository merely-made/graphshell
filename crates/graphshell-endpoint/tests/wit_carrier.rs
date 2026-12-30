#![cfg(all(feature = "wrpc", feature = "wit-testkit", any(unix, windows)))]

use chirograph::{
    CapabilityProfile, Carrier, CarrierRequestBody, PresentationCapability, ProtocolVersion,
    SessionOpen,
};
use graphshell_endpoint::channel::{Serve, Transport};
use graphshell_endpoint::wit::testkit::{
    CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint, Transcript, assert_outcomes, run,
};
use graphshell_endpoint::wit::{Calls, MAX_FRAME, WitCarrier, WitServer, serve};

type Server = WitServer<FixtureEndpoint, CountdownGate>;

fn server() -> Server {
    WitServer::new(
        FixtureEndpoint::default(),
        CountdownGate::new(CALLS_BEFORE_REVOCATION),
    )
}

fn over(client: impl Transport, end: impl Serve + Send + 'static) -> (Transcript, Server) {
    let provider = std::thread::spawn(move || {
        let s = server();
        serve(s, end).expect("the channel ends cleanly")
    });
    let mut carrier = WitCarrier::new(Calls::new(client));
    let transcript = run(&mut carrier);
    drop(carrier);
    (transcript, provider.join().unwrap())
}

fn pipes() -> (Transcript, Server) {
    let (client, end) = graphshell_endpoint::channel::pipe::pair(MAX_FRAME).unwrap();
    over(client, end)
}

#[test]
fn the_script_runs_over_pipes() {
    let (transcript, served) = pipes();
    assert_outcomes(&transcript);
    assert_eq!(served.gate.closed.len(), 1);
    assert_eq!(served.open_sessions(), 0);
}

#[cfg(feature = "wit-ipc")]
#[test]
fn ipc_and_a_passed_end_match_pipes() {
    use graphshell_endpoint::channel::ipc::{Server as End, pair};
    use ipc_channel::ipc::channel;

    let (reference, _) = pipes();
    let (client, end) = pair(MAX_FRAME).unwrap();
    assert_eq!(over(client, end).0, reference);

    let (client, end) = pair(MAX_FRAME).unwrap();
    let (tx, rx) = channel::<End>().unwrap();
    tx.send(end).unwrap();
    assert_eq!(over(client, rx.recv().unwrap()).0, reference);
}

#[test]
fn a_channel_end_closes_its_sessions() {
    let (client, end) = graphshell_endpoint::channel::pipe::pair(MAX_FRAME).unwrap();
    let provider = std::thread::spawn(move || {
        let s = server();
        serve(s, end).unwrap()
    });
    let mut carrier = WitCarrier::new(Calls::new(client));
    for _ in 0..2 {
        let open = CarrierRequestBody::Open(Box::new(SessionOpen {
            version: ProtocolVersion::V1,
            capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
        }));
        let _ = carrier.request(open);
    }
    drop(carrier);
    let served = provider.join().unwrap();
    assert_eq!(served.open_sessions(), 0);
    assert_eq!(served.gate.closed.len(), 1);
}

#[test]
fn a_provider_that_goes_is_a_disconnect() {
    let (client, end) = graphshell_endpoint::channel::pipe::pair(MAX_FRAME).unwrap();
    drop(end);
    let mut carrier = WitCarrier::new(Calls::new(client));
    let reply = carrier.request(CarrierRequestBody::Discover);
    assert!(
        reply.as_ref().is_err_and(|e| e.is_disconnected()),
        "{reply:?}"
    );
}
