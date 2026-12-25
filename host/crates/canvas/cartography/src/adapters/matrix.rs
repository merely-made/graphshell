use std::collections::{HashMap, HashSet};
use std::fmt;

use sceno::SourceRef;
use scenomise::host_dataset::occurrence_identity_issues;
use scenomise::projection::{
    CompileIssue, DisclosedRelationship, ProjectionDataset, ProjectionOccurrence,
};

pub use scenomise::matrix::{
    AXIS_INPUT_PROVENANCE, CellReading, MATRIX_CELL_SIZE, MATRIX_DERIVATION_ADAPTER, Matrix,
    MatrixAxis, MatrixAxisSource, MatrixCell, MatrixCellKind, MatrixContributor, MatrixError,
    MatrixRole, derive_matrix,
};

use scenomise::history::{Comparison, RevisionView, classify_revisions};

use crate::reading::{ActorScope, GraphReadingProfile, ReadingEmphasis, ReadingSurface};

pub const TWO_READING_MATRIX: &str = "two-reading-matrix";

pub const DISCLOSED_RELATIONSHIP_ADAPTER: &str = "cartography.disclosed-relationship/v1";

pub fn two_reading_matrix_profile() -> GraphReadingProfile {
    GraphReadingProfile {
        id: TWO_READING_MATRIX.to_owned(),
        label: "Two-reading matrix".to_owned(),
        description: "Two independently produced readings crossed: one supplies the rows, \
                      the other the columns, and each cell reports the direct relations \
                      between them."
            .to_owned(),
        actor_scope: ActorScope::All,
        surface: ReadingSurface::RelationMatrix,
        emphasis: ReadingEmphasis::Relation,
        default_arrangement: None,
        arrangement_locked: true,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ReadingAxis<'a> {
    pub authority: &'a str,
    pub record: &'a str,
    pub profile: &'a GraphReadingProfile,
    pub focus: Option<&'a str>,
    pub dataset: &'a ProjectionDataset,
    pub relationships: &'a [DisclosedRelationship],
    pub previous: Option<RevisionView<'a>>,
    pub label_field: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatrixReadingError {
    NotAnActorReading { axis: MatrixRole, reading: String },
    MissingFocus { axis: MatrixRole },
    OccurrenceIdentities {
        axis: MatrixRole,
        issues: Vec<CompileIssue>,
    },
    Matrix(MatrixError),
}

impl fmt::Display for MatrixReadingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnActorReading { axis, reading } => {
                write!(
                    f,
                    "the {axis} axis reading {reading} does not select actors"
                )
            },
            Self::MissingFocus { axis } => {
                write!(f, "the {axis} axis needs a focus that names an occurrence")
            },
            Self::OccurrenceIdentities { axis, issues } => {
                write!(f, "the {axis} axis has invalid occurrence identities:")?;
                for issue in issues {
                    write!(f, " {}: {};", issue.field, issue.message)?;
                }
                Ok(())
            },
            Self::Matrix(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for MatrixReadingError {}

impl From<MatrixError> for MatrixReadingError {
    fn from(error: MatrixError) -> Self {
        Self::Matrix(error)
    }
}

pub fn project_two_reading_matrix(
    rows: &ReadingAxis<'_>,
    columns: &ReadingAxis<'_>,
) -> Result<Matrix, MatrixReadingError> {
    let row_axis = read_axis(rows, MatrixRole::Rows)?;
    let column_axis = read_axis(columns, MatrixRole::Columns)?;
    let mut relations: HashMap<(SourceRef, SourceRef), Vec<MatrixContributor>> = HashMap::new();
    for input in [rows, columns] {
        let sources = input
            .dataset
            .occurrences
            .iter()
            .map(|occurrence| (occurrence.occurrence_id.as_str(), &occurrence.source))
            .collect::<HashMap<_, _>>();
        for relationship in input.relationships {
            let (Some(from), Some(to)) = (
                sources.get(relationship.from_occurrence.as_str()),
                sources.get(relationship.to_occurrence.as_str()),
            ) else {
                continue;
            };
            relations
                .entry(((*from).clone(), (*to).clone()))
                .or_default()
                .push(MatrixContributor {
                    authority: input.authority.to_owned(),
                    source: SourceRef::new(DISCLOSED_RELATIONSHIP_ADAPTER, &relationship.id),
                    provenance: relationship.provenance.method.clone(),
                });
        }
    }
    Ok(derive_matrix(row_axis, column_axis, |row, column| {
        Ok(
            match relations.get(&(row.source.clone(), column.source.clone())) {
                Some(found) => CellReading::Relations(found.clone()),
                None => CellReading::NoRelation,
            },
        )
    })?)
}

fn read_axis(input: &ReadingAxis<'_>, role: MatrixRole) -> Result<MatrixAxis, MatrixReadingError> {
    if input.profile.surface != ReadingSurface::Spatial {
        return Err(MatrixReadingError::NotAnActorReading {
            axis: role,
            reading: input.profile.id.clone(),
        });
    }
    if input.profile.actor_scope != ActorScope::AdjacentRevision {
        let issues = occurrence_identity_issues(input.dataset);
        if !issues.is_empty() {
            return Err(MatrixReadingError::OccurrenceIdentities { axis: role, issues });
        }
    }
    let occurrences = &input.dataset.occurrences;
    let sources = match input.profile.actor_scope {
        ActorScope::AdjacentRevision => {
            let current = RevisionView {
                dataset: input.dataset,
                relationships: input.relationships,
            };
            let changes =
                classify_revisions(input.previous, current, &Comparison::default()).map_err(
                    |issues| MatrixReadingError::OccurrenceIdentities { axis: role, issues },
                )?;
            let mut by_id = input
                .previous
                .iter()
                .flat_map(|previous| &previous.dataset.occurrences)
                .chain(occurrences)
                .map(|occurrence| (occurrence.occurrence_id.as_str(), occurrence))
                .collect::<HashMap<_, _>>();
            changes
                .occurrences
                .iter()
                .filter_map(|entry| by_id.remove(entry.occurrence_id.as_str()))
                .map(|occurrence| axis_source(input, occurrence))
                .collect()
        },
        ActorScope::All => occurrences
            .iter()
            .map(|occurrence| axis_source(input, occurrence))
            .collect(),
        ActorScope::FocusAndNeighbors => {
            let focus = input
                .focus
                .filter(|focus| {
                    occurrences
                        .iter()
                        .any(|occurrence| occurrence.occurrence_id == *focus)
                })
                .ok_or(MatrixReadingError::MissingFocus { axis: role })?;
            let mut near = HashSet::from([focus]);
            for relationship in input.relationships {
                if relationship.from_occurrence == focus {
                    near.insert(relationship.to_occurrence.as_str());
                }
                if relationship.to_occurrence == focus {
                    near.insert(relationship.from_occurrence.as_str());
                }
            }
            occurrences
                .iter()
                .filter(|occurrence| near.contains(occurrence.occurrence_id.as_str()))
                .map(|occurrence| axis_source(input, occurrence))
                .collect()
        },
    };
    Ok(MatrixAxis {
        authority: input.authority.to_owned(),
        record: input.record.to_owned(),
        reading: input.profile.id.clone(),
        focus: input.focus.map(str::to_owned),
        generation: input.dataset.revision.as_str().to_owned(),
        sources,
    })
}

fn axis_source(input: &ReadingAxis<'_>, occurrence: &ProjectionOccurrence) -> MatrixAxisSource {
    MatrixAxisSource {
        source: occurrence.source.clone(),
        label: occurrence
            .values
            .get(input.label_field)
            .and_then(|value| value.text())
            .unwrap_or(&occurrence.occurrence_id)
            .to_owned(),
    }
}

#[cfg(test)]
#[path = "matrix_tests.rs"]
pub(crate) mod tests;
