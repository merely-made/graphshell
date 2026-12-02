// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A native host's validation and evidence read at one kept-source revision.

use crate::{GraphSession, PinnedView};
use std::sync::Arc;

use mere::acquire::page_claims::KeptPageClaims;
use mere::dataset::{DerivedError, DerivedKey, IndexedDataset, IndexedRead, View};
use mere::rules::{
    EvalOptions, RuleEvalError, RuleGraphScope, ValidatedRuleSet, materialize_scoped,
};
use mere_shacl::{GraphSelector, ValidationError, ValidationReport};
use muniment::Backend;
use oxrdf::{
    Graph, NamedNode, Quad, Term,
    vocab::{rdf, rdfs},
};
use pandect::SessionError;

pub use pandect::GraphRevision as ValidationRevision;

/// A report and its block evidence, read together at one pinned revision.
pub struct PinnedValidation {
    pin: PinnedView,
    revision: ValidationRevision,
    kept: KeptPageClaims,
    report: ValidationReport,
    inferred: Option<(Arc<IndexedDataset>, DerivedKey)>,
    asserted_findings: Vec<mere_shacl::Finding>,
}

impl PinnedValidation {
    /// Run caller-supplied shapes against just the named kept capture.
    ///
    /// The capture facet provides its own RDF dataset and block provenance.
    /// Both come from the pinned graph, which this report holds.
    ///
    /// # Errors
    ///
    /// Returns an error if the capture is absent, its claims cannot be read,
    /// or the shapes cannot be evaluated.
    pub fn validate(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
    ) -> Result<Self, PinnedValidationError> {
        let revision = pin.revision_identity();
        let kept = pin
            .kept_page_claims(source)?
            .ok_or(PinnedValidationError::MissingSource)?;
        let report = mere_shacl::validate(
            kept.dataset(),
            View::Live,
            GraphSelector::Named(source.clone().into()),
            shapes,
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

    /// Validate one pinned capture with a selected rule set. Explicit schema
    /// captures supply RDF Schema declarations, preserving their own graph
    /// names in proof premises.
    ///
    /// # Errors
    /// Returns an error on missing captures, ambiguous schema scope, or a
    /// refused derivation or SHACL report.
    pub fn validate_with_rules(
        pin: PinnedView,
        source: &NamedNode,
        shapes: &Graph,
        rules: &ValidatedRuleSet,
        schema: &[NamedNode],
        options: &EvalOptions,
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
        let asserted_findings =
            mere_shacl::validate(Arc::clone(&dataset), View::Live, selector.clone(), shapes)?
                .findings;
        let report = mere_shacl::validate_read(reader, selector, shapes)?;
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

    /// Whether the finding first appears in the combined read.
    pub fn finding_depends_on_inference(&self, finding: &mere_shacl::Finding) -> bool {
        self.inferred.is_some() && !self.asserted_findings.contains(finding)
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
    let predicate = quad.predicate.as_ref();
    predicate == rdfs::SUB_CLASS_OF
        || predicate == rdfs::SUB_PROPERTY_OF
        || predicate == rdfs::DOMAIN
        || predicate == rdfs::RANGE
        || (predicate == rdf::TYPE
            && matches!(&quad.object, Term::NamedNode(class) if
            [rdf::PROPERTY, rdfs::CLASS, rdfs::DATATYPE, rdfs::CONTAINER_MEMBERSHIP_PROPERTY].contains(&class.as_ref())))
}

/// Check a displayed report against the owner's current session immediately
/// before activating its evidence. A stale report can still be displayed.
///
/// # Errors
///
/// Returns an error if the session's live revision cannot be read, or
/// `PinnedValidationError::Stale` if it differs from the displayed revision.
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
