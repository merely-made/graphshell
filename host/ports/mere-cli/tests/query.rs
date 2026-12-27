use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

const MERE: &str = env!("CARGO_BIN_EXE_mere");

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(MERE)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn local_query_preserves_unbound_and_escaped_cells() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("data.ttl"),
        "<urn:book> <urn:title> \"Ada | Grace\\nVol. 1\" .",
    )
    .unwrap();
    fs::write(
        dir.path().join("read.rq"),
        "SELECT ?title ?missing WHERE { <urn:book> <urn:title> ?title }",
    )
    .unwrap();
    let result = run(
        dir.path(),
        &["query", "--graph", "data.ttl", "--query", "read.rq"],
    );
    assert!(result.status.success(), "{:?}", result.stderr);
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap(),
        json!([["Ada | Grace\nVol. 1", null]])
    );
}

#[test]
fn a_format_keeps_the_types_of_an_answer() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("data.ttl"),
        "<urn:book> <urn:title> \"Ada, or 1\"@en ; <urn:pages> 208 .",
    )
    .unwrap();
    let ask = |query: &str, format: &[&str]| {
        fs::write(dir.path().join("read.rq"), query).unwrap();
        let args = ["query", "--graph", "data.ttl", "--query", "read.rq"];
        let result = run(dir.path(), &[&args, format].concat());
        let text = |bytes| String::from_utf8(bytes).unwrap();
        match result.status.success() {
            true => Ok(text(result.stdout)),
            false => Err(text(result.stderr)),
        }
    };
    let rows = "SELECT ?title ?pages { ?book <urn:title> ?title ; <urn:pages> ?pages }";
    assert_eq!(
        ask(rows, &["--format", "tsv"]).unwrap(),
        "?title\t?pages\n\"Ada, or 1\"@en\t208\n"
    );
    assert_eq!(
        ask(rows, &["--format", "csv"]).unwrap(),
        "title,pages\r\n\"Ada, or 1\",208\r\n"
    );
    let typed: Value = serde_json::from_str(&ask(rows, &["--format", "json"]).unwrap()).unwrap();
    assert_eq!(
        typed["results"]["bindings"][0]["pages"],
        json!({
            "type": "literal",
            "value": "208",
            "datatype": "http://www.w3.org/2001/XMLSchema#integer"
        })
    );

    let graph = "CONSTRUCT { ?book <urn:length> ?pages } { ?book <urn:pages> ?pages }";
    assert_eq!(ask(graph, &[]).unwrap(), "<urn:book> <urn:length> 208 .\n");
    assert_eq!(
        ask(graph, &["--format", "ntriples"]).unwrap(),
        "<urn:book> <urn:length> \"208\"^^<http://www.w3.org/2001/XMLSchema#integer> .\n"
    );

    let yes = "ASK { ?book <urn:pages> 208 }";
    assert_eq!(ask(yes, &[]).unwrap(), "[[\"true\"]]\n");
    assert_eq!(
        ask(yes, &["--format", "json"]).unwrap(),
        "{\"head\":{},\"boolean\":true}"
    );

    for (query, format, refusal) in [
        (rows, "turtle", "Turtle cannot hold rows"),
        (yes, "csv", "SPARQL Results in CSV cannot hold a yes or no"),
        (graph, "json", "SPARQL Results in JSON cannot hold a graph"),
    ] {
        let error = ask(query, &["--format", format]).unwrap_err();
        assert!(error.contains(refusal), "{error}");
    }
}

#[cfg(feature = "test-identity")]
#[test]
fn a_build_without_a_carrier_refuses_it_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    fs::write(path("data.ttl"), "<urn:a> <urn:b> <urn:c> .").unwrap();
    fs::write(path("q.rq"), "SELECT * { ?s ?p ?o }").unwrap();
    fs::write(path("owner.seed"), "01".repeat(32)).unwrap();
    fs::write(path("reader.seed"), "02".repeat(32)).unwrap();
    let contact = run(
        dir.path(),
        &["--identity-seed", "reader.seed", "contact", "--out", "reader.contact"],
    );
    assert!(contact.status.success(), "{}", String::from_utf8_lossy(&contact.stderr));
    let built = [
        ("iroh", cfg!(feature = "iroh")),
        ("i2p", cfg!(feature = "i2p")),
        ("reticulum", cfg!(feature = "reticulum")),
        ("webrtc", cfg!(feature = "webrtc")),
    ];
    for (via, _) in built.iter().filter(|(_, built)| !built) {
        let invite = format!("{via}.invite");
        let result = run(
            dir.path(),
            &[
                "--identity-seed", "owner.seed", "serve", "--graph", "data.ttl",
                "--allow-query", "q.rq", "--contact", "reader.contact", "--invite", &invite,
                "--via", via, "--listen", "127.0.0.1:9",
            ],
        );
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{via} served in a build without it");
        assert!(stderr.contains(&format!("--features {via}")), "{stderr}");
        assert!(!path(&invite).exists(), "no invitation for a carrier that never bound");
    }
}
