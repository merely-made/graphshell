// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! P2.5a verification: the `DocumentScript` API drives a script over a
//! **caller-provided** live `ScriptedDom` (the seam the meerkat content actor
//! consumes), the script mutates that DOM, and the caller reads the mutations back
//! for rendering. Also checks the conflict / unknown-node / declined paths and that
//! `detach` returns the mutated DOM. Quotas are exercised by `tests/guarded.rs`;
//! here the focus is the external-DOM round trip.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use document_host::{DocumentScript, Fetching, Grant, NetFetcher, NetResponse, Quota, TurnOutcome};
use genet_scripted_dom::{NodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LayoutDomMut, LocalName, Namespace, QualName};

fn echo(url: &str) -> NetResponse {
    NetResponse {
        status: 200,
        content_type: Some("text/plain".into()),
        body: format!("fetched:{url}"),
    }
}

/// A backend that answers after `.0`.
struct SlowFetcher(Duration);
impl NetFetcher for SlowFetcher {
    fn fetch(&self, url: String) -> Fetching {
        let after = self.0;
        Box::pin(async move {
            tokio::time::sleep(after).await;
            Ok(echo(&url))
        })
    }
}

/// A stub network backend for the fetch test: echoes the requested URL (the real
/// backend, netfetcher/errand, lives in the meerkat content actor).
struct EchoFetcher;
impl NetFetcher for EchoFetcher {
    fn fetch(&self, url: String) -> Fetching {
        Box::pin(std::future::ready(Ok(echo(&url))))
    }
}

fn doc_wasm() -> PathBuf {
    let p = std::env::var("DOC_HOST_GUEST_WASM").unwrap_or_else(|_| {
        "guest/target/wasm32-wasip2/release/document_core_guest.wasm".to_string()
    });
    let path = PathBuf::from(&p);
    assert!(
        path.exists(),
        "guest component missing at {p}; build it: cd guest && cargo build --target wasm32-wasip2 --release"
    );
    path
}

fn qual(local: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(local))
}

/// Build `<body><p>Hello</p></body>`; return (dom, body id, first text node id).
fn page() -> (ScriptedDom, NodeId, NodeId) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let body = dom.create_element(qual("body"));
    dom.append_child(root, body);
    let p = dom.create_element(qual("p"));
    dom.append_child(body, p);
    let t = dom.create_text("Hello");
    dom.append_child(p, t);
    (dom, body, t)
}

fn text_of(dom: &ScriptedDom, id: NodeId) -> Option<String> {
    dom.text(id).map(|s| s.to_string())
}

#[test]
fn script_mutates_a_caller_provided_dom_and_reads_back() {
    let (dom, body, t1) = page();
    let body_count_before = dom.dom_children(body).count();
    assert_eq!(body_count_before, 1, "body starts with one <p>");

    let mut script = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        Quota::default(),
        None,
        Vec::new(),
    )
    .expect("attach should succeed under the full grant");
    assert_eq!(script.revision(), 0);

    // The guest's "set" edits the first #text node.
    let out = script
        .deliver_event("set", "Edited via node-id")
        .expect("set turn");
    assert_eq!(
        out,
        TurnOutcome::Applied(1),
        "set should apply and bump the revision"
    );
    assert_eq!(
        text_of(script.dom(), t1).as_deref(),
        Some("Edited via node-id"),
        "the live DOM the caller renders reflects the script's edit"
    );

    // "append" adds a <p> under <body>.
    let out = script.deliver_event("append", "").expect("append turn");
    assert_eq!(out, TurnOutcome::Applied(2));
    assert_eq!(
        script.dom().dom_children(body).count(),
        2,
        "a <p> was appended"
    );

    // The error paths surface as semantic outcomes (no WIT types leaked).
    assert_eq!(
        script.deliver_event("bad-id", "").expect("bad-id turn"),
        TurnOutcome::UnknownNode(u64::MAX),
    );
    assert!(
        matches!(
            script
                .deliver_event("frobnicate", "")
                .expect("decline turn"),
            TurnOutcome::Refused(_)
        ),
        "an unknown event kind is declined by the guest",
    );
    // A rejected turn left the revision where the last applied turn put it.
    assert_eq!(script.revision(), 2);

    // detach returns the mutated DOM to the caller.
    let dom = script
        .detach()
        .expect("detach runs deactivate + returns the DOM");
    assert_eq!(
        dom.dom_children(body).count(),
        2,
        "detached DOM keeps the appended <p>"
    );
    assert_eq!(text_of(&dom, t1).as_deref(), Some("Edited via node-id"));
}

#[test]
fn precompiled_cwasm_attaches_and_drives_without_codegen() {
    // P2.6 AOT: compile the guest to a `.cwasm`, then attach from it (a `deserialize`
    // load — no Cranelift on the hot path) and drive a turn. The precompiled path
    // mutates the live DOM exactly like the JIT `.wasm` path.
    let cwasm = document_host::precompile_to_cwasm(&doc_wasm()).expect("precompile to cwasm");
    let path = std::env::temp_dir().join(format!("doc-core-aot-{}.cwasm", std::process::id()));
    std::fs::write(&path, &cwasm).expect("write cwasm");

    // D4: a `.cwasm` loads only against the record of the host build.
    use document_host::mod_loader::{
        AdmissionLevel, ModCapability, ModManifest, ModType, admit_wasm, hash_bytes,
    };
    let manifest = ModManifest::new("aot", "aot", ModType::Wasm, vec![], vec![], vec![]);
    let mut record = admit_wasm(
        &manifest,
        "0",
        &doc_wasm(),
        AdmissionLevel::Conformant,
        &[ModCapability::Network],
        None,
    )
    .expect("admit");
    let (dom, _body, _t) = page();
    assert!(
        DocumentScript::attach(&path, dom, &Grant::allow_all(), Quota::default(), None, vec![])
            .is_err(),
        "an unrecorded .cwasm is refused"
    );
    record.note_build(hash_bytes(&cwasm));

    let (dom, _body, t1) = page();
    let mut script = DocumentScript::attach_pinned(
        &path,
        &record,
        dom,
        &Grant::allow_all(),
        Quota::default(),
        None,
        Vec::new(),
    )
    .expect("attach from a precompiled .cwasm");
    assert_eq!(
        script.deliver_event("set", "Edited via AOT").expect("turn"),
        TurnOutcome::Applied(1),
    );
    assert_eq!(text_of(script.dom(), t1).as_deref(), Some("Edited via AOT"));
    let _ = script.detach();
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_granted_script_fetches_through_the_async_net_import() {
    // §11.7-7: the guest awaits the host's `net.fetch` and writes the response into the
    // DOM. `net` is granted via `allow_all`; without it the guest —
    // which imports `net` — would fail to instantiate.
    let (dom, _body, t1) = page();
    let fetcher: Arc<dyn NetFetcher> = Arc::new(EchoFetcher);
    let mut script = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        Quota::default(),
        Some(fetcher),
        vec!["example.com".to_string()],
    )
    .expect("attach with net granted");
    let out = script
        .deliver_event("fetch", "https://example.com/x")
        .expect("fetch turn");
    assert_eq!(out, TurnOutcome::Applied(1));
    assert_eq!(
        text_of(script.dom(), t1).as_deref(),
        Some("fetched:https://example.com/x"),
        "the injected fetcher's response landed in the live DOM",
    );
}

#[test]
fn a_cross_origin_fetch_is_refused_by_the_origin_gate() {
    // §E1 origin-scoped net: `net` is granted and a backend is wired, but the
    // instance's allowlist is example.com, so a fetch to a third-party host is
    // refused at the host boundary (the credentialed-SSRF / exfil channel is closed).
    let (dom, _body, t1) = page();
    let fetcher: Arc<dyn NetFetcher> = Arc::new(EchoFetcher);
    let mut script = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        Quota::default(),
        Some(fetcher),
        vec!["example.com".to_string()],
    )
    .expect("attach with net granted");
    let out = script
        .deliver_event("fetch", "https://attacker.test/leak")
        .expect("turn completes");
    assert!(
        matches!(out, TurnOutcome::Refused(_)),
        "a fetch outside the allowlist is refused, not performed (got {out:?})",
    );
    assert_eq!(
        text_of(script.dom(), t1).as_deref(),
        Some("Hello"),
        "the live DOM is untouched: no third-party response landed",
    );
}

#[test]
fn the_per_turn_fetch_cap_refuses_a_flood_and_resets_each_turn() {
    // §A6: a turn may issue at most `max_fetches_per_turn` fetches. The guest's
    // `fetch-twice` does two in one turn, so a cap of 1 refuses the turn; a cap of 2
    // lets it through; and the budget resets, so a fresh turn fetches again.
    let url = "https://example.com/x";
    let origins = vec!["example.com".to_string()];

    // Cap of 1: the second fetch in the turn is refused.
    let (dom, _b, _t) = page();
    let fetcher: Arc<dyn NetFetcher> = Arc::new(EchoFetcher);
    let quota = Quota {
        max_fetches_per_turn: 1,
        ..Quota::default()
    };
    let mut tight = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        quota,
        Some(fetcher),
        origins.clone(),
    )
    .expect("attach");
    let out = tight
        .deliver_event("fetch-twice", url)
        .expect("turn completes");
    assert!(
        matches!(out, TurnOutcome::Refused(_)),
        "cap=1 refuses two fetches (got {out:?})"
    );

    // Cap of 2: both fetches in the turn succeed, and a later turn fetches again
    // (the per-turn budget reset).
    let (dom, _b, t1) = page();
    let fetcher: Arc<dyn NetFetcher> = Arc::new(EchoFetcher);
    let quota = Quota {
        max_fetches_per_turn: 2,
        ..Quota::default()
    };
    let mut roomy = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        quota,
        Some(fetcher),
        origins,
    )
    .expect("attach");
    assert_eq!(
        roomy.deliver_event("fetch-twice", url).expect("turn 1"),
        TurnOutcome::Applied(1)
    );
    // A second turn: the budget reset, so it fetches again rather than staying spent.
    assert_eq!(
        roomy.deliver_event("fetch-twice", url).expect("turn 2"),
        TurnOutcome::Applied(2)
    );
    assert_eq!(
        text_of(roomy.dom(), t1).as_deref(),
        Some("fetched:https://example.com/x")
    );
}

/// A reading for the guest runtime plan, not a check: which backend ran, how long an attach
/// takes (compile, instantiate and `activate`), and how long one `set` turn takes once attached.
/// Run it with `--ignored --nocapture`.
#[test]
#[ignore = "a timing reading for the guest runtime plan"]
fn timing_of_attach_and_turns() {
    use std::time::Instant;

    const ATTACHES: usize = 10;
    const TURNS: u64 = 2000;

    let mut attach_ms = Vec::new();
    let mut turn_us = Vec::new();
    for _ in 0..ATTACHES {
        let (dom, _body, t1) = page();
        let started = Instant::now();
        let mut script = DocumentScript::attach(
            &doc_wasm(),
            dom,
            &Grant::allow_all(),
            Quota::default(),
            None,
            Vec::new(),
        )
        .expect("attach");
        attach_ms.push(started.elapsed().as_secs_f64() * 1e3);

        let started = Instant::now();
        for turn in 1..=TURNS {
            let out = script.deliver_event("set", "timed").expect("set turn");
            // Each timed turn did its work: the revision moved.
            assert_eq!(out, TurnOutcome::Applied(turn));
        }
        turn_us.push(started.elapsed().as_secs_f64() * 1e6 / TURNS as f64);
        assert_eq!(text_of(script.dom(), t1).as_deref(), Some("timed"));
    }
    attach_ms.sort_by(f64::total_cmp);
    turn_us.sort_by(f64::total_cmp);
    println!(
        "document timing: backend={} attaches={ATTACHES} turns={TURNS} attach_ms={:.2} turn_us={:.2} (medians)",
        if wasmtime::Engine::new(&document_host::engine_config()).unwrap().is_pulley() {
            "pulley"
        } else {
            "compiler"
        },
        attach_ms[ATTACHES / 2],
        turn_us[ATTACHES / 2],
    );
}

/// A script over a slow backend, its deadline well under the backend's delay.
fn slow(delay: Duration, fetch_wait: Duration) -> (DocumentScript, NodeId) {
    let (dom, _body, text) = page();
    let quota = Quota {
        epoch_deadline_ticks: 60, // 300 ms
        fetch_wait,
        ..Quota::default()
    };
    let script = DocumentScript::attach(
        &doc_wasm(),
        dom,
        &Grant::allow_all(),
        quota,
        Some(Arc::new(SlowFetcher(delay))),
        vec!["example.com".to_string()],
    )
    .expect("attach");
    (script, text)
}

#[test]
fn a_fetch_longer_than_the_deadline_is_not_the_scripts_own_time() {
    let (mut script, text) = slow(Duration::from_millis(900), Duration::from_secs(20));
    let out = script.deliver_event("fetch", "https://example.com/x").expect("turn");
    assert_eq!(out, TurnOutcome::Applied(1));
    assert_eq!(text_of(script.dom(), text).as_deref(), Some("fetched:https://example.com/x"));
}

#[test]
fn two_fetches_of_one_turn_run_at_once() {
    let delay = Duration::from_millis(1500);
    let (mut script, text) = slow(delay, Duration::from_secs(20));
    let started = Instant::now();
    let out = script
        .deliver_event("fetch-both", "https://example.com/a https://example.com/b")
        .expect("turn");
    assert_eq!(out, TurnOutcome::Applied(1));
    assert!(started.elapsed() < delay * 2, "they overlapped: {:?}", started.elapsed());
    assert_eq!(
        text_of(script.dom(), text).as_deref(),
        Some("fetched:https://example.com/a fetched:https://example.com/b")
    );
}

#[test]
fn a_fetch_past_its_own_limit_is_an_error_and_the_script_lives() {
    let (mut script, _text) = slow(Duration::from_secs(600), Duration::from_millis(400));
    let out = script.deliver_event("fetch", "https://example.com/x").expect("turn");
    assert!(matches!(&out, TurnOutcome::Refused(why) if why.contains("no response within")), "{out:?}");
    assert_eq!(script.deliver_event("set", "still here").expect("turn"), TurnOutcome::Applied(1));
}

#[test]
fn an_open_fetch_does_not_excuse_a_runaway() {
    let (mut script, _text) = slow(Duration::from_secs(600), Duration::from_secs(600));
    let started = Instant::now();
    assert!(script.deliver_event("fetch-and-spin", "https://example.com/x").is_err());
    assert!(started.elapsed() < Duration::from_secs(60));
}
