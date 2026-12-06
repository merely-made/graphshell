// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The verbs the WIT session gained for parity with the wire (hosting relay
//! P3): a query page and a retained-pages read, over OS pipes.
#![cfg(all(feature = "wit-testkit", any(unix, windows)))]

use chirograph::{
    CapabilityProfile, Carrier, CarrierRequestBody, CarrierResponseBody, PresentationCapability,
    ProjectionSession, ProtocolVersion, QueryRequest, RetainedPagesLimits, RetainedPagesRequest,
    SessionOpen,
};
use graphshell_endpoint::wit::testkit::{CountdownGate, FixtureEndpoint};
use graphshell_endpoint::wit::{Calls, MAX_FRAME, WitCarrier, WitServer, serve};

fn opened() -> (WitCarrier<Calls<impl script_wire::Transport>>, ProjectionSession) {
    let (client, end) = script_wire::pipe::pair(MAX_FRAME).unwrap();
    std::thread::spawn(move || {
        let mut server = WitServer::new(FixtureEndpoint::default(), CountdownGate::new(100));
        let _ = serve(&mut server, end);
    });
    let mut carrier = WitCarrier::new(Calls::new(client));
    let opened = carrier
        .request(CarrierRequestBody::Open(Box::new(SessionOpen {
            version: ProtocolVersion::V1,
            capabilities: CapabilityProfile::new([PresentationCapability::PortableCard]),
        })))
        .unwrap();
    let CarrierResponseBody::Opened(opened) = opened else {
        panic!("expected an opened session");
    };
    let session = opened.descriptor.projections[0].request.session.clone();
    (carrier, session)
}

#[test]
fn a_query_page_crosses_the_wit_session() {
    let (mut carrier, session) = opened();
    match carrier
        .request(CarrierRequestBody::Query(QueryRequest::first(session.clone(), "SELECT ?x {}")))
        .unwrap()
    {
        CarrierResponseBody::Query(page) => {
            assert_eq!(page.session, session);
            assert_eq!(page.variables, vec!["x".to_string()]);
            assert_eq!(page.rows, vec![vec![Some("1".to_string())]]);
        },
        other => panic!("expected a query page, got {other:?}"),
    }
}

#[test]
fn an_endpoint_without_page_text_refuses_by_name() {
    let (mut carrier, session) = opened();
    let refused = carrier
        .request(CarrierRequestBody::RetainedPages(RetainedPagesRequest {
            session,
            limits: RetainedPagesLimits::default(),
        }))
        .unwrap_err();
    assert!(refused.message().contains("retains no page text"), "{refused:?}");
    assert!(!refused.is_disconnected());
}

#[test]
fn a_query_for_another_session_is_refused_before_it_is_sent() {
    let (mut carrier, _) = opened();
    let refused = carrier
        .request(CarrierRequestBody::Query(QueryRequest::first(
            ProjectionSession("someone-else".into()),
            "ASK {}",
        )))
        .unwrap_err();
    assert!(refused.message().contains("is not this carrier's"), "{refused:?}");
}
