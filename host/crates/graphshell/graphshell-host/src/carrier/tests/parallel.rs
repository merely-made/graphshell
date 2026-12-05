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

    // These are progress watchdogs, not one end-to-end latency target. All
    // three clients dial together, but the listener admits one at a time.
    const STEP: Duration = Duration::from_secs(10);
    // A peer can arrive near the end of a wait and still has its full
    // configured handshake budget, including the ACK on a refusal.
    let accept_budget = STEP + Duration::from_millis(u64::from(limits.deadline_ms));
    let clients = tokio::spawn(async move {
        let dial = async |client: &IrohTransport, identity: &InMemoryProvider, delegation| {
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
        let admitted = async |client: &IrohTransport, identity: &InMemoryProvider| {
            let subject = identity.master_public_key().to_bytes();
            let mut stream = dial(client, identity, grant(subject, CONNECT_ACTION))
                .await
                .expect("admit client");
            let mut received = [0; 32];
            stream
                .read_exact(&mut received)
                .await
                .expect("read peer identity");
            assert_eq!(received, subject);
        };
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
        tokio::join!(admitted(&first, &a), admitted(&second, &b), refused);
        (first, second)
    });

    let ledger = RevocationLedger::default();
    let mut sessions = Vec::new();
    let mut refusals = 0;
    for index in 1..=3 {
        let accept =
            accept_projection_session(&server, &policy, &ledger, NOW_MS, sessions.len() as u32);
        match timeout(accept_budget, accept)
            .await
            .unwrap_or_else(|_| panic!("listener did not decide on peer {index} of 3"))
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
        timeout(STEP, session.stream.write_all(&session.principal.subject))
            .await
            .expect("listener stalled sending peer identity")
            .expect("send peer identity");
    }
    let (first, second) = timeout(STEP, clients)
        .await
        .expect("clients did not finish after both identities were sent")
        .expect("client task");
    drop(sessions);
    timeout(STEP, async {
        let (a, b, host) = tokio::join!(first.close(), second.close(), server.close());
        a.unwrap();
        b.unwrap();
        host.unwrap();
    })
    .await
    .expect("endpoint shutdown stalled");
}
