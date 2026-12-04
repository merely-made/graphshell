// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! pandect's product-codicil wire fixture (Mere 675fd8111,
//! `tests/pre_p4_wire_fixtures.rs`): the fixture holds a kernel snapshot, so it
//! decodes over incipit-graph (engine split D272). Written by the code before
//! the P4 sidecar moves and before L7, it names its predicates by IRI text, so
//! an import refuses it by name (long-runs D82).

use kernel::graph::Graph;

#[test]
fn a_product_codicil_written_before_l7_is_refused_by_name() {
    let bytes: &[u8] = include_bytes!("fixtures/pre_p4_product_codicil_with_scene.json");
    let refused = pandect::product_codicil::decode_profiled_codicil_with::<Graph>(bytes)
        .expect_err("the old codicil is refused");
    assert_eq!(
        refused.0,
        "the imported codicil is in an old form this build does not read \
         (a predicate named by IRI text alone); it is left as it is"
    );
}
