use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpListener;
use std::thread;

use rustls::{ServerConfig, ServerConnection, StreamOwned, pki_types::PrivatePkcs8KeyDer};

use super::*;

fn identity() -> Arc<ServerConfig> {
    let pair = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let key = PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der());
    Arc::new(
        ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![pair.cert.der().clone()], key.into())
            .unwrap(),
    )
}

fn listen() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("gemini://{}/", listener.local_addr().unwrap());
    (listener, url)
}

// Count request bytes independently of TCP connections, including when
// pin verification terminates a handshake before the request is sent.
fn serve(
    listener: &TcpListener,
    config: &Arc<ServerConfig>,
    reply: impl Into<Vec<u8>>,
    stop: Option<Arc<AtomicBool>>,
) -> thread::JoinHandle<String> {
    let listener = listener.try_clone().unwrap();
    let config = config.clone();
    let reply = reply.into();
    thread::spawn(move || {
        let timeout = Duration::from_secs(5);
        let started = Instant::now();
        let tcp = loop {
            match listener.accept() {
                Ok((tcp, _)) => break tcp,
                Err(error)
                    if error.kind() == ErrorKind::WouldBlock && started.elapsed() < timeout =>
                {
                    thread::sleep(Duration::from_millis(2));
                },
                Err(error) => panic!("Expected Gemini connection. {error}"),
            }
        };
        tcp.set_nonblocking(false).unwrap();
        tcp.set_read_timeout(Some(timeout)).unwrap();
        tcp.set_write_timeout(Some(timeout)).unwrap();
        let mut tls = StreamOwned::new(ServerConnection::new(config).unwrap(), tcp);
        let mut line = String::new();
        if BufReader::new(&mut tls).read_line(&mut line).is_err() || line.is_empty() {
            return line;
        }
        tls.write_all(&reply).unwrap();
        tls.flush().unwrap();
        if let Some(stop) = stop {
            stop.store(true, Ordering::Release);
            let _ = tls.read(&mut [0u8]);
        } else {
            tls.conn.send_close_notify();
            let _ = tls.flush();
        }
        line
    })
}

fn visit(url: &str, file: &Path, accepted: Option<&Change>) -> Report {
    load(
        url,
        file,
        &AtomicBool::new(false),
        accepted,
        Policy::default(),
        |_| Access::Allowed,
    )
}

#[test]
fn direct_and_redirected_exclusions_never_dial_and_access_is_live() {
    let profile = tempfile::tempdir().unwrap();
    let pins = profile.path().join("pins");
    let (source, from) = listen();
    let (target, to) = listen();
    let https = to.replacen("gemini:", "https:", 1);
    let config = identity();

    for url in [&https, &https.replace("https:", "http:")] {
        let report = visit(url, &pins, None);
        assert_eq!(report.result, Err(Failure::MissingTransport));
        assert_eq!(
            report.hops,
            [Hop {
                address: url.to_owned(),
                admission: Err(Failure::MissingTransport)
            }]
        );
    }
    assert!(!pins.exists());
    for (destination, access, expected) in [
        (&https, Access::Allowed, Failure::MissingTransport),
        (&to, Access::Disabled, Failure::Disabled),
        (&to, Access::Offline, Failure::Offline),
    ] {
        let server = serve(&source, &config, format!("30 {destination}\r\n"), None);
        let mut calls = 0;
        let report = load(
            &from,
            &pins,
            &AtomicBool::new(false),
            None,
            Policy::default(),
            |_| {
                calls += 1;
                if calls == 1 { Access::Allowed } else { access }
            },
        );
        assert_eq!(server.join().unwrap(), format!("{from}\r\n"));
        assert_eq!(report.result, Err(expected.clone()));
        assert_eq!(
            report.hops,
            [
                Hop {
                    address: from.clone(),
                    admission: Ok(())
                },
                Hop {
                    address: destination.clone(),
                    admission: Err(expected)
                },
            ]
        );
        assert_eq!(target.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    }

    let redirect = serve(&source, &config, format!("30 {to}\r\n"), None);
    let control = serve(
        &target,
        &config,
        b"20 text/markdown; charset=utf-8\r\n[link](relative)\xff".to_vec(),
        None,
    );
    let report = visit(&from, &pins, None);
    assert_eq!(redirect.join().unwrap(), format!("{from}\r\n"));
    assert_eq!(control.join().unwrap(), format!("{to}\r\n"));
    assert!(report.hops.iter().all(|hop| hop.admission.is_ok()));
    assert_eq!(
        report.result,
        Ok(Page {
            address: to,
            mime: "text/markdown; charset=utf-8".into(),
            body: b"[link](relative)\xff".to_vec(),
            code: 20,
        })
    );
}

#[test]
fn changed_leaf_requires_the_exact_visible_decision_before_a_request() {
    let profile = tempfile::tempdir().unwrap();
    let file = profile.path().join("a/pins");
    let other = profile.path().join("b/pins");
    let (listener, url) = listen();
    let old = identity();
    let new = identity();
    let exchange =
        |path: &Path, config: &Arc<ServerConfig>, accepted: Option<&Change>, request: bool| {
            let server = serve(&listener, config, "20 text/gemini\r\n# hello", None);
            let report = visit(&url, path, accepted);
            assert_eq!(
                server.join().unwrap(),
                if request {
                    format!("{url}\r\n")
                } else {
                    String::new()
                }
            );
            report.result
        };
    exchange(&file, &old, None, true).unwrap();
    let first = std::fs::read(&file).unwrap();
    exchange(&file, &old, None, true).unwrap();
    exchange(&other, &new, None, true).unwrap();
    let Err(Failure::Changed(change)) = exchange(&file, &new, None, false) else {
        panic!("missing change")
    };
    assert_ne!(change.pinned, change.seen);
    assert_eq!(
        exchange(&file, &new, None, false),
        Err(Failure::Changed(change.clone()))
    );
    assert!(matches!(
        exchange(&file, &identity(), Some(&change), false),
        Err(Failure::Changed(_))
    ));
    assert_eq!(std::fs::read(&file).unwrap(), first);
    exchange(&file, &new, Some(&change), true).unwrap();
    exchange(&file, &new, None, true).unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        std::fs::read(&other).unwrap()
    );
    assert!(matches!(
        exchange(&file, &old, Some(&change), false),
        Err(Failure::Changed(_))
    ));
}

#[test]
fn prompts_and_transport_errors_preserve_successful_admission() {
    let profile = tempfile::tempdir().unwrap();
    let file = profile.path().join("pins");
    let (listener, url) = listen();
    let config = identity();
    for (reply, failure) in [
        (
            "11 password\r\n",
            Failure::Input {
                prompt: "password".into(),
                sensitive: true,
            },
        ),
        (
            "60 identity\r\n",
            Failure::CertificateRequired("identity".into()),
        ),
        (
            "51 gone\r\n",
            Failure::Status {
                code: 51,
                meta: "gone".into(),
            },
        ),
    ] {
        let server = serve(&listener, &config, reply, None);
        let report = visit(&url, &file, None);
        assert_eq!(server.join().unwrap(), format!("{url}\r\n"));
        assert_eq!(report.result, Err(failure));
        assert_eq!(report.hops[0].admission, Ok(()));
    }
    let server = serve(&listener, &config, "invalid\r\n", None);
    let report = visit(&url, &file, None);
    assert_eq!(server.join().unwrap(), format!("{url}\r\n"));
    assert_eq!(report.hops[0].admission, Ok(()));
    assert!(matches!(report.result, Err(Failure::Exchange(_))));
}

#[test]
fn stopped_load_drops_the_pending_read_and_bad_storage_fails_closed() {
    let profile = tempfile::tempdir().unwrap();
    let file = profile.path().join("pins");
    let (listener, url) = listen();
    let stop = Arc::new(AtomicBool::new(false));
    let server = serve(
        &listener,
        &identity(),
        "20 text/gemini\r\n# partial",
        Some(stop.clone()),
    );
    let report = load(&url, &file, &stop, None, Policy::default(), |_| {
        Access::Allowed
    });
    assert_eq!(report.result, Err(Failure::Cancelled));
    assert_eq!(server.join().unwrap(), format!("{url}\r\n"));
    std::fs::write(&file, "truncated").unwrap();
    assert!(matches!(
        visit(&url, &file, None).result,
        Err(Failure::Trust(_))
    ));
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}
