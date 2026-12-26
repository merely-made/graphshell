use super::*;

#[test]
fn a_server_error_page_is_the_only_answer_to_its_request() {
    let mut server = mockito::Server::new();
    let gone = server
        .mock("GET", "/gone")
        .with_status(410)
        .with_header("content-type", "text/html")
        .with_body("<p>gone")
        .create();
    let url = format!("{}/gone", server.url());
    let (actor, updates) = spawn_fetcher_with_admission(
        wake(),
        Stores::in_memory(),
        ClientFetchPolicy {
            error_pages: true,
            ..ClientFetchPolicy::default()
        },
        bounded(1, 0, WAIT),
    )
    .unwrap();
    assert!(actor.command(page(31, url.clone())));
    match next_update(&updates) {
        FetchUpdate::ErrorPage(error) => {
            assert_eq!((error.request, error.status), (31, 410));
            assert_eq!(error.url, url);
            assert_eq!(error.page.bytes, b"<p>gone");
        },
        _ => panic!("expected the server's own page"),
    }
    gone.assert();
    assert!(actor.close_and_join().unwrap().tasks.is_clean());
    assert!(matches!(
        updates.try_recv(),
        Err(TryRecvError::Disconnected)
    ));
}

struct RefusesHarm;

impl netfetcher::RequestFilter for RefusesHarm {
    fn judge(&self, asked: &netfetcher::Asked<'_>) -> netfetcher::Verdict {
        match asked.url.path() {
            "/harm" => netfetcher::Verdict::Block,
            _ => netfetcher::Verdict::Pass,
        }
    }
}

#[test]
fn a_page_that_a_filter_refuses_says_which_address_it_was() {
    let mut server = mockito::Server::new();
    let harm = format!("{}/harm", server.url());
    let start = server
        .mock("GET", "/start")
        .with_status(302)
        .with_header("location", &harm)
        .create();
    let never = server.mock("GET", "/harm").expect(0).create();
    let stores = Stores {
        filter: std::sync::Arc::new(RefusesHarm),
        ..Stores::in_memory()
    };
    let policy = ClientFetchPolicy::default();
    let (actor, updates) =
        spawn_fetcher_with_admission(wake(), stores, policy, bounded(1, 0, WAIT)).unwrap();
    let url = format!("{}/start", server.url());
    assert!(actor.command(page(32, url.clone())));
    match next_update(&updates) {
        FetchUpdate::RefusedPage(answer) => {
            assert_eq!((answer.request, answer.url), (32, url));
            assert_eq!(answer.refused, harm);
        },
        _ => panic!("expected the refused address"),
    }
    start.assert();
    never.assert();
}

struct Unplugged(std::sync::Arc<Network>);

impl netfetcher::Transport for Unplugged {
    fn send(&self, _request: netfetcher::WireRequest) -> netfetcher::TransportFuture<'_> {
        Box::pin(async { Err(WireError::Offline) })
    }

    fn network(&self) -> &std::sync::Arc<Network> {
        &self.0
    }
}

#[test]
fn every_kind_of_page_says_that_it_was_not_loaded_offline() {
    let stores = Stores {
        transport: Some(std::sync::Arc::new(Unplugged(crate::tests::unplugged()))),
        ..Stores::in_memory()
    };
    let policy = ClientFetchPolicy::default();
    let (actor, updates) =
        spawn_fetcher_with_admission(wake(), stores, policy, bounded(1, 2, WAIT)).unwrap();
    for (id, url) in [
        (41, "http://tree.example/"),
        (42, "gemini://tree.example/"),
        (43, "gopher://tree.example/"),
    ] {
        assert!(actor.command(page(id, url.into())));
        match next_update(&updates) {
            FetchUpdate::UnreachedPage(answer) => {
                assert_eq!((answer.request, answer.url.as_str()), (id, url));
                assert_eq!(answer.why, WireError::Offline);
            },
            _ => panic!("expected the reason"),
        }
    }
}

#[test]
fn admission_sheds_overflow_without_contacting_the_second_origin() {
    let server = StalledHttp::start();
    let url_a = server.url("/active");
    let url_b = server.url("/overflow");
    let (actor, updates) = actor(bounded(1, 0, WAIT));

    assert!(actor.command(page(11, url_a.clone())));
    assert_eq!(server.next_request(), "/active");
    assert!(!actor.command(page(12, url_b.clone())));
    match next_update(&updates) {
        FetchUpdate::Page(outcome) => {
            assert_eq!(outcome.request, 12);
            assert_eq!(outcome.url, url_b);
            assert!(matches!(outcome.result, Err(FetchFailure::Failed(_))));
        },
        _ => panic!("expected correlated overflow page result"),
    }
    assert!(matches!(server.seen.try_recv(), Err(TryRecvError::Empty)));

    let report = actor.close_and_join().unwrap();
    assert_eq!(report.overloaded, 1);
    assert_eq!(report.tasks.joined(), 1);
    assert!(report.tasks.is_clean());
    assert!(matches!(next_update(&updates), FetchUpdate::Page(_)));
}

#[test]
fn rejected_duplicate_id_is_latest_intent_and_suppresses_older_completion() {
    let server = StalledHttp::start();
    let old_url = server.url("/old-intent");
    let latest_url = server.url("/latest-intent");
    let (actor, updates) = actor(bounded(1, 0, WAIT));
    assert!(actor.command(page(15, old_url.clone())));
    assert_eq!(server.next_request(), "/old-intent");

    assert!(!actor.command(page(15, latest_url.clone())));
    match next_update(&updates) {
        FetchUpdate::Page(outcome) => {
            assert_eq!(outcome.request, 15);
            assert_eq!(outcome.url, latest_url);
            assert!(matches!(outcome.result, Err(FetchFailure::Failed(_))));
        },
        _ => panic!("expected rejected latest-intent completion"),
    }
    server.release_one();
    let report = actor.close_and_join().unwrap();
    assert_eq!(report.overloaded, 1);
    assert_eq!(report.tasks.joined(), 1);
    assert!(report.tasks.is_clean());
    assert!(matches!(
        updates.try_recv(),
        Err(TryRecvError::Disconnected)
    ));
}

#[test]
fn concurrent_same_id_admission_leaves_only_the_latest_completion_registered() {
    let (actor, updates) = actor(bounded(2, 2, WAIT));
    let barrier = Arc::new(Barrier::new(3));
    let mut callers = Vec::new();
    for url in ["http://127.0.0.1/left", "http://127.0.0.1/right"] {
        let (shared, out, barrier) = (actor.shared.clone(), actor.out.clone(), barrier.clone());
        let url = url.to_owned();
        callers.push(thread::spawn(move || {
            barrier.wait();
            shared.admit(page(16, url), &out)
        }));
    }
    barrier.wait();
    let admissions: Vec<_> = callers
        .into_iter()
        .map(|caller| caller.join().unwrap())
        .collect();
    let current = actor
        .shared
        .pages
        .lock()
        .unwrap()
        .get(&16)
        .and_then(Weak::upgrade)
        .expect("one current exact-ID completion");
    assert!(!current.terminal.load(Ordering::Acquire));
    match &current.key {
        Key::Page { url, .. } => assert!(url.ends_with("/left") || url.ends_with("/right")),
        _ => panic!("page request ID mapped to another operation kind"),
    }
    drop(admissions);
    let _ = actor.close_and_join().unwrap();
    let _ = updates.try_recv();
}

#[test]
fn queued_request_expires_before_transport_contact() {
    let server = StalledHttp::start();
    let active_url = server.url("/held");
    let queued_url = server.url("/must-not-open");
    let (actor, updates) = actor(bounded(1, 1, Duration::from_millis(150)));

    assert!(actor.command(page(21, active_url)));
    assert_eq!(server.next_request(), "/held");
    assert!(actor.command(page(22, queued_url.clone())));
    match next_update(&updates) {
        FetchUpdate::Page(outcome) => {
            assert_eq!(outcome.request, 22);
            assert_eq!(outcome.url, queued_url);
            assert!(matches!(outcome.result, Err(FetchFailure::Failed(_))));
        },
        _ => panic!("expected correlated queued timeout result"),
    }
    assert!(matches!(server.seen.try_recv(), Err(TryRecvError::Empty)));

    let report = actor.close_and_join().unwrap();
    assert_eq!(report.queue_timeouts, 1);
    assert_eq!(report.tasks.joined(), 2);
    assert!(report.tasks.is_clean());
    assert!(matches!(next_update(&updates), FetchUpdate::Page(_)));
}

#[test]
fn queued_cancel_is_terminal_and_never_opens_its_origin() {
    let server = StalledHttp::start();
    let first_url = server.url("/active");
    let cancelled_url = server.url("/queued-cancelled");
    let (actor, updates) = actor(bounded(1, 1, WAIT));

    assert!(actor.command(page(51, first_url)));
    assert_eq!(server.next_request(), "/active");
    assert!(actor.command(page(52, cancelled_url.clone())));
    assert!(actor.command(FetchCommand::CancelPage { request: 52 }));
    match next_update(&updates) {
        FetchUpdate::Page(outcome) => {
            assert_eq!(outcome.request, 52);
            assert!(matches!(outcome.result, Err(FetchFailure::Cancelled)));
        },
        _ => panic!("expected correlated queued cancellation result"),
    }
    assert!(matches!(server.seen.try_recv(), Err(TryRecvError::Empty)));
    let report = actor.close_and_join().unwrap();
    assert_eq!(report.admitted, 2);
    assert_eq!(report.tasks.joined() + report.discarded_before_spawn, 2);
    assert!(report.tasks.is_clean());
    assert!(matches!(next_update(&updates), FetchUpdate::Page(_)));
}

#[test]
fn zero_active_disables_work_and_zero_queue_sheds_instead_of_waiting() {
    let server = StalledHttp::start();
    let url = server.url("/disabled");
    let (actor, updates) = actor(bounded(0, 3, WAIT));

    assert!(!actor.command(page(61, url.clone())));
    match next_update(&updates) {
        FetchUpdate::Page(outcome) => {
            assert_eq!(outcome.request, 61);
            assert_eq!(outcome.url, url);
            assert!(matches!(outcome.result, Err(FetchFailure::Failed(_))));
        },
        _ => panic!("expected correlated disabled-capacity result"),
    }
    assert!(matches!(server.seen.try_recv(), Err(TryRecvError::Empty)));
    let report = actor.close_and_join().unwrap();
    assert_eq!(report.overloaded, 1);
    assert_eq!(report.tasks.joined(), 0);
    assert!(report.tasks.is_clean());
}

#[test]
fn invalid_capacity_and_zero_queue_deadline_are_rejected_before_startup() {
    let stores = Stores::in_memory();
    for admission in [
        bounded(usize::MAX, 1, WAIT),
        bounded(1, usize::MAX, WAIT),
        bounded(1, 1, Duration::ZERO),
    ] {
        assert!(
            spawn_fetcher_with_admission(
                wake(),
                stores.clone(),
                ClientFetchPolicy::default(),
                admission,
            )
            .is_err()
        );
    }
    assert!(
        spawn_fetcher_with_admission(
            wake(),
            stores,
            ClientFetchPolicy {
                max_page_bytes: 0,
                ..ClientFetchPolicy::default()
            },
            bounded(1, 0, Duration::ZERO),
        )
        .is_err()
    );
}
