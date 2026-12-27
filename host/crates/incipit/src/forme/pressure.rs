use std::collections::HashMap;

use crate::forme::MemberId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Active,
    Warm,
    Cold,
}

pub type Origin = String;

#[derive(Clone, Debug)]
pub struct PressurePolicy {
    pub global_warm_budget: usize,

    pub per_origin_warm_budget: usize,

    pub exempt_origins: Vec<Origin>,
}

impl Default for PressurePolicy {
    fn default() -> Self {
        Self {
            global_warm_budget: 100,
            per_origin_warm_budget: 20,
            exempt_origins: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct OriginSummary<N: MemberId> {
    pub origin: Origin,
    pub active_members: Vec<N>,
    pub warm_members: Vec<N>,
    pub cold_members: Vec<N>,
}

impl<N: MemberId> OriginSummary<N> {
    pub fn warm_pressure(&self) -> usize {
        self.active_members.len() + self.warm_members.len()
    }

    pub fn total(&self) -> usize {
        self.active_members.len() + self.warm_members.len() + self.cold_members.len()
    }
}

#[derive(Clone, Debug)]
pub struct PolicyEvaluation<N: MemberId> {
    pub recommended_demotions: Vec<N>,

    pub origin_summaries: Vec<OriginSummary<N>>,

    pub global_budget_exceeded: bool,

    pub over_budget_origins: Vec<Origin>,
}

pub fn group_by_origin<N: MemberId>(
    presentations: &[(N, Lifecycle)],
    origin_of: &dyn Fn(&N) -> Origin,
) -> Vec<OriginSummary<N>> {
    let mut groups: HashMap<Origin, OriginSummary<N>> = HashMap::new();

    for (member, entry) in presentations.iter() {
        let origin = origin_of(member);
        let summary = groups
            .entry(origin.clone())
            .or_insert_with(|| OriginSummary {
                origin,
                active_members: Vec::new(),
                warm_members: Vec::new(),
                cold_members: Vec::new(),
            });
        match entry {
            Lifecycle::Active => summary.active_members.push(member.clone()),
            Lifecycle::Warm => summary.warm_members.push(member.clone()),
            Lifecycle::Cold => summary.cold_members.push(member.clone()),
        }
    }

    let mut summaries: Vec<_> = groups.into_values().collect();
    summaries.sort_by(|a, b| b.warm_pressure().cmp(&a.warm_pressure()));
    summaries
}

pub fn evaluate<N: MemberId>(
    presentations: &[(N, Lifecycle)],
    policy: &PressurePolicy,
    origin_of: &dyn Fn(&N) -> Origin,
    last_touched: &dyn Fn(&N) -> u64,
) -> PolicyEvaluation<N> {
    let summaries = group_by_origin(presentations, origin_of);

    let mut demotions: Vec<N> = Vec::new();
    let mut over_budget_origins: Vec<Origin> = Vec::new();

    for summary in &summaries {
        if policy.exempt_origins.contains(&summary.origin) {
            continue;
        }

        let warm_count = summary.warm_pressure();
        if warm_count > policy.per_origin_warm_budget {
            over_budget_origins.push(summary.origin.clone());

            let excess = warm_count - policy.per_origin_warm_budget;
            let mut candidates: Vec<_> = summary.warm_members.clone();
            candidates.sort_by_key(|m| last_touched(m));

            for member in candidates.into_iter().take(excess) {
                demotions.push(member);
            }
        }
    }

    let current_warm: usize = summaries.iter().map(|s| s.warm_pressure()).sum();
    let global_exceeded = current_warm > policy.global_warm_budget;

    if global_exceeded {
        let already_demoting = demotions.len();
        let still_warm = current_warm.saturating_sub(already_demoting);
        let global_excess = still_warm.saturating_sub(policy.global_warm_budget);

        if global_excess > 0 {
            let mut global_candidates: Vec<(N, u64)> = Vec::new();
            for summary in &summaries {
                if policy.exempt_origins.contains(&summary.origin) {
                    continue;
                }
                for member in &summary.warm_members {
                    if !demotions.contains(member) {
                        global_candidates.push((member.clone(), last_touched(member)));
                    }
                }
            }
            global_candidates.sort_by_key(|(_, t)| *t);

            for (member, _) in global_candidates.into_iter().take(global_excess) {
                demotions.push(member);
            }
        }
    }

    PolicyEvaluation {
        recommended_demotions: demotions,
        origin_summaries: summaries,
        global_budget_exceeded: global_exceeded,
        over_budget_origins,
    }
}

pub fn cold_sweep_origin<N: MemberId>(
    presentations: &[(N, Lifecycle)],
    origin_of: &dyn Fn(&N) -> Origin,
    target_origin: &str,
) -> Vec<N> {
    presentations
        .iter()
        .filter(|(member, entry)| *entry != Lifecycle::Cold && origin_of(member) == target_origin)
        .map(|(member, _)| member.clone())
        .collect()
}

pub fn warm_pressure_by_origin<N: MemberId>(
    presentations: &[(N, Lifecycle)],
    origin_of: &dyn Fn(&N) -> Origin,
) -> Vec<(Origin, usize)> {
    let summaries = group_by_origin(presentations, origin_of);
    summaries
        .into_iter()
        .map(|s| {
            let pressure = s.warm_pressure();
            (s.origin, pressure)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin_for_test(member: &u64) -> Origin {
        match member {
            1..=5 => "example.com".to_string(),
            6..=10 => "other.org".to_string(),
            _ => "unknown".to_string(),
        }
    }

    #[test]
    fn group_by_origin_separates_correctly() {
        let presentations = [
            (1, Lifecycle::Active),
            (2, Lifecycle::Warm),
            (6, Lifecycle::Cold),
        ];
        let groups = group_by_origin(&presentations, &origin_for_test);
        assert_eq!(groups.len(), 2);

        let example = groups.iter().find(|g| g.origin == "example.com").unwrap();
        assert_eq!(example.active_members.len(), 1);
        assert_eq!(example.warm_members.len(), 1);
        assert_eq!(example.cold_members.len(), 0);

        let other = groups.iter().find(|g| g.origin == "other.org").unwrap();
        assert_eq!(other.cold_members.len(), 1);
    }

    #[test]
    fn per_origin_budget_enforced() {
        let presentations = [
            (1, Lifecycle::Warm),
            (2, Lifecycle::Warm),
            (3, Lifecycle::Warm),
            (4, Lifecycle::Warm),
            (5, Lifecycle::Warm),
        ];
        let policy = PressurePolicy {
            global_warm_budget: 100,
            per_origin_warm_budget: 3,
            exempt_origins: vec![],
        };
        let last_touched = |m: &u64| *m;

        let eval = evaluate(&presentations, &policy, &origin_for_test, &last_touched);

        assert_eq!(eval.recommended_demotions.len(), 2);
        assert!(
            eval.over_budget_origins
                .contains(&"example.com".to_string())
        );

        let demoted = eval.recommended_demotions;
        assert!(demoted.contains(&1));
        assert!(demoted.contains(&2));
    }

    #[test]
    fn exempt_origins_are_preserved() {
        let presentations = [
            (1, Lifecycle::Warm),
            (2, Lifecycle::Warm),
            (3, Lifecycle::Warm),
            (4, Lifecycle::Warm),
            (5, Lifecycle::Warm),
        ];
        let policy = PressurePolicy {
            global_warm_budget: 100,
            per_origin_warm_budget: 2,
            exempt_origins: vec!["example.com".to_string()],
        };
        let last_touched = |m: &u64| *m;

        let eval = evaluate(&presentations, &policy, &origin_for_test, &last_touched);
        assert!(eval.recommended_demotions.is_empty());
    }

    #[test]
    fn global_budget_triggers_cross_origin_demotion() {
        let presentations = [
            (1, Lifecycle::Warm),
            (2, Lifecycle::Warm),
            (3, Lifecycle::Warm),
            (6, Lifecycle::Warm),
            (7, Lifecycle::Warm),
            (8, Lifecycle::Warm),
        ];
        let policy = PressurePolicy {
            global_warm_budget: 4,
            per_origin_warm_budget: 10,
            exempt_origins: vec![],
        };
        let last_touched = |m: &u64| *m;

        let eval = evaluate(&presentations, &policy, &origin_for_test, &last_touched);
        assert!(eval.global_budget_exceeded);
        assert_eq!(eval.recommended_demotions.len(), 2);

        let demoted = eval.recommended_demotions;
        assert!(demoted.contains(&1));
        assert!(demoted.contains(&2));
    }

    #[test]
    fn active_members_not_demoted_by_per_origin() {
        let presentations = [
            (1, Lifecycle::Active),
            (2, Lifecycle::Active),
            (3, Lifecycle::Active),
        ];
        let policy = PressurePolicy {
            global_warm_budget: 100,
            per_origin_warm_budget: 2,
            exempt_origins: vec![],
        };
        let last_touched = |m: &u64| *m;

        let eval = evaluate(&presentations, &policy, &origin_for_test, &last_touched);
        assert!(eval.recommended_demotions.is_empty());
    }

    #[test]
    fn cold_sweep_origin_works() {
        let presentations = [
            (1, Lifecycle::Active),
            (2, Lifecycle::Warm),
            (3, Lifecycle::Cold),
            (6, Lifecycle::Active),
        ];
        let actions = cold_sweep_origin(&presentations, &origin_for_test, "example.com");
        assert_eq!(actions.len(), 2);

        let swept = actions;
        assert!(swept.contains(&1));
        assert!(swept.contains(&2));
        assert!(!swept.contains(&6));
    }
}
