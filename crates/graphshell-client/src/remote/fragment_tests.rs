use super::*;

#[test]
fn a_remote_reader_publishes_only_verified_whole_rows_after_reconnect() {
    let rows = vec![vec![
        Some(format!("\"{}\"@en", "music🎵".repeat(130000))),
        None,
    ]];
    let mut prepared =
        chirograph::PreparedQueryResult::new(vec!["x".into(), "y".into()], rows.clone());
    let mut remote = RemoteSession::querying(profile(), "SELECT ?x ?y {}");
    remote.joined();
    for interrupt in [true, false] {
        let mut parts = 0;
        for _ in 0..10 {
            for item in remote.take_outgoing() {
                let request: CarrierRequest = chirograph::wire::decode(&item).unwrap();
                let CarrierRequestBody::Query(ask) = request.body else {
                    remote.on_item(&query_answer(&item, "SELECT ?x ?y {}", &rows));
                    continue;
                };
                if parts == 0 {
                    assert_eq!(ask.fragment_byte(), Some(0));
                    assert_eq!(ask.result, None);
                }
                let chirograph::QueryDelivery::Fragment(f) = prepared.delivery(&ask).unwrap()
                else {
                    panic!()
                };
                let answer = chirograph::wire::encode(&CarrierOutput::Response(CarrierResponse {
                    id: request.id,
                    body: Ok(CarrierResponseBody::QueryV3(Box::new(f))),
                }))
                .unwrap();
                remote.on_item(&answer);
                parts += 1;
                let read = remote.query_read().unwrap();
                if !read.done {
                    assert!(read.rows.is_empty())
                }
            }
            if interrupt && parts == 1 {
                break;
            }
        }
        if interrupt {
            assert_eq!(parts, 1);
            assert!(!remote.query_read().unwrap().done);
            remote.channel_closed();
            remote.joined();
        } else {
            let read = remote.query_read().unwrap();
            assert!(read.done, "{}", remote.status());
            assert!(parts > 1);
            assert_eq!(read.rows, rows);
        }
    }
}
