use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub struct Run {
    pub freed: Vec<usize>,
    pub live: Vec<usize>,
    pub frame: usize,
}

pub const OUTER_FRAME: usize = usize::MAX;

fn counts(run: &Run) -> BTreeMap<(bool, usize), usize> {
    let outer = |size: usize| if size == run.frame { OUTER_FRAME } else { size };
    let mut counts = BTreeMap::new();
    let blocks = run.freed.iter().map(|&size| (false, outer(size)));
    for key in blocks.chain(run.live.iter().map(|&size| (true, outer(size)))) {
        *counts.entry(key).or_insert(0) += 1;
    }
    counts
}

pub fn own_blocks(runs: &[Run], baseline: &[&[Run]]) -> BTreeSet<(bool, usize)> {
    let keys = |run: &Run| counts(run).into_keys().collect::<BTreeSet<_>>();
    let seen: BTreeSet<(bool, usize)> = baseline
        .iter()
        .flat_map(|runs| runs.iter())
        .flat_map(keys)
        .collect();
    let mut always = keys(&runs[0]);
    for run in &runs[1..] {
        always = always.intersection(&keys(run)).copied().collect();
    }
    always.difference(&seen).copied().collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    Intermittent,
    BaselineSize {
        host_copies: usize,
        baseline_copies: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unjudged {
    pub live: bool,
    pub size: usize,
    pub runs: usize,
    pub reason: Reason,
}

impl fmt::Display for Unjudged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.live { "live" } else { "freed uncleared" };
        let size = if self.size == OUTER_FRAME {
            "outer frame".to_string()
        } else {
            self.size.to_string()
        };
        write!(f, "{kind} {size} in {} host run(s): ", self.runs)?;
        match &self.reason {
            Reason::Intermittent => write!(f, "intermittent, in no baseline"),
            Reason::BaselineSize {
                host_copies,
                baseline_copies,
            } => write!(
                f,
                "baseline size, up to {host_copies} host copies against {baseline_copies}"
            ),
        }
    }
}

pub fn unjudged(runs: &[Run], baseline: &[&[Run]]) -> Vec<Unjudged> {
    let own = own_blocks(runs, baseline);
    let most = |runs: &mut dyn Iterator<Item = &Run>| {
        let mut most: BTreeMap<(bool, usize), (usize, usize)> = BTreeMap::new();
        for run in runs {
            for (key, copies) in counts(run) {
                let entry = most.entry(key).or_insert((0, 0));
                entry.0 += 1;
                entry.1 = entry.1.max(copies);
            }
        }
        most
    };
    let base = most(&mut baseline.iter().flat_map(|runs| runs.iter()));
    most(&mut runs.iter())
        .into_iter()
        .filter(|(key, _)| !own.contains(key))
        .map(|((live, size), (seen_in, host_copies))| Unjudged {
            live,
            size,
            runs: seen_in,
            reason: match base.get(&(live, size)) {
                Some(&(_, baseline_copies)) => Reason::BaselineSize {
                    host_copies,
                    baseline_copies,
                },
                None => Reason::Intermittent,
            },
        })
        .collect()
}
