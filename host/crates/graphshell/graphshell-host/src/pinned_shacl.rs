use crate::{GraphSession, PinnedView};
use std::sync::Arc;

use mere::acquire::page_claims::KeptPageClaims;
use mere::dataset::{DerivedError, DerivedKey, IndexedDataset, IndexedRead, View};
use mere::query::Ended;
use mere::rules::{
    EvalOptions, RuleEvalError, RuleGraphScope, ValidatedRuleSet, materialize_scoped,
};
use mere_shacl::{
    CompiledShapes, GraphSelector, ValidationError, ValidationOptions, ValidationReport,
};
use muniment::Backend;
use oxrdf::{
    Graph, NamedNode, Quad, Term,
    vocab::{rdf, rdfs},
};
use pandect::SessionError;

pub use pandect::GraphRevision as ValidationRevision;

pub struct PinnedValidation {
    pin: PinnedView,
    revision: ValidationRevision,
    kept: KeptPageClaims,
    report: ValidationReport,
    inferred: Option<(Arc<IndexedDataset>, DerivedKey)>,
    asserted_findings: Vec<mere_shacl::Finding>,
}

impl PinnedValidation {
    pub fn validate(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
    ) -> Result<Self, PinnedValidationError> {
        Self::validate_with_options(pin, source, shapes, &ValidationOptions::default())
    }

    pub fn validate_with_options(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
        validation: &ValidationOptions,
    ) -> Result<Self, PinnedValidationError> {
        let revision = pin.revision_identity();
        let kept = pin
            .kept_page_claims(source)?
            .ok_or(PinnedValidationError::MissingSource)?;
        let report = mere_shacl::validate_with(
            IndexedRead::asserted(kept.dataset(), View::Live),
            GraphSelector::Named(source.clone().into()),
            shapes,
            validation,
        )?;
        Ok(Self {
            pin,
            revision,
            kept,
            report,
            inferred: None,
            asserted_findings: Vec::new(),
        })
    }

    pub fn validate_with_rules(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
        rules: &ValidatedRuleSet,
        schema: &[NamedNode],
        options: &EvalOptions,
    ) -> Result<Self, PinnedValidationError> {
        Self::validate_with_rules_options(
            pin,
            source,
            shapes,
            rules,
            schema,
            options,
            &ValidationOptions::default(),
        )
    }

    pub fn validate_with_rules_options(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
        rules: &ValidatedRuleSet,
        schema: &[NamedNode],
        options: &EvalOptions,
        validation: &ValidationOptions,
    ) -> Result<Self, PinnedValidationError> {
        let revision = pin.revision_identity();
        let kept = pin
            .kept_page_claims(source)?
            .ok_or(PinnedValidationError::MissingSource)?;
        let mut sources = std::collections::HashSet::from([source]);
        if schema.iter().any(|source| !sources.insert(source)) {
            return Err(PinnedValidationError::InvalidSchema);
        }
        let scope = RuleGraphScope {
            target: source.clone().into(),
            schema: schema.iter().cloned().map(Into::into).collect(),
        };
        let target = kept.dataset();
        let mut schema_rows = Vec::new();
        for name in schema {
            let source = pin
                .kept_page_claims(name)?
                .ok_or_else(|| PinnedValidationError::MissingSchema(name.clone()))?;
            schema_rows.extend(source.dataset().quads(View::Live).filter(is_schema));
        }
        let rows = target
            .quads(View::Live)
            .chain(schema_rows)
            .map(|quad| (quad, true));
        let mut dataset = IndexedDataset::from_quads_at(rows, revision.cursor);
        let key = scope.key(rules, revision.cursor);
        materialize_scoped(&mut dataset, key, rules, &scope, options)?;
        let dataset = Arc::new(dataset);
        let reader = IndexedRead::with_derived(Arc::clone(&dataset), &key)?;
        let selector = GraphSelector::Named(source.clone().into());
        // Both reports must use the same shapes and recursion semantics.
        let compiled = CompiledShapes::new(shapes)?;
        // A clock read or a replenished allowance must not look like an inference.
        let mut validation = validation.clone();
        validation.run.get_or_insert_with(Default::default);
        let asserted = compiled.validate(
            IndexedRead::asserted(Arc::clone(&dataset), View::Live),
            selector.clone(),
            &validation,
        )?;
        if asserted.ended != Ended::Complete {
            return Err(PinnedValidationError::IncompleteBaseline(asserted.ended));
        }
        let asserted_findings = asserted.findings;
        let report = compiled.validate(reader, selector, &validation)?;
        Ok(Self {
            pin,
            revision,
            kept,
            report,
            inferred: Some((dataset, key)),
            asserted_findings,
        })
    }

    pub fn inference(&self) -> Option<(&IndexedDataset, DerivedKey)> {
        self.inferred
            .as_ref()
            .map(|(dataset, key)| (dataset.as_ref(), *key))
    }

    pub fn finding_depends_on_inference(&self, finding: &mere_shacl::Finding) -> bool {
        self.report.ended == Ended::Complete
            && self.inferred.is_some()
            && !self.asserted_findings.contains(finding)
    }

    pub fn pin(&self) -> &PinnedView {
        &self.pin
    }

    pub fn revision(&self) -> &ValidationRevision {
        &self.revision
    }

    pub fn kept(&self) -> &KeptPageClaims {
        &self.kept
    }

    pub fn report(&self) -> &ValidationReport {
        &self.report
    }
}

fn is_schema(quad: &Quad) -> bool {
    let predicate = &quad.predicate;
    predicate == &rdfs::SUB_CLASS_OF
        || predicate == &rdfs::SUB_PROPERTY_OF
        || predicate == &rdfs::DOMAIN
        || predicate == &rdfs::RANGE
        || (predicate == &rdf::TYPE
            && matches!(&quad.object, Term::NamedNode(class) if
            [rdf::PROPERTY, rdfs::CLASS, rdfs::DATATYPE, rdfs::CONTAINER_MEMBERSHIP_PROPERTY].contains(class)))
}

pub fn require_current_revision<B: Backend>(
    displayed: &ValidationRevision,
    session: &GraphSession<B>,
) -> Result<(), PinnedValidationError> {
    let current = session.live_revision()?;
    if &current != displayed {
        return Err(PinnedValidationError::Stale {
            displayed: displayed.clone(),
            current,
        });
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum PinnedValidationError {
    #[error("The asserted validation was incomplete: {0:?}")]
    IncompleteBaseline(Ended),
    #[error("The schema graph must be distinct from the capture and other selected schema graphs")]
    InvalidSchema,
    #[error("The schema graph {0} is absent at this graph revision")]
    MissingSchema(NamedNode),
    #[error("Could not evaluate the selected rules: {0}")]
    Rules(#[from] RuleEvalError),
    #[error("Could not read the rule conclusions: {0}")]
    Derived(#[from] DerivedError),
    #[error("Could not read the graph revision or its kept claims: {0}")]
    Session(#[from] SessionError),
    #[error("The kept source is absent at this graph revision")]
    MissingSource,
    #[error("Could not validate the kept source: {0}")]
    Validation(#[from] ValidationError),
    #[error("The graph changed after this report was displayed. Validate again to open evidence.")]
    Stale {
        displayed: ValidationRevision,
        current: ValidationRevision,
    },
}

#[cfg(test)]
mod tests;
