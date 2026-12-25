use super::SemanticStatement;
use super::resource::{ResourceNode, TAGGED_WITH_IRI};
use super::resource_content::ContentError;
use super::resource_tags::TagConcept;
use crate::types::{AssertionBasis, AssertionMethod, GraphScope};
use uuid::Uuid;

pub const ACCEPTED_TAG_SUGGESTION_METHOD: &str = "urn:mere:method:accepted-tag-suggestion";

const SUGGESTION_IRI_PREFIX: &str = "urn:eidetic:tag-suggestion:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedTagSuggestion {
    pub concept_owner_iri: String,
    pub concept_iri: String,
    pub concept_label: Option<String>,
    pub asserter_iri: String,
    pub suggestion_hash_hex: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagAdmission {
    Added,
    AlreadyHeld,
}

pub fn tag_suggestion_iri(suggestion_hash_hex: &str) -> Result<String, ContentError> {
    if suggestion_hash_hex.len() != 64
        || !suggestion_hash_hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(ContentError::InvalidFacet(
            "suggestion hash must be 64 lowercase hex digits".into(),
        ));
    }
    Ok(format!("{SUGGESTION_IRI_PREFIX}{suggestion_hash_hex}"))
}

fn is_absolute_iri(value: &str) -> bool {
    !value.chars().any(|c| c.is_whitespace() || c.is_control()) && url::Url::parse(value).is_ok()
}

impl super::Graph {
    pub fn admit_accepted_tag_suggestion(
        &mut self,
        resource_id: Uuid,
        accepted: &AcceptedTagSuggestion,
    ) -> Result<TagAdmission, ContentError> {
        let evidence = tag_suggestion_iri(&accepted.suggestion_hash_hex)?;
        if !is_absolute_iri(&accepted.asserter_iri) {
            return Err(ContentError::InvalidFacet(
                "asserter must be an absolute IRI".into(),
            ));
        }
        let held_label = self
            .resource_tag_concept(ResourceNode::for_term(&accepted.concept_iri).id())
            .map(|concept| concept.label);
        let label = accepted
            .concept_label
            .clone()
            .or(held_label)
            .ok_or_else(|| ContentError::InvalidFacet("concept label unknown".into()))?;
        let concept = TagConcept {
            owner_iri: accepted.concept_owner_iri.clone(),
            label,
        };
        let mut statement = SemanticStatement::new(
            TAGGED_WITH_IRI.into(),
            None,
            GraphScope::Default,
            Some(accepted.asserter_iri.clone()),
            Some(crate::time::unix_epoch_millis()),
        );
        statement.basis = AssertionBasis {
            method: Some(AssertionMethod {
                iri: ACCEPTED_TAG_SUGGESTION_METHOD.into(),
                version: Some("1".into()),
            }),
            evidence: vec![evidence],
            ..Default::default()
        };
        let added = self.tag_resource_with_statement(
            resource_id,
            &accepted.concept_iri,
            concept,
            statement,
        )?;
        Ok(if added {
            TagAdmission::Added
        } else {
            TagAdmission::AlreadyHeld
        })
    }
}

#[cfg(test)]
#[path = "resource_tag_admission_tests.rs"]
mod tests;
