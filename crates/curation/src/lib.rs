use serde::{Deserialize, Serialize};

pub mod fold;

pub use fold::{
    FOLD_RECORD_VERSION, FoldBoundaryPolicy, FoldDirection, FoldId, FoldRecord, FoldRecordError,
    FoldRecordV1, FoldRule, FoldStandIn,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgraphSpec {
    pub kind: SubgraphKind,
    pub anchors: Vec<String>,
    pub primary_anchor: Option<String>,
    pub selectors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubgraphKind {
    Ego {
        radius: u8,
    },
    Corridor,
    Component,
    Loop,
    Frontier,
    Facet,
    Session,
    Bridge,
    WorkbenchCorrespondence,
    Sparql {
        query: String,
        member_variable: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_reads_and_writes_the_shape_forme_wrote() {
        let wire = r#"{"kind":{"Ego":{"radius":2}},"anchors":["a"],"primary_anchor":"a","selectors":["kind:web"]}"#;
        let spec: SubgraphSpec = serde_json::from_str(wire).expect("reads");
        assert_eq!(spec.kind, SubgraphKind::Ego { radius: 2 });
        assert_eq!(serde_json::to_string(&spec).expect("writes"), wire);
        let unit: SubgraphKind =
            serde_json::from_str(r#""WorkbenchCorrespondence""#).expect("reads");
        assert_eq!(unit, SubgraphKind::WorkbenchCorrespondence);
    }
}

#[cfg(test)]
mod saved_query_tests {
    use super::*;
    #[test]
    fn sparql_spec_has_portable_query_and_explicit_member_column() {
        let wire = r#"{"kind":{"Sparql":{"query":"SELECT ?item WHERE { ?item ?p ?o }","member_variable":"item"}},"anchors":[],"primary_anchor":null,"selectors":[]}"#;
        let spec: SubgraphSpec = serde_json::from_str(wire).unwrap();
        assert_eq!(serde_json::to_string(&spec).unwrap(), wire);
    }
}
