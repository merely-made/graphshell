// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! An invited reader over Reticulum, on loopback TCP: straight to the owner's
//! address on the card, and through a transport node the reader names, where
//! the invitation's `rns:` route finds the owner (graphshell:mere-cli D23, D24).
#![cfg(all(feature = "reticulum", feature = "test-identity"))]

mod common;

use std::path::Path;

use serde_json::{Value, json};
use transport::retinue::endpoint::Endpoint;
use transport::retinue::identity::PrivateIdentity;

fn free_address() -> String {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    format!("127.0.0.1:{port}")
}

/// A Reticulum invitation is version 2 and carries the owner's route.
fn carries_a_route(invite: &Value) {
    assert_eq!(invite["version"], 2);
    let route = invite["route"]
        .as_str()
        .expect("a Reticulum invitation carries its route");
    assert!(
        route.starts_with("rns:") && route.len() == 4 + 128,
        "{route}"
    );
}

/// A reader refuses a route that names another peer, and a route on a
/// version 1 invitation, before it dials.
fn refuses_a_bad_route(dir: &Path, invite: &Value) {
    let other = PrivateIdentity::from_secret_bytes(&[7u8; 64])
        .public()
        .to_public_bytes();
    let other = format!(
        "rns:{}",
        other
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    let cases = [
        (
            "other-route.invite",
            json!({"route": other}),
            "another peer",
        ),
        (
            "old-version.invite",
            json!({"version": 1}),
            "unsupported invitation file version",
        ),
    ];
    for (name, change, reason) in cases {
        let mut edited = invite.clone();
        for (key, value) in change.as_object().unwrap() {
            edited[key] = value.clone();
        }
        std::fs::write(dir.join(name), serde_json::to_vec(&edited).unwrap()).unwrap();
        let args = [
            "--identity-seed",
            "reader.seed",
            "query",
            "--invite",
            name,
            "--query",
            "allowed.rq",
        ];
        let refused = common::run(dir, &args);
        let stderr = String::from_utf8_lossy(&refused.stderr);
        assert!(
            !refused.status.success() && stderr.contains(reason),
            "{name}: {stderr}"
        );
    }
}

#[test]
fn reticulum_invitation_limits_access_across_repeated_queries() {
    let listen = free_address();
    common::invited_reader_with("reticulum", &["--listen", &listen], &[], |dir, invite| {
        carries_a_route(invite);
        refuses_a_bad_route(dir, invite);
    });
}

#[test]
fn a_reader_reaches_the_owner_through_a_transport_node_by_its_route() {
    let listen = free_address();
    let node_address = free_address();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    // The node forwards packets and answers path requests from what it has
    // heard. The reader joins here, never at the owner's address.
    let node = runtime.block_on(async {
        let node = Endpoint::new(PrivateIdentity::from_secret_bytes(&[9u8; 64]));
        node.enable_routing();
        node.listen_tcp(node_address.parse().unwrap())
            .await
            .unwrap();
        node
    });
    common::invited_reader_with(
        "reticulum",
        &["--listen", &listen],
        &["--connect", &node_address],
        |_, invite| {
            carries_a_route(invite);
            assert_eq!(invite["card"]["ticket"], listen.as_str());
            runtime
                .block_on(node.attach_tcp_client(listen.parse().unwrap()))
                .unwrap();
        },
    );
    drop(node);
}
