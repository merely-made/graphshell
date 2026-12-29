use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mere"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn success(result: Output) -> Value {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn disk_and_both_shape_languages() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(
        dir.join("data.ttl"),
        "<urn:a> <urn:knows> <urn:b> . <urn:b> <urn:knows> <urn:a> .",
    )
    .unwrap();
    fs::write(
        dir.join("query.rq"),
        "SELECT ?friend { <urn:a> <urn:knows> ?friend }",
    )
    .unwrap();
    let args = [
        "query", "--graph", "data.ttl", "--query", "query.rq", "--index", "cache",
    ];
    assert_eq!(success(run(dir, &args)), json!([["urn:b"]]));
    assert_eq!(success(run(dir, &args)), success(run(dir, &args[..5])));
    fs::write(dir.join("rules.ttl"),"@prefix sh: <http://www.w3.org/ns/shacl#> . <urn:P> sh:targetNode <urn:a> ; sh:property [ sh:path <urn:knows> ; sh:node <urn:P> ] .").unwrap();
    for mode in ["least", "greatest"] {
        let v = success(run(
            dir,
            &[
                "validate",
                "--graph",
                "data.ttl",
                "--shapes",
                "rules.ttl",
                "--recursion",
                mode,
            ],
        ));
        assert_eq!(v["conforms"], mode == "greatest");
        assert_eq!(v["recursion"], mode);
    }
    fs::write(dir.join("rules.shex"), "<urn:P> { <urn:knows> IRI }").unwrap();
    let check = [
        "validate",
        "--graph",
        "data.ttl",
        "--shapes",
        "rules.shex",
        "--shape-map",
        "map.txt",
    ];
    assert!(!run(dir, &check[..5]).status.success());
    for (name, ok) in [("a", true), ("missing", false)] {
        fs::write(dir.join("map.txt"), format!("<urn:{name}>@<urn:P>")).unwrap();
        let report = success(run(dir, &check));
        assert_eq!(report["checked"], 1);
        assert_eq!(report["conforms"], ok);
        assert_eq!(report["findings"].as_array().unwrap().is_empty(), ok);
    }
    let schema = json!({
        "type": "Schema",
        "shapes": [{
            "type": "ShapeDecl", "id": "urn:P",
            "shapeExpr": {"type":"Shape", "expression": {
                "type":"TripleConstraint", "predicate":"urn:knows",
                "valueExpr":{"type":"NodeConstraint", "nodeKind":"iri"}
            }}
        }]
    });
    fs::write(dir.join("rules.shexj"), schema.to_string()).unwrap();
    fs::write(dir.join("map.txt"), "<urn:a>@<urn:P>").unwrap();
    let mut json_check = check.to_vec();
    json_check[4] = "rules.shexj";
    assert_eq!(success(run(dir, &json_check))["conforms"], true);
    json_check.extend(["--recursion", "greatest"]);
    assert!(!run(dir, &json_check).status.success());
}

#[test]
fn only_an_explicit_endpoint_and_binding_leave_the_machine() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::write(dir.join("data.ttl"), "<urn:private> <urn:p> 1 .").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sparql", listener.local_addr().unwrap());
    let args = [
        "query",
        "--graph",
        "data.ttl",
        "--query",
        "query.rq",
        "--service",
        &url,
    ];
    let clause = format!("SERVICE <{url}> {{ ?s <urn:name> ?name }}");
    let write = |more: &str| {
        fs::write(
            dir.join("query.rq"),
            format!("SELECT ?name WHERE {{ ?s <urn:p> 1 . {clause} {more} }}"),
        )
        .unwrap()
    };
    write("SERVICE <http://127.0.0.1:1/other> { ?s <urn:q> ?o }");
    assert!(!run(dir, &args).status.success());
    listener.set_nonblocking(true).unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    write("");
    let mut expired = args.to_vec();
    expired.extend(["--timeout-seconds", "0"]);
    assert!(!run(dir, &expired).status.success());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    for allowed in [false, true] {
        let socket = listener.try_clone().unwrap();
        let worker = std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let mut stream = loop {
                if let Ok((s, _)) = socket.accept() {
                    break s;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "expected a granted POST"
                );
                std::thread::sleep(Duration::from_millis(5));
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut len = 0;
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                    len = n.parse().unwrap();
                }
            }
            let mut buf = vec![0; len];
            reader.read_exact(&mut buf).unwrap();
            let answer = r#"{"head":{"vars":["s","name"]},"results":{"bindings":[{"s":{"type":"uri","value":"urn:private"},"name":{"type":"literal","value":"A"}}]}}"#;
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/sparql-results+json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",answer.len()).unwrap();
            url::form_urlencoded::parse(&buf)
                .find(|(k, _)| k == "query")
                .unwrap()
                .1
                .into_owned()
        });
        let mut flags = args.to_vec();
        let grant = format!("s={url}");
        if allowed {
            flags.extend(["--send-value", grant.as_str()]);
        }
        let result = run(dir, &flags);
        let body = worker.join().unwrap();
        assert_eq!(body.contains("urn:private"), allowed, "{body}");
        assert_eq!(success(result), json!([["A"]]));
    }
}
