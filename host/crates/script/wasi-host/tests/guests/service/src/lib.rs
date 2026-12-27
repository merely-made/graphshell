use wasip3::http::client;
use wasip3::http::types::{ErrorCode, Fields, Method, Request, Response, Scheme};
use wasip3::wit_bindgen::{self, StreamReader};
use wasip3::{wit_future, wit_stream};

wasip3::http::service::export!(Service);

struct Service;

impl wasip3::exports::http::handler::Guest for Service {
    async fn handle(request: Request) -> Result<Response, ErrorCode> {
        let path = request.get_path_with_query().unwrap_or_default();
        println!("asked for {path}");
        match path.as_str() {
            "/echo" => Ok(echo(request)),
            "/fetch" => fetch(&request).await,
            "/hoard" => hoard(&request).await,
            "/drip" => Ok(answer(
                200,
                body(|mut out| async move {
                    out.write_all(b"drip".to_vec()).await;
                    std::future::pending::<()>().await;
                }),
            )),
            "/flood" => Ok(answer(
                200,
                body(|mut out| async move {
                    while out.write_all(vec![b'x'; 1 << 16]).await.is_empty() {}
                }),
            )),
            "/late" => {
                wit_bindgen::spawn_local(async {
                    wasip3::clocks::monotonic_clock::wait_for(50_000_000).await;
                    println!("done late");
                });
                Ok(answer(204, None))
            },
            "/trap" => panic!("asked to"),
            "/refuse" => Err(ErrorCode::HttpRequestDenied),
            _ => Ok(answer(404, None)),
        }
    }
}

fn body<F: Future<Output = ()> + 'static>(
    write: impl FnOnce(wit_bindgen::StreamWriter<u8>) -> F,
) -> Option<StreamReader<u8>> {
    let (out, body) = wit_stream::new();
    wit_bindgen::spawn_local(write(out));
    Some(body)
}

fn answer(status: u16, body: Option<StreamReader<u8>>) -> Response {
    let (trailers, promised) = wit_future::new(|| Ok(None));
    drop(trailers);
    let (response, _sent) = Response::new(Fields::new(), body, promised);
    response.set_status_code(status).unwrap();
    response
}

fn echo(request: Request) -> Response {
    let headers = Fields::new();
    let method = format!("{:?}", request.get_method());
    headers.append("x-method", method.as_bytes()).unwrap();
    for value in request.get_headers().get("x-ask") {
        headers.append("x-ask", &value).unwrap();
    }
    let (_, received) = wit_future::new(|| Ok(()));
    let (body, trailers) = Request::consume_body(request, received);
    let (response, _sent) = Response::new(headers, Some(body), trailers);
    response
}

async fn hoard(request: &Request) -> Result<Response, ErrorCode> {
    let mut held = Vec::new();
    loop {
        match fetch(request).await {
            Ok(response) => {
                let (_, received) = wit_future::new(|| Ok(()));
                held.push(Response::consume_body(response, received));
            },
            Err(error) => {
                let headers = Fields::new();
                headers
                    .append("x-held", held.len().to_string().as_bytes())
                    .unwrap();
                headers
                    .append("x-why", format!("{error:?}").as_bytes())
                    .unwrap();
                let (_, promised) = wit_future::new(|| Ok(None));
                return Ok(Response::new(headers, None, promised).0);
            },
        }
    }
}

async fn fetch(request: &Request) -> Result<Response, ErrorCode> {
    let to = request.get_headers().get("x-to").pop().unwrap_or_default();
    let to = String::from_utf8(to).unwrap();
    let (scheme, rest) = to.split_once("://").unwrap();
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (trailers, promised) = wit_future::new(|| Ok(None));
    drop(trailers);
    let (request, _sent) = Request::new(Fields::new(), None, promised, None);
    request.set_method(&Method::Get).unwrap();
    request
        .set_scheme(Some(&match scheme {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            other => Scheme::Other(other.to_owned()),
        }))
        .unwrap();
    request.set_authority(Some(authority)).unwrap();
    request
        .set_path_with_query(Some(&format!("/{path}")))
        .unwrap();
    match client::send(request).await {
        Ok(response) => Ok(response),
        Err(error) => {
            println!("could not fetch: {error:?}");
            Err(error)
        },
    }
}
