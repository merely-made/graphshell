use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;

use super::case::{Endpoint, Mode, Server, ServerKind};
use super::wire::{self, Fields, Message};
use crate::Result;

type Routes = BTreeMap<(String, String), Endpoint>;

pub fn start(server: &Server) -> Result<SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    if server.kind == ServerKind::Closed {
        return Ok(address);
    }
    let routes: Arc<Routes> = Arc::new(
        server
            .endpoints
            .iter()
            .map(|to| {
                (
                    (to.method.to_ascii_uppercase(), to.path.clone()),
                    to.clone(),
                )
            })
            .collect(),
    );
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let routes = routes.clone();
            std::thread::spawn(move || {
                if let Err(error) = answer(&stream, &routes) {
                    eprintln!("a test server dropped its caller: {error}");
                }
            });
        }
    });
    Ok(address)
}

fn answer(mut stream: &TcpStream, routes: &Routes) -> Result<()> {
    let request = Message::read(stream, false, true)?;
    let mut words = request.start.split(' ');
    let (Some(method), Some(path)) = (words.next(), words.next()) else {
        return Err("no request line".into());
    };
    let mut status = 200;
    let mut headers = Fields::new();
    let mut body = Vec::new();
    let mut framed = false;
    match routes.get(&(method.to_owned(), path.to_owned())) {
        None => status = 404,
        Some(to) if to.mode == Mode::EchoBody => body.clone_from(&request.body),
        Some(to) if to.mode == Mode::EchoHeaders => headers = echoed(&request, method, path),
        Some(to) => {
            status = to.response.status;
            headers.extend(to.response.headers.clone());
            match &to.response.chunks {
                None => body.extend_from_slice(to.response.body.as_bytes()),
                Some(chunks) => {
                    framed = true;
                    headers.push(("Transfer-Encoding".into(), "chunked".into()));
                    let names: Vec<_> = to.response.trailers.keys().map(String::as_str).collect();
                    if !names.is_empty() {
                        headers.push(("Trailer".into(), names.join(", ")));
                    }
                    body = wire::chunked(chunks, to.response.trailers.clone().into_iter());
                },
            }
        },
    }
    if !framed {
        headers.push(("Content-Length".into(), body.len().to_string()));
    }
    headers.push(("Connection".into(), "close".into()));
    let body = if method == "HEAD" { &[][..] } else { &body[..] };
    wire::write(
        &mut stream,
        &format!("HTTP/1.1 {status} Test"),
        &headers,
        body,
    )?;
    Ok(())
}

fn echoed(request: &Message, method: &str, path: &str) -> Fields {
    let mut headers = vec![
        ("x-request-method".to_owned(), method.to_owned()),
        ("x-request-path".to_owned(), path.to_owned()),
    ];
    let mut seen = Vec::new();
    for (name, _) in &request.headers {
        let name = name.to_ascii_lowercase();
        if seen.contains(&name) {
            continue;
        }
        for (other, value) in &request.headers {
            if other.eq_ignore_ascii_case(&name) {
                headers.push((format!("x-echo-{name}"), value.clone()));
            }
        }
        seen.push(name);
    }
    for (name, value) in &request.trailers {
        headers.push((
            format!("x-trailer-{}", name.to_ascii_lowercase()),
            value.clone(),
        ));
    }
    headers
}
