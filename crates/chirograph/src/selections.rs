use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub source: String,
    pub targets: Vec<SelectionTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SelectionTarget {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionRole {
    Focus,
    Filter,
    Brush,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionResolution {
    Single,
    Crossfilter,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionClause {
    pub role: SelectionRole,
    pub targets: Vec<SelectionTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatedSelection {
    pub resolution: SelectionResolution,
    pub clauses: BTreeMap<String, SelectionClause>,
}

impl Selection {
    pub fn one(source: impl Into<String>, kind: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            targets: vec![SelectionTarget {
                kind: kind.into(),
                id: id.into(),
            }],
        }
    }

    pub fn cleared(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            targets: Vec::new(),
        }
    }

    pub fn is_cleared(&self) -> bool {
        self.targets.is_empty()
    }

    pub fn is_foreign_to(&self, other: &Selection) -> bool {
        self.source != other.source
    }
}

impl CoordinatedSelection {
    pub fn new(resolution: SelectionResolution) -> Self {
        Self {
            resolution,
            clauses: BTreeMap::new(),
        }
    }

    pub fn set(&mut self, role: SelectionRole, selection: Selection) {
        self.clauses.insert(
            selection.source,
            SelectionClause {
                role,
                targets: selection.targets,
            },
        );
    }

    pub fn remove(&mut self, source: &str) -> bool {
        self.clauses.remove(source).is_some()
    }

    pub fn targets_for(&self, consumer: &str) -> Option<BTreeSet<SelectionTarget>> {
        match self.resolution {
            SelectionResolution::Single => self
                .clauses
                .values()
                .next()
                .map(|clause| clause.targets.iter().cloned().collect()),
            SelectionResolution::Crossfilter => {
                let mut foreign = self
                    .clauses
                    .iter()
                    .filter(|(source, _)| source.as_str() != consumer)
                    .map(|(_, clause)| clause.targets.iter().cloned().collect::<BTreeSet<_>>());
                let mut resolved = foreign.next()?;
                for targets in foreign {
                    resolved.retain(|target| targets.contains(target));
                }
                Some(resolved)
            },
        }
    }
}
