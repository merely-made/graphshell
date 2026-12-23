mod features;
mod programs;
mod report;
mod run;
mod scripts;
mod suites;
mod summary;
mod support;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use suites::{SUITES, Suite};
use support::Support;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "graphshell-wasm-tests fetch DIR [SUITE...] [--latest]
graphshell-wasm-tests run DIR [SUITE...] [options]
graphshell-wasm-tests list [SUITE...] [options]
graphshell-wasm-tests record DIR OUT [SUITE...]

Fetch checks each suite out under DIR at the revision its inventory names, or
at the head of its branch with --latest. Run compares DIR with the inventory,
runs every case in a process of its own and compares the results with the
support file. It exits 1 on any difference. List shows what is claimed, what is
known not to pass and what nothing claims. Record writes the inventory of the
suites in DIR into OUT.

  --case TEXT          only the cases with TEXT in their name
  --jobs N             cases to run at once (default: one for each processor)
  --seconds N          time limit for one case (default 60)
  --report FILE        write every result as JSON
  --stock WASMTIME     run the WASI programs on this Wasmtime, not on Graphshell
  --without NAME       skip the cases that require NAME of the machine (ipv6)
  --inventories DIR    read the inventories from DIR
  --support FILE       read claims and known results from FILE";

fn main() {
    let code = match execute() {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(error) => {
            eprintln!("graphshell-wasm-tests: {error}");
            2
        },
    };
    std::process::exit(code);
}

#[derive(Default)]
struct Flags {
    latest: bool,
    case: Option<String>,
    jobs: Option<usize>,
    seconds: Option<u64>,
    report: Option<PathBuf>,
    stock: Option<PathBuf>,
    lacks: Vec<String>,
    inventories: Option<PathBuf>,
    support: Option<PathBuf>,
}

fn execute() -> Result<bool> {
    let mut args = env::args_os().skip(1);
    let mode = args.next().unwrap_or_default();
    if mode == "case" {
        return alone(args.collect());
    }
    let (words, flags) = parse(args.map(|arg| arg.into_string()))?;
    let mut words = words.into_iter();
    let mut path = |what: &str| -> Result<PathBuf> {
        Ok(words
            .next()
            .ok_or_else(|| format!("{what} is missing\n\n{HELP}"))?
            .into())
    };
    match mode.to_str() {
        Some("fetch") => {
            let dir = path("DIR")?;
            for suite in chosen(words)? {
                fetch(suite, &dir, &flags)?;
            }
            Ok(true)
        },
        Some("run") => {
            let options = run::Options {
                checkouts: path("DIR")?,
                suites: chosen(words)?,
                case: flags.case,
                jobs: match flags.jobs {
                    Some(jobs) => jobs.max(1),
                    None => std::thread::available_parallelism()?.get(),
                },
                limit: Duration::from_secs(flags.seconds.unwrap_or(60)),
                report: flags.report,
                stock: flags.stock,
                lacks: flags.lacks,
            };
            let support = Support::load(flags.support.as_deref())?;
            run::all(&options, &support, flags.inventories.as_deref())
        },
        Some("list") => list(&chosen(words)?, &flags),
        Some("record") => {
            let (dir, out) = (path("DIR")?, path("OUT")?);
            for suite in chosen(words)? {
                record(suite, &dir, &out)?;
            }
            Ok(true)
        },
        _ => {
            println!("{HELP}");
            Ok(true)
        },
    }
}

fn alone(args: Vec<std::ffi::OsString>) -> Result<bool> {
    let [suite, name, path, scratch, stock @ ..] = args.as_slice() else {
        return Err(HELP.into());
    };
    let text = |of: &std::ffi::OsString| of.to_str().map(str::to_owned).ok_or(HELP);
    run::one(
        suites::named(&text(suite)?)?,
        &text(name)?,
        Path::new(path),
        Path::new(scratch),
        stock.first().map(PathBuf::from),
    )?;
    Ok(true)
}

fn parse(
    mut args: impl Iterator<Item = std::result::Result<String, std::ffi::OsString>>,
) -> Result<(Vec<String>, Flags)> {
    let mut next = || -> Result<Option<String>> {
        args.next()
            .transpose()
            .map_err(|arg| format!("{arg:?} is not text").into())
    };
    let mut words = Vec::new();
    let mut flags = Flags::default();
    while let Some(word) = next()? {
        if word == "--latest" {
            flags.latest = true;
            continue;
        }
        if !word.starts_with("--") {
            words.push(word);
            continue;
        }
        let value = next()?.ok_or_else(|| format!("{word} needs a value"))?;
        match word.as_str() {
            "--case" => flags.case = Some(value),
            "--jobs" => flags.jobs = Some(value.parse()?),
            "--seconds" => flags.seconds = Some(value.parse()?),
            "--report" => flags.report = Some(value.into()),
            "--stock" => flags.stock = Some(value.into()),
            "--without" => flags.lacks.push(value),
            "--inventories" => flags.inventories = Some(value.into()),
            "--support" => flags.support = Some(value.into()),
            _ => return Err(format!("no option {word}\n\n{HELP}").into()),
        }
    }
    Ok((words, flags))
}

fn chosen(names: impl Iterator<Item = String>) -> Result<Vec<&'static Suite>> {
    let named = names
        .map(|name| suites::named(&name))
        .collect::<Result<Vec<_>>>()?;
    Ok(if named.is_empty() {
        SUITES.iter().collect()
    } else {
        named
    })
}

fn fetch(suite: &Suite, dir: &Path, flags: &Flags) -> Result<()> {
    let revision = if flags.latest {
        suite.branch.to_owned()
    } else {
        suite.recorded(flags.inventories.as_deref())?.revision
    };
    suites::fetch(suite, dir, &revision)?;
    println!(
        "{}: {} at {}",
        suite.name,
        suite.repository,
        suites::head(suite, dir)?
    );
    Ok(())
}

fn record(suite: &Suite, dir: &Path, out: &Path) -> Result<()> {
    let mut found = suite.found(dir)?;
    if found.cases(suite).is_empty() {
        return Err(format!("{} holds no {} cases", dir.display(), suite.name).into());
    }
    found.revision = suites::head(suite, dir)?;
    fs::write(
        out.join(format!("{}.sha256", suite.name)),
        found.text(suite),
    )?;
    println!(
        "{}: {} files at {}",
        suite.name,
        found.len(),
        found.revision
    );
    Ok(())
}

fn list(chosen: &[&'static Suite], flags: &Flags) -> Result<bool> {
    let support = Support::load(flags.support.as_deref())?;
    let mut shelves = Vec::new();
    for suite in chosen {
        let recorded = suite.recorded(flags.inventories.as_deref())?;
        let cases = recorded.cases(suite);
        println!(
            "{}: {} cases from {} at {}",
            suite.name,
            cases.len(),
            suite.repository,
            recorded.revision
        );
        for case in &cases {
            if flags
                .case
                .as_ref()
                .is_some_and(|text| !case.name.contains(text.as_str()))
            {
                continue;
            }
            let claims: Vec<_> = support
                .claims
                .iter()
                .filter(|claim| claim.covers(suite.name, &case.name))
                .map(|claim| claim.name.as_str())
                .collect();
            let expected = support.expected(suite.name, &case.name);
            match (claims.as_slice(), expected.why) {
                ([], Some(why)) => println!("  {}: {}: {why}", case.name, expected.outcome),
                ([], None) => println!("  {}: no claim", case.name),
                (claims, _) => println!("  {}: {}", case.name, claims.join("; ")),
            }
        }
        shelves.push((suite.name, cases));
    }
    let named: Vec<_> = shelves
        .iter()
        .map(|(name, cases)| (*name, cases.as_slice()))
        .collect();
    let problems = support.contradictions(&named);
    for problem in &problems {
        println!("{problem}");
    }
    Ok(problems.is_empty())
}
