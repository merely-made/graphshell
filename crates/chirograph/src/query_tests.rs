use super::*;

fn session() -> ProjectionSession {
    ProjectionSession("mere:graph".into())
}

fn rows(count: usize, width: usize) -> Vec<QueryRow> {
    (0..count)
        .map(|i| vec![Some(format!("<urn:row:{i}:{}>", "x".repeat(width))), None])
        .collect()
}

fn vars() -> Vec<String> {
    vec!["s".into(), "o".into()]
}

#[test]
fn a_request_and_a_page_round_trip_through_the_carrier_envelope() {
    let request = CarrierRequest {
        id: 9,
        body: CarrierRequestBody::Query(QueryRequest::first(session(), "SELECT * { ?s ?p ?o }")),
    };
    let wire = crate::wire::encode(&request).unwrap();
    assert_eq!(
        crate::wire::decode::<CarrierRequest>(&wire).unwrap(),
        request
    );
    let CarrierRequestBody::Query(query) = &request.body else {
        unreachable!()
    };
    let page = QueryResponse::page(query, vars(), &rows(3, 1)).unwrap();
    let reply = CarrierResponse {
        id: 9,
        body: Ok(CarrierResponseBody::Query(Box::new(page))),
    };
    let wire = crate::wire::encode(&reply).unwrap();
    assert_eq!(
        crate::wire::decode::<CarrierResponse>(&wire).unwrap(),
        reply
    );
}

#[test]
fn pages_reassemble_the_whole_result_and_the_last_says_so() {
    let all = rows(400, 3000);
    let mut request = QueryRequest::first(session(), "q");
    let mut seen = Vec::new();
    let mut pages = 0;
    loop {
        let page = QueryResponse::page(&request, vars(), &all).unwrap();
        assert_eq!(page.offset as usize, seen.len());
        seen.extend(page.rows.iter().cloned());
        pages += 1;
        match request.next(&page) {
            Some(next) => request = next,
            None => break,
        }
    }
    assert_eq!(seen, all);
    assert!(
        pages > 1,
        "400 rows of ~3 KB need more than one 512 KiB page"
    );
}

#[test]
fn a_page_of_a_different_result_is_refused() {
    let first = QueryResponse::page(
        &QueryRequest::first(session(), "q"),
        vars(),
        &rows(400, 3000),
    )
    .unwrap();
    let next = QueryRequest::first(session(), "q").next(&first).unwrap();
    let changed = rows(401, 3000);
    assert_eq!(
        QueryResponse::page(&next, vars(), &changed),
        Err(QueryPageError::ResultChanged)
    );
}

#[test]
fn a_row_larger_than_the_page_is_refused_not_sent_empty() {
    let mut request = QueryRequest::first(session(), "q");
    request.max_bytes = 64;
    assert!(matches!(
        QueryResponse::page(&request, vars(), &rows(1, 100)),
        Err(QueryPageError::RowExceedsPage { row: 0, .. })
    ));
}

#[test]
fn an_empty_result_is_one_page_and_past_the_end_is_refused() {
    let request = QueryRequest::first(session(), "q");
    let page = QueryResponse::page(&request, vars(), &[]).unwrap();
    assert_eq!((page.total_rows, page.next_offset()), (0, None));
    let mut late = request;
    late.offset = 5;
    assert!(matches!(
        QueryResponse::page(&late, vars(), &rows(5, 1)),
        Err(QueryPageError::OffsetPastEnd {
            offset: 5,
            total_rows: 5
        })
    ));
}

#[test]
fn a_full_page_stays_under_the_native_message_frame() {
    let all: Vec<QueryRow> = (0..2000)
        .map(|_| vec![Some("\"\\".repeat(200)), Some("\n".repeat(100))])
        .collect();
    let page = QueryResponse::page(&QueryRequest::first(session(), "q"), vars(), &all).unwrap();
    assert!(page.next_offset().is_some(), "the result spans pages");
    let reply = CarrierResponse {
        id: 1,
        body: Ok(CarrierResponseBody::Query(Box::new(page))),
    };
    assert!(serde_json::to_vec(&reply).unwrap().len() < 1024 * 1024);
}

#[test]
fn the_page_size_clamps_and_the_text_bound_holds() {
    let mut request = QueryRequest::first(session(), "q");
    assert_eq!(request.page_bytes(), MAX_QUERY_PAGE_BYTES);
    request.max_bytes = u32::MAX;
    assert_eq!(request.page_bytes(), MAX_QUERY_PAGE_BYTES);
    request.max_bytes = 10;
    assert_eq!(request.page_bytes(), 10);
    assert!(request.text_within_bound());
    request.query = "x".repeat(MAX_QUERY_TEXT_BYTES as usize + 1);
    assert!(!request.text_within_bound());
}

#[test]
fn the_grant_names_the_query_by_its_digest() {
    let a = QueryRequest::first(session(), "SELECT ?s { ?s ?p ?o }");
    let b = QueryRequest::first(session(), "SELECT ?s { ?s ?p ?o } ");
    assert_eq!(a.digest(), ContentHash::of(b"SELECT ?s { ?s ?p ?o }"));
    assert_ne!(a.digest(), b.digest(), "the grant is byte-exact");
}

#[test]
fn the_query_wire_form_is_pinned() {
    let request = CarrierRequest {
        id: 3,
        body: CarrierRequestBody::Query(QueryRequest {
            session: session(),
            query: "SELECT ?s { ?s ?p ?o }".into(),
            offset: 2,
            result: Some(ContentHash([7; 32])),
            max_bytes: 4096,
            accept: None,
        }),
    };
    let hash = format!("[{}]", vec!["7"; 32].join(","));
    let wire = format!(
        concat!(
            r#"{{"id":3,"body":{{"QueryV2":{{"session":"mere:graph","query":"SELECT ?s {{ ?s ?p ?o }}","#,
            r#""offset":2,"result":{},"max_bytes":4096}}}}}}"#
        ),
        hash
    );
    let old = pinned(&wire.replace("QueryV2", "Query"));
    assert!(crate::wire::decode::<CarrierRequest>(&old).is_err());
    let item = pinned(&wire);
    assert_eq!(crate::wire::encode(&request).unwrap(), item);
    assert_eq!(
        crate::wire::decode::<CarrierRequest>(&item).unwrap(),
        request
    );

    let page = QueryResponse {
        session: session(),
        variables: vec!["s".into()],
        rows: vec![vec![Some("<urn:a>".into())], vec![None]],
        offset: 2,
        total_rows: 4,
        result: ContentHash([7; 32]),
    };
    let reply = CarrierResponse {
        id: 3,
        body: Ok(CarrierResponseBody::Query(Box::new(page))),
    };
    let wire = format!(
        concat!(
            r#"{{"id":3,"body":{{"Ok":{{"QueryV2":{{"session":"mere:graph","variables":["s"],"#,
            r#""rows":[["<urn:a>"],[null]],"offset":2,"total_rows":4,"result":{}}}}}}}}}"#
        ),
        hash
    );
    let old = pinned(&wire.replace("QueryV2", "Query"));
    assert!(crate::wire::decode::<CarrierResponse>(&old).is_err());
    let item = pinned(&wire);
    assert_eq!(crate::wire::encode(&reply).unwrap(), item);
    assert_eq!(
        crate::wire::decode::<CarrierResponse>(&item).unwrap(),
        reply
    );
}

fn pinned(diagnostic: &str) -> Vec<u8> {
    diagnostic.parse::<cbor_core::Value>().unwrap().encode()
}

#[test]
fn reader_checks_the_request_progress_and_shape() {
    let complete = rows(3, 10);
    let mut request = QueryRequest::first(session(), "q");
    let valid = QueryResponse::page(&request, vars(), &complete).unwrap();
    assert_eq!(request.validate_page(&valid), Ok(()));
    let empty = QueryResponse::page(&request, vars(), &[]).unwrap();
    assert_eq!(request.validate_page(&empty), Ok(()));

    let mut bad = valid.clone();
    bad.session = ProjectionSession("elsewhere".into());
    assert!(request.validate_page(&bad).is_err());
    bad = valid.clone();
    bad.offset = 1;
    assert!(request.validate_page(&bad).is_err());
    bad = valid.clone();
    bad.rows.clear();
    assert!(request.validate_page(&bad).is_err());
    bad = valid.clone();
    bad.total_rows -= 1;
    assert!(request.validate_page(&bad).is_err());
    bad = valid.clone();
    bad.rows[0].pop();
    assert!(request.validate_page(&bad).is_err());

    request.max_bytes = 1;
    assert!(request.validate_page(&valid).is_err());
    request.max_bytes = 0;
    request.result = Some(ContentHash([7; 32]));
    assert!(request.validate_page(&valid).is_err());
    request.result = None;
    request.offset = u64::MAX;
    bad = valid.clone();
    bad.offset = u64::MAX;
    bad.total_rows = u64::MAX;
    assert!(request.validate_page(&bad).is_err());
    assert!(bad.next_offset().is_none());
}

#[test]
fn the_result_address_is_computed_once_for_all_prepared_pages() {
    let all = rows(8, 12);
    let expected = QueryResponse::address(&vars(), &all);
    let before = WHOLE_ENCODINGS.get();
    let prepared = PreparedQueryResult::new(vars(), all.clone());
    let mut request = QueryRequest::first(session(), "q");
    request.max_bytes = row_bytes(&all[0]) as u32;
    let mut seen = Vec::new();
    loop {
        let page = prepared.page(&request).unwrap();
        assert_eq!(page.result, expected);
        assert_eq!(page.rows.len(), 1);
        let next = request.next(&page);
        seen.extend(page.rows);
        match next {
            Some(continuation) => request = continuation,
            None => break,
        }
    }
    assert_eq!(seen, all);
    assert_eq!(WHOLE_ENCODINGS.get() - before, 1);
}

#[test]
fn assembly_keeps_the_accepted_prefix_when_a_continuation_is_refused() {
    let all = rows(2, 8);
    let prepared = PreparedQueryResult::new(vars(), all.clone());
    let mut request = QueryRequest::first(session(), "q");
    request.max_bytes = row_bytes(&all[0]) as u32;
    let first = prepared.page(&request).unwrap();
    let next = request.next(&first).unwrap();
    let (mut names, mut prefix, mut total) = (Vec::new(), Vec::new(), None);
    first
        .append_to(&mut names, &mut prefix, &mut total)
        .unwrap();
    let last = prepared.page(&next).unwrap();
    let mut wrong_names = last.clone();
    wrong_names.variables.swap(0, 1);
    let mut wrong_total = last.clone();
    wrong_total.total_rows += 1;
    let mut wrong_content = last.clone();
    wrong_content.rows[0][0] = Some("different binding".into());
    for page in [wrong_names, wrong_total, wrong_content] {
        assert!(next.validate_page(&page).is_ok());
        assert!(page.append_to(&mut names, &mut prefix, &mut total).is_err());
        assert_eq!(names, vars());
        assert_eq!(prefix, all[..1]);
        assert_eq!(total, Some(2));
    }
    last.append_to(&mut names, &mut prefix, &mut total).unwrap();
    assert_eq!(prefix, all);
}
