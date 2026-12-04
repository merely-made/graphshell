// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Codicils written by the kernel: a plain graph codicil and a profiled one
//! of the store case's graph, and a plain one of a two-node graph, each naming
//! its predicates by IRI text as records before L7 did.

use super::*;
use eidetic::ManifestId;

fn manifest(value: &Value) -> ManifestId {
    serde_json::from_value(value.clone()).unwrap()
}

/// The codicils the kernel saved still list; the two holding a relation are
/// refused by name when loaded or opened (long-runs D77, D82), and the
/// two-node one, which names no predicate, still opens.
#[test]
fn kernel_written_codicils_are_refused_by_name() {
    use incipit_session::graph_codicil as incipit;
    pollster::block_on(async {
        let mut store = store("codicil/input.bin").await;
        let kernel = expected("codicil");
        let mut listed: Vec<String> = incipit::list_graph_codicils(&mut store)
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id.to_string())
            .collect();
        listed.sort();
        assert_eq!(json!(listed), kernel["listed"]);

        let other = manifest(&kernel["other"]);
        let reads = kernel["reads"].as_array().unwrap();
        assert_eq!(reads.len(), 3);
        for read in reads {
            let id = manifest(&read["id"]);
            if id == other {
                let opened = incipit::open_codicil_as_session(&mut store, id).await;
                assert!(
                    opened.unwrap().is_some(),
                    "a codicil with no relation opens"
                );
                continue;
            }
            let refusal = format!(
                "codicil {id} is in an old form this build does not read \
                 (a predicate named by IRI text alone); it is left as it is"
            );
            let loaded = incipit::load_profiled_graph_codicil_sealed(&mut store, None, id).await;
            assert_eq!(
                loaded.err().map(|error| error.message),
                Some(refusal.clone())
            );
            let opened = incipit::open_codicil_as_session(&mut store, id).await;
            assert_eq!(opened.err().map(|error| error.message), Some(refusal));
        }
    });
}
