use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::Result;
use crate::report::{Observed, Outcome};
use crate::suites::{Case, SUITES};

const RECORDED: &str = include_str!("../support.toml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Support {
    #[serde(default, rename = "claim")]
    pub claims: Vec<Claim>,
    #[serde(default)]
    known: Vec<Known>,
    #[serde(default)]
    requires: Vec<Requires>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub name: String,
    pub suite: String,
    pub cases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Requires {
    machine: String,
    suite: String,
    cases: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    suite: String,
    cases: Vec<String>,
    outcome: Outcome,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    at: Vec<String>,
    why: String,
}

pub struct Expected<'a> {
    pub outcome: Outcome,
    pub why: Option<&'a str>,
    needs: &'a [String],
    at: &'a [String],
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

impl Claim {
    pub fn covers(&self, suite: &str, case: &str) -> bool {
        self.suite == suite && self.cases.iter().any(|pattern| matches(pattern, case))
    }
}

impl Requires {
    fn covers(&self, suite: &str, case: &str) -> bool {
        self.suite == suite && self.cases.iter().any(|pattern| matches(pattern, case))
    }
}

impl Support {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let text = match path {
            Some(path) => fs::read_to_string(path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?,
            None => RECORDED.to_owned(),
        };
        toml::from_str(&text)
            .map_err(|error| format!("the support file is damaged: {error}").into())
    }

    pub fn check_lacks(&self, lacks: &[String]) -> Result<()> {
        match lacks
            .iter()
            .find(|name| self.requires.iter().all(|needs| needs.machine != **name))
        {
            Some(name) => Err(format!("no case is known to require {name}").into()),
            None => Ok(()),
        }
    }

    pub fn lacking<'a>(&self, lacks: &'a [String], suite: &str, case: &str) -> Option<&'a str> {
        let short = |name: &&String| {
            self.requires
                .iter()
                .any(|needs| needs.machine == **name && needs.covers(suite, case))
        };
        lacks.iter().find(short).map(String::as_str)
    }

    pub fn expected(&self, suite: &str, case: &str) -> Expected<'_> {
        self.known
            .iter()
            .find(|known| known.suite == suite && known.cases.iter().any(|name| name == case))
            .map_or(
                Expected {
                    outcome: Outcome::Passed,
                    why: None,
                    needs: &[],
                    at: &[],
                },
                |known| Expected {
                    outcome: known.outcome,
                    why: Some(&known.why),
                    needs: &known.needs,
                    at: &known.at,
                },
            )
    }

    pub fn contradictions(&self, suites: &[(&str, &[Case])]) -> Vec<String> {
        let mut found = Vec::new();
        let names = |suite: &str| {
            suites
                .iter()
                .find(|(name, _)| *name == suite)
                .map(|(_, cases)| *cases)
        };
        let unknown = |suite: &str| SUITES.iter().all(|known| known.name != suite);
        let lists = self
            .claims
            .iter()
            .map(|claim| {
                (
                    format!("claim {:?}", claim.name),
                    &claim.suite,
                    &claim.cases,
                )
            })
            .chain(self.requires.iter().map(|needs| {
                (
                    format!("the need for {}", needs.machine),
                    &needs.suite,
                    &needs.cases,
                )
            }));
        for (label, suite, patterns) in lists {
            if unknown(suite) {
                found.push(format!("{label} names no suite: {suite}"));
                continue;
            }
            let Some(cases) = names(suite) else {
                continue;
            };
            for pattern in patterns {
                if !cases.iter().any(|case| matches(pattern, &case.name)) {
                    found.push(format!(
                        "{label} rests on {suite} {pattern}, which is not in the inventory"
                    ));
                }
            }
        }
        let mut listed = BTreeSet::new();
        for known in &self.known {
            if known.outcome == Outcome::Passed {
                found.push(format!(
                    "{} {} is listed as passing; only other outcomes are listed",
                    known.suite,
                    known.cases.join(", ")
                ));
            }
            for case in &known.cases {
                let label = format!("{} {case}", known.suite);
                if !listed.insert((&known.suite, case)) {
                    found.push(format!("{label} is listed twice"));
                }
                if unknown(&known.suite) {
                    found.push(format!("{label} names no suite"));
                } else if names(&known.suite)
                    .is_some_and(|cases| cases.iter().all(|other| other.name != *case))
                {
                    found.push(format!("{label} is not in the inventory"));
                }
                for claim in self
                    .claims
                    .iter()
                    .filter(|claim| claim.covers(&known.suite, case))
                {
                    found.push(format!(
                        "claim {:?} covers {label}, listed as {}: {}",
                        claim.name, known.outcome, known.why
                    ));
                }
            }
        }
        found
    }
}

impl Expected<'_> {
    pub fn surprise(&self, seen: &Observed) -> Option<String> {
        if seen.outcome == Outcome::Skipped {
            return None;
        }
        if seen.outcome != self.outcome {
            return Some(format!("expected {}, got {}", self.outcome, seen.outcome));
        }
        if !self.needs.is_empty() && self.needs != seen.needs {
            return Some(format!(
                "expected it to need {}, but it needs {}",
                self.needs.join(", "),
                seen.needs.join(", ")
            ));
        }
        let at: Vec<_> = seen.failures.iter().map(|failure| &failure.at).collect();
        if !self.at.is_empty() && !self.at.iter().eq(at.iter().copied()) {
            let list = |of: &mut dyn Iterator<Item = &String>| {
                of.map(String::as_str).collect::<Vec<_>>().join(", ")
            };
            return Some(format!(
                "expected failures at {}, got them at {}",
                list(&mut self.at.iter()),
                list(&mut at.into_iter())
            ));
        }
        None
    }
}
