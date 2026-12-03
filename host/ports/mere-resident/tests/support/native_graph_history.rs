// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, you can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use graphshell_host::handlers::HandlerOffer;
use std::path::Path;

/// A synthetic owner for a headed Turnstone run. The ordinary local route
/// stays up across browser restarts. The independent writer uses that same
/// route and runs only after the harness signals that the browser is pinned.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "run explicitly with TURNSTONE_HISTORY_FIXTURE_DIR for headed acceptance"]
async fn serve_history_fixture() {
    let receipts = std::path::PathBuf::from(
        std::env::var_os("TURNSTONE_HISTORY_FIXTURE_DIR").expect("a new fixture output directory"),
    );
    std::fs::create_dir_all(&receipts).unwrap();
    for name in ["ready.json", "advance", "advanced.json", "stop"] {
        assert!(
            !receipts.join(name).exists(),
            "fixture file already exists: {name}"
        );
    }
    let record_url = std::env::var("TURNSTONE_HISTORY_RECORD_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:9/history-fixture".into());
    let handler = HandlerOffer {
        id: "fixture-browser".into(),
        label: "Open history record".into(),
        explanation: "Open the fixture record in Turnstone.".into(),
        address_kinds: vec![kernel::address::AddressKind::Http],
    };
    let fixture = start_fixture(
        tempfile::tempdir_in(&receipts).unwrap(),
        HandlerRegistry::new(vec![handler]),
    )
    .await;

    let route = AppRouteId::new(mere_route_id(DOMAIN)).unwrap();
    let mut writer = AppBrokerClient::open_declared_route_at(
        &fixture.endpoint,
        AppId::new("knot-editor"),
        route,
        mere_resident::resident_reservoir::mere_client_declaration(),
    )
    .await
    .unwrap();
    let opened = writer.open_session().await.unwrap();
    let graph = opened
        .descriptor
        .projections
        .iter()
        .find(|offer| offer.request.session.0 == mere_overmap::wire::MERE_GRAPH)
        .unwrap()
        .request
        .clone();
    let initial = writer.snapshot(graph.clone()).await.unwrap();
    let record = Uuid::from_u128(101).to_string();
    apply_edits(
        &mut writer,
        &initial,
        vec![
            CapturedDelta::ReplayAddNodeWithIdIfMissing {
                id: record.clone(),
                url: record_url.clone(),
                position: [0.0, 0.0],
            },
            CapturedDelta::ReplaySetNodeTitleById {
                node_id: record.clone(),
                title: "History fixture record".into(),
            },
        ],
    )
    .await;
    let past = writer.snapshot(graph.clone()).await.unwrap();
    add_node(&mut writer, &past, 102).await;
    let live = writer.snapshot(graph.clone()).await.unwrap();
    publish(
        &receipts,
        "ready.json",
        serde_json::json!({
            "endpoint": fixture.endpoint,
            "address": format!("mere://resident/{DOMAIN}"),
            "record_id": record,
            "record_title": "History fixture record",
            "record_url": record_url,
            "action_label": "Open history record",
            "past": past.scene.engine_revision,
            "past_nodes": nodes(&past),
            "live": live.scene.engine_revision,
            "live_nodes": nodes(&live),
        }),
    );

    tokio::time::timeout(Duration::from_secs(900), async {
        loop {
            if receipts.join("stop").exists() {
                break;
            }
            if receipts.join("advance").exists() && !receipts.join("advanced.json").exists() {
                let before = writer.snapshot(graph.clone()).await.unwrap();
                apply_edits(
                    &mut writer,
                    &before,
                    vec![
                        CapturedDelta::ReplayAddNodeWithIdIfMissing {
                            id: Uuid::from_u128(103).to_string(),
                            url: "https://103.receipt.test/".into(),
                            position: [0.0, 0.0],
                        },
                        CapturedDelta::ReplaySetNodeTitleById {
                            node_id: record.clone(),
                            title: "History fixture record updated".into(),
                        },
                    ],
                )
                .await;
                let after = writer.snapshot(graph.clone()).await.unwrap();
                assert_eq!(nodes(&after), nodes(&before) + 1);
                publish(
                    &receipts,
                    "advanced.json",
                    serde_json::json!({
                        "before": before.scene.engine_revision,
                        "after": after.scene.engine_revision,
                        "nodes": nodes(&after),
                        "record_title": "History fixture record updated",
                    }),
                );
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the headed harness signalled stop");
    writer.close().await.unwrap();
    fixture.server.abort();
    let _ = fixture.server.await;
}

fn publish(root: &Path, name: &str, value: serde_json::Value) {
    let pending = root.join(format!("{name}.tmp"));
    std::fs::write(&pending, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    std::fs::rename(pending, root.join(name)).unwrap();
}
