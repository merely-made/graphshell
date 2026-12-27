use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Passed,
    Failed,
    TimedOut,
    Crashed,
    Unsupported,
    Skipped,
    Absent,
    Changed,
}

impl Outcome {
    pub const ALL: [Self; 8] = [
        Self::Passed,
        Self::Failed,
        Self::TimedOut,
        Self::Crashed,
        Self::Unsupported,
        Self::Skipped,
        Self::Absent,
        Self::Changed,
    ];
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::TimedOut => "timed out",
            Self::Crashed => "crashed",
            Self::Unsupported => "unsupported",
            Self::Skipped => "skipped",
            Self::Absent => "absent",
            Self::Changed => "changed",
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Failure {
    pub at: String,
    pub why: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observed {
    pub outcome: Outcome,
    pub checks: usize,
    pub failures: Vec<Failure>,
    pub needs: Vec<String>,
    pub world: Option<String>,
    pub grants: Vec<String>,
    pub component: Option<String>,
    pub adapter: Option<String>,
}

impl Observed {
    pub fn new(outcome: Outcome) -> Self {
        Self {
            outcome,
            checks: 0,
            failures: Vec::new(),
            needs: Vec::new(),
            world: None,
            grants: Vec::new(),
            component: None,
            adapter: None,
        }
    }

    pub fn because(outcome: Outcome, why: impl fmt::Display) -> Self {
        let mut seen = Self::new(outcome);
        seen.fail("", why);
        seen
    }

    pub fn fail(&mut self, at: impl fmt::Display, why: impl fmt::Display) {
        self.failures.push(Failure {
            at: at.to_string(),
            why: brief(&why.to_string()),
        });
    }
}

fn brief(text: &str) -> String {
    const EDGE: usize = 400;
    let line = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    let len = line.chars().count();
    if len <= 2 * EDGE {
        return line;
    }
    let start: String = line.chars().take(EDGE).collect();
    let end: String = line.chars().skip(len - EDGE).collect();
    format!("{start} ... {end}")
}

#[derive(Serialize)]
pub struct Row<'a> {
    pub suite: &'a str,
    pub case: &'a str,
    pub expected: Outcome,
    pub surprise: Option<String>,
    pub claimed: bool,
    pub seconds: f64,
    #[serde(flatten)]
    pub seen: Observed,
}

#[derive(Serialize)]
pub struct Host {
    pub build: String,
    pub version: &'static str,
    pub wasmtime: &'static str,
    pub target: String,
    pub backend: &'static str,
    pub optimized: bool,
}

#[derive(Serialize)]
pub struct Source {
    pub suite: &'static str,
    pub repository: &'static str,
    pub revision: String,
}

#[derive(Serialize)]
pub struct Report<'a> {
    pub host: Host,
    pub sources: Vec<Source>,
    pub results: &'a [Row<'a>],
}
