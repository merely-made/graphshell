// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[test]
fn host_and_contract_share_subgraph_and_fold_types() {
    let spec: incipit::curation::SubgraphSpec = curation::SubgraphSpec {
        kind: incipit::curation::SubgraphKind::Component,
        anchors: vec![],
        primary_anchor: None,
        selectors: vec![],
    };
    assert_eq!(spec.kind, curation::SubgraphKind::Component);
    let id: curation::fold::FoldId = incipit::curation::FoldId::new("fold-a");
    let record: incipit::curation::FoldRecord =
        curation::FoldRecord::selection(id, "scope", ["a", "b"]).unwrap();
    assert!(record.contains("a"));
}
