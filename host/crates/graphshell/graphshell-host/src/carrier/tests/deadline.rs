// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{DuplexStream, WriteHalf};
use tokio::time::{Duration, Instant, Sleep};

// QUIC can deliver the refusal before the final send is acknowledged.
struct DelayedFinish<'a> {
    inner: WriteHalf<DuplexStream>,
    ack: Pin<Box<Sleep>>,
    finishing: &'a mut bool,
}

impl AsyncWrite for DelayedFinish<'_> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        *self.finishing = true;
        self.ack.as_mut().poll(cx).map(Ok)
    }
}

#[tokio::test(start_paused = true)]
async fn finishing_a_written_refusal_uses_the_remaining_handshake_time() {
    let mut policy = policy();
    policy.limits.deadline_ms = 100;
    let viewer = viewer();
    let subject = viewer.master_public_key().to_bytes();
    let peer = PeerID::from_bytes(&subject).unwrap();
    let (mut client, server) = tokio::io::duplex(4096);
    let (read, write) = tokio::io::split(server);
    let mut finishing = false;
    let start = Instant::now();
    let writer = DelayedFinish {
        inner: write,
        ack: Box::pin(tokio::time::sleep(Duration::from_secs(1))),
        finishing: &mut finishing,
    };
    let accepted = AcceptedSession::new(
        tokio::io::join(read, writer),
        projection_alpn(),
        Some(peer),
        IngressContext::p2panda(),
    );
    let ledger = RevocationLedger::default();
    let serve = admit_accepted_session(accepted, &policy, &ledger, NOW_MS, 0);
    let read_reply = async {
        tokio::time::sleep(Duration::from_millis(70)).await;
        let hello = open_session(
            &viewer,
            NETWORK,
            profile_ref(),
            TrafficClass::Interactive,
            [5; 32],
            &initiator_binding(&projection_alpn(), peer),
            vec![grant_for(
                subject,
                "mere.network",
                "/services/murm",
                CONNECT_ACTION,
            )],
        )
        .unwrap();
        initiate_session(&mut client, &hello, &policy.limits.clamped())
            .await
            .unwrap()
    };
    let (outcome, reply) = tokio::join!(serve, read_reply);
    assert!(matches!(
        outcome,
        Ok(Err(ProjectionRefusal::NotAdmitted(
            DenyReason::ActionNotCovered
        )))
    ));
    assert_eq!(
        reply,
        SessionReply::Reject {
            reason: DenyReason::ActionNotCovered
        }
    );
    assert!(finishing, "the host must attempt to finish the refusal");
    assert_eq!(start.elapsed(), Duration::from_millis(100));
}

#[tokio::test(start_paused = true)]
async fn a_deadline_before_the_reply_is_a_handshake_timeout() {
    let mut policy = policy();
    policy.limits.deadline_ms = 100;
    let (client, server) = tokio::io::duplex(4096);
    let accepted = AcceptedSession::new(server, projection_alpn(), None, IngressContext::p2panda());
    let ledger = RevocationLedger::default();
    let serve = admit_accepted_session(accepted, &policy, &ledger, NOW_MS, 0);
    let start = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(1), serve)
        .await
        .expect("host deadline");
    assert!(
        matches!(result, Err(ProjectionAcceptError::Handshake(IoHandshakeError::Transport(e))) if e.kind() == std::io::ErrorKind::TimedOut)
    );
    assert_eq!(start.elapsed(), Duration::from_millis(100));
    drop(client);
}
