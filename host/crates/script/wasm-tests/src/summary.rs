use std::collections::BTreeMap;

use crate::report::{Outcome, Row};
use crate::support::{Claim, Support};

pub fn print(rows: &[Row], support: &Support, problems: &[String], whole: bool) -> bool {
    let mut suites: Vec<&str> = Vec::new();
    for row in rows {
        if !suites.contains(&row.suite) {
            suites.push(row.suite);
        }
    }
    for suite in &suites {
        let of: Vec<_> = rows.iter().filter(|row| row.suite == *suite).collect();
        let counts: Vec<_> = Outcome::ALL
            .iter()
            .map(|outcome| {
                (
                    outcome,
                    of.iter().filter(|row| row.seen.outcome == *outcome).count(),
                )
            })
            .filter(|(_, count)| *count > 0)
            .map(|(outcome, count)| format!("{count} {outcome}"))
            .collect();
        let checks: usize = of.iter().map(|row| row.seen.checks).sum();
        let failures: usize = of.iter().map(|row| row.seen.failures.len()).sum();
        println!(
            "{suite}: {} cases, {} ({checks} checks, {failures} not met)",
            of.len(),
            counts.join(", ")
        );
    }
    let listed = |title: &str, outcomes: &[Outcome]| {
        let of: Vec<_> = rows
            .iter()
            .filter(|row| row.surprise.is_none() && outcomes.contains(&row.seen.outcome))
            .collect();
        if of.is_empty() {
            return;
        }
        println!("\n{title}:");
        for row in of {
            let needs = match row.seen.needs.as_slice() {
                [] => String::new(),
                needs => format!(" (needs {})", needs.join(", ")),
            };
            let why = match (row.seen.outcome, row.seen.failures.first()) {
                (Outcome::Skipped, Some(reason)) => reason.why.as_str(),
                _ => support
                    .expected(row.suite, row.case)
                    .why
                    .unwrap_or_default(),
            };
            println!(
                "  {} {}: {}{needs}: {why}",
                row.suite, row.case, row.seen.outcome
            );
        }
    };
    listed(
        "known not to pass",
        &[Outcome::Failed, Outcome::TimedOut, Outcome::Crashed],
    );
    listed(
        "known not to run here",
        &[Outcome::Unsupported, Outcome::Skipped],
    );
    let surprises: Vec<_> = rows.iter().filter(|row| row.surprise.is_some()).collect();
    if !surprises.is_empty() {
        println!("\nunexpected:");
    }
    for row in &surprises {
        let needs = match row.seen.needs.as_slice() {
            [] => String::new(),
            needs => format!(" (needs {})", needs.join(", ")),
        };
        println!(
            "  {} {}: {}{needs}",
            row.suite,
            row.case,
            row.surprise.as_deref().unwrap_or_default()
        );
        for failure in row.seen.failures.iter().take(3) {
            println!("    {}: {}", failure.at, failure.why);
        }
        if row.seen.failures.len() > 3 {
            println!("    and {} more", row.seen.failures.len() - 3);
        }
    }
    if !problems.is_empty() {
        println!("\nrecords that disagree:");
    }
    for problem in problems {
        println!("  {problem}");
    }
    let kept = claims(rows, support, whole);
    kept && surprises.is_empty() && problems.is_empty()
}

fn claims(rows: &[Row], support: &Support, whole: bool) -> bool {
    let mut kept = true;
    let mut said = false;
    for claim in &support.claims {
        let of: Vec<_> = rows
            .iter()
            .filter(|row| claim.covers(row.suite, row.case))
            .collect();
        if of.is_empty() {
            continue;
        }
        if !said {
            println!("\nclaims:");
            said = true;
        }
        let of_kind = |outcome| of.iter().filter(|row| row.seen.outcome == outcome).count();
        let ran = of.len() - of_kind(Outcome::Skipped);
        let bad = ran - of_kind(Outcome::Passed);
        kept &= bad == 0;
        println!("  {}", verdict(claim, ran, bad, whole && ran == of.len()));
    }
    let mut unclaimed: BTreeMap<&str, usize> = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.claimed) {
        *unclaimed.entry(row.suite).or_default() += 1;
    }
    for (suite, count) in unclaimed {
        println!("  no claim covers {count} cases of {suite}");
    }
    kept
}

fn verdict(claim: &Claim, cases: usize, bad: usize, whole: bool) -> String {
    match (bad, whole) {
        (0, true) => format!("holds: {} ({cases} cases)", claim.name),
        (0, false) => format!("not disproved: {} (only {cases} cases ran)", claim.name),
        _ => format!(
            "FALSE: {} ({bad} of {cases} cases did not pass)",
            claim.name
        ),
    }
}
