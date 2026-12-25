use sceno::{Fold, FoldBoundary, FoldDirection, FoldRule, InstanceId, StandIn, Vec2};
use scenotime::{FoldId, SceneSnapshot, SceneTables};

#[derive(Clone, Debug, PartialEq)]
pub struct FoldReading {
    pub fold: FoldId,
    pub stand_in: Option<InstanceId>,
    pub summary_label: Option<String>,
    pub members: Vec<InstanceId>,
    pub hidden: Vec<InstanceId>,
    pub rule: Option<FoldRule>,
    pub label: Option<String>,
    pub boundary: Option<FoldBoundary>,
    pub summary_at: Option<Vec2>,
}

impl FoldReading {
    pub fn new(fold: FoldId, value: &Fold) -> Self {
        Self {
            fold,
            stand_in: value.stand_in_member(),
            summary_label: match &value.stand_in {
                StandIn::Summary { label } => label.clone(),
                StandIn::Member(_) => None,
            },
            members: value.members.clone(),
            hidden: value.hidden().collect(),
            rule: value.rule.clone(),
            label: value.label.clone(),
            boundary: value.boundary.clone(),
            summary_at: None,
        }
    }

    fn of(tables: &SceneTables, fold: FoldId, value: &Fold) -> Self {
        let mut reading = Self::new(fold, value);
        if reading.stand_in.is_none() {
            reading.summary_at = centroid(tables, &value.members);
        }
        reading
    }

    pub fn badge(&self) -> String {
        format!("+{}", self.hidden.len())
    }

    pub fn stand_in_name(&self, name_of: impl Fn(InstanceId) -> String) -> String {
        match (self.stand_in, &self.summary_label) {
            (Some(member), _) => name_of(member),
            (None, Some(label)) => label.clone(),
            (None, None) => format!("{} folded items", self.members.len()),
        }
    }

    pub fn description(&self, name_of: impl Fn(InstanceId) -> String) -> Option<String> {
        match &self.label {
            Some(label) => Some(label.clone()),
            None => self.rule_text(name_of),
        }
    }

    pub fn rule_text(&self, name_of: impl Fn(InstanceId) -> String) -> Option<String> {
        Some(match self.rule.as_ref()? {
            FoldRule::Selection => "chosen by selection".to_owned(),
            FoldRule::Descendants {
                root,
                family,
                direction,
            } => {
                let family = family.replace(['_', '-'], " ");
                match direction {
                    FoldDirection::Outgoing => {
                        format!("{} and everything it reaches by {family}", name_of(*root))
                    },
                    FoldDirection::Incoming => format!(
                        "{} and everything that reaches it by {family}",
                        name_of(*root)
                    ),
                }
            },
        })
    }
}

pub fn read_folds(snapshot: &SceneSnapshot) -> Vec<FoldReading> {
    snapshot
        .active_folds()
        .into_iter()
        .map(|(id, fold)| FoldReading::of(&snapshot.tables, id, fold))
        .collect()
}

fn centroid(tables: &SceneTables, members: &[InstanceId]) -> Option<Vec2> {
    let mut sum = Vec2::ZERO;
    for member in members {
        let item = tables.items.get(member.0 as usize)?.as_ref()?;
        let at = tables
            .space_to_world(item.space)?
            .apply(item.transform.translate);
        sum = Vec2::new(sum.x + at.x, sum.y + at.y);
    }
    let count = members.len() as f32;
    (count > 0.0).then(|| Vec2::new(sum.x / count, sum.y / count))
}
