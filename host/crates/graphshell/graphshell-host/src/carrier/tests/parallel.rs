// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::network_carrier::dial_projection_session_bound;
use tokio::time::{Duration, timeout};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_listener_serves_two_live_clients_alongside_a_refusal() {
    let server = loopback_endpoint(&InMemoryProvider::from_seed([30; 32])).await;
    let a = InMemoryProvider::from_seed([31; 32]);
    let b = InMemoryProvider::from_seed([32; 32]);
    let c = InMemoryProvider::from_seed([33; 32]);
    let first = loopback_endpoint(&a).await;
    let second = loopback_endpoint(&b).await;
    let third = loopback_endpoint(&c).await;
    register_peers(&server, &third).await;
    register_peers(&server, &first).await;
    register_peers(&server, &second).await;
    let policy = policy();
    let limits = policy.limits.clamped();
    let server_peer = server.local_peer_id();

    let dial = async |client: &P2pandaTransport, identity: &InMemoryProvider, delegation| {
        dial_projection_session_bound(
            client,
            server_peer,
            |binding| {
                open_session(
                    identity,
                    NETWORK,
                    profile_ref(),
                    TrafficClass::Interactive,
                    [5; 32],
                    binding,
                    vec![delegation],
                )
                .map_err(|error| error.to_string())
            },
            &limits,
        )
        .await
        .expect("dial")
    };
    let accept_all = async {
        let ledger = RevocationLedger::default();
        let mut sessions = Vec::new();
        let mut refusals = 0;
        for _ in 0..3 {
            match accept_projection_session(
                &server,
                &policy,
                &ledger,
                NOW_MS,
                sessions.len() as u32,
            )
            .await
            .expect("accept")
            {
                Ok(session) => sessions.push(session),
                Err(ProjectionRefusal::NotAdmitted(DenyReason::ActionNotCovered)) => refusals += 1,
                Err(reason) => panic!("unexpected refusal: {reason:?}"),
            }
        }
        assert_eq!(refusals, 1);
        // Both sessions are live before either peer receives application bytes.
        for session in &mut sessions {
            session
                .stream
                .write_all(&session.principal.subject)
                .await
                .expect("send peer identity");
        }
        sessions
    };
    timeout(Duration::from_secs(10), async {
        let refused = async {
            let outside = grant_for(
                c.master_public_key().to_bytes(),
                "mere.network",
                "/services/murm",
                CONNECT_ACTION,
            );
            assert!(matches!(
                dial(&third, &c, outside).await,
                Err(DenyReason::ActionNotCovered)
            ));
            third.close().await.expect("close refused endpoint");
        };
        let (sessions, stream_a, stream_b, ()) = tokio::join!(
            accept_all,
            dial(
                &first,
                &a,
                grant(a.master_public_key().to_bytes(), CONNECT_ACTION)
            ),
            dial(
                &second,
                &b,
                grant(b.master_public_key().to_bytes(), CONNECT_ACTION)
            ),
            refused,
        );
        let mut stream_a = stream_a.expect("admit first client");
        let mut stream_b = stream_b.expect("admit second client");
        let mut received_a = [0; 32];
        let mut received_b = [0; 32];
        stream_a.read_exact(&mut received_a).await.unwrap();
        stream_b.read_exact(&mut received_b).await.unwrap();
        assert_eq!(received_a, a.master_public_key().to_bytes());
        assert_eq!(received_b, b.master_public_key().to_bytes());
        drop(sessions);
    })
    .await
    .expect("two simultaneous projection sessions");
    let (a, b, host) = tokio::join!(first.close(), second.close(), server.close());
    a.unwrap();
    b.unwrap();
    host.unwrap();
}
