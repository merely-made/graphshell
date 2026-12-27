use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use wasi_host::Hash;

use crate::Result;
use crate::programs::{self, On};
use crate::report::{Host, Observed, Outcome, Report, Row, Source};
use crate::scripts;
use crate::suites::{Case, Difference, Inventory, Kind, Suite};
use crate::support::Support;

pub struct Options {
    pub checkouts: PathBuf,
    pub suites: Vec<&'static Suite>,
    pub case: Option<String>,
    pub jobs: usize,
    pub limit: Duration,
    pub report: Option<PathBuf>,
    pub stock: Option<PathBuf>,
    pub lacks: Vec<String>,
}

struct Planned<'a> {
    suite: &'static Suite,
    case: &'a Case,
    settled: Option<Observed>,
}

struct Shelf {
    suite: &'static Suite,
    recorded: Inventory,
    cases: Vec<Case>,
    differences: BTreeMap<String, Difference>,
}

pub fn all(options: &Options, support: &Support, inventories: Option<&Path>) -> Result<bool> {
    support.check_lacks(&options.lacks)?;
    let mut shelves = Vec::new();
    for suite in &options.suites {
        let recorded = suite.recorded(inventories)?;
        let found = suite.found(&options.checkouts)?;
        shelves.push(Shelf {
            suite,
            cases: recorded.cases(suite),
            differences: recorded.differences(&found),
            recorded,
        });
    }
    let named: Vec<_> = shelves
        .iter()
        .map(|shelf| (shelf.suite.name, shelf.cases.as_slice()))
        .collect();
    let mut problems = support.contradictions(&named);
    let mut planned = Vec::new();
    for shelf in &shelves {
        problems.extend(shelf.new_files());
        planned.extend(shelf.plan(options, support));
    }
    let rows = observe(options, support, &planned);
    if let Some(path) = &options.report {
        let report = Report {
            host: host()?,
            sources: shelves
                .iter()
                .map(|shelf| Source {
                    suite: shelf.suite.name,
                    repository: shelf.suite.repository,
                    revision: shelf.recorded.revision.clone(),
                })
                .collect(),
            results: &rows,
        };
        fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    }
    let whole = options.case.is_none();
    Ok(crate::summary::print(&rows, support, &problems, whole))
}

impl Shelf {
    fn new_files(&self) -> Vec<String> {
        self.differences
            .iter()
            .filter(|(_, difference)| **difference == Difference::New)
            .map(|(path, _)| format!("{} {path} is not in the inventory", self.suite.name))
            .collect()
    }

    fn plan(&self, options: &Options, support: &Support) -> Vec<Planned<'_>> {
        let skipped = |case: &Case| {
            let lacking = support.lacking(&options.lacks, self.suite.name, &case.name)?;
            let why = format!("needs {lacking}, which this run does without");
            Some(Observed::because(Outcome::Skipped, why))
        };
        self.cases
            .iter()
            .filter(|case| {
                options
                    .case
                    .as_ref()
                    .is_none_or(|text| case.name.contains(text))
            })
            .map(|case| Planned {
                suite: self.suite,
                case,
                settled: self.settled(case).or_else(|| skipped(case)),
            })
            .collect()
    }

    fn settled(&self, case: &Case) -> Option<Observed> {
        if self.differences.get(&case.path) == Some(&Difference::Missing) {
            return Some(Observed::new(Outcome::Absent));
        }
        let changed: Vec<_> = self
            .differences
            .iter()
            .filter(|(path, difference)| {
                **difference != Difference::New && self.suite.needs_file(case, path)
            })
            .map(|(path, _)| path.as_str())
            .collect();
        (!changed.is_empty()).then(|| {
            Observed::because(
                Outcome::Changed,
                format!("not as recorded: {}", changed.join(", ")),
            )
        })
    }
}

fn observe<'a>(options: &Options, support: &Support, planned: &[Planned<'a>]) -> Vec<Row<'a>> {
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..options.jobs.min(planned.len()) {
            scope.spawn(|| {
                while let Some(plan) = planned.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let started = Instant::now();
                    let seen = plan.settled.clone().unwrap_or_else(|| {
                        apart(options, plan.suite, plan.case)
                            .unwrap_or_else(|error| Observed::because(Outcome::Crashed, error))
                    });
                    let (suite, case) = (plan.suite.name, plan.case.name.as_str());
                    let expected = support.expected(suite, case);
                    let row = Row {
                        suite,
                        case,
                        expected: expected.outcome,
                        surprise: expected.surprise(&seen),
                        claimed: support.claims.iter().any(|claim| claim.covers(suite, case)),
                        seconds: started.elapsed().as_secs_f64(),
                        seen,
                    };
                    rows.lock()
                        .expect("no worker panics while it holds the rows")
                        .push(row);
                }
            });
        }
    });
    let mut rows = rows
        .into_inner()
        .expect("no worker panics while it holds the rows");
    let place = |row: &Row| {
        options
            .suites
            .iter()
            .position(|suite| suite.name == row.suite)
            .unwrap_or(usize::MAX)
    };
    rows.sort_by(|a, b| (place(a), a.case).cmp(&(place(b), b.case)));
    rows
}

fn apart(options: &Options, suite: &Suite, case: &Case) -> Result<Observed> {
    let scratch = tempfile::tempdir()?;
    let (out, err) = (scratch.path().join("out"), scratch.path().join("err"));
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["case", suite.name, &case.name])
        .arg(suite.case_file(&options.checkouts, case))
        .arg(scratch.path())
        .args(&options.stock)
        .env("WAST_STRICT_COMPONENT_INDICES", "1")
        .stdin(Stdio::null())
        .stdout(File::create(&out)?)
        .stderr(File::create(&err)?);
    let mut child = command.spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > options.limit {
            child.kill()?;
            child.wait()?;
            return Ok(Observed::because(
                Outcome::TimedOut,
                format!("still running after {:?}", options.limit),
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    if status.success()
        && let Ok(seen) = serde_json::from_slice(&fs::read(&out)?)
    {
        return Ok(seen);
    }
    let said = String::from_utf8_lossy(&fs::read(&err)?).trim().to_owned();
    Ok(Observed::because(
        Outcome::Crashed,
        format!("{status}; {said}"),
    ))
}

pub fn one(
    suite: &Suite,
    name: &str,
    path: &Path,
    scratch: &Path,
    stock: Option<PathBuf>,
) -> Result<()> {
    let seen = match suite.kind {
        Kind::Script => scripts::run(name, path, suite.name == "core"),
        Kind::Program => {
            let on = stock.map_or(On::Graphshell, On::Stock);
            programs::run(path, &on, scratch)
        },
    };
    let seen = seen.unwrap_or_else(|error| Observed::because(Outcome::Failed, error));
    println!("{}", serde_json::to_string(&seen)?);
    Ok(())
}

fn host() -> Result<Host> {
    Ok(Host {
        build: Hash::sha256(&fs::read(std::env::current_exe()?)?).to_oci(),
        version: env!("CARGO_PKG_VERSION"),
        wasmtime: wasmtime_wast::VERSION,
        target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        backend: if cfg!(feature = "pulley") {
            "pulley"
        } else {
            "cranelift"
        },
        optimized: !cfg!(debug_assertions),
    })
}
