// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The transaction against a platform kept in memory: a "binary" is bytes
//! naming the version it reports (`reports 0.0.3-dev.1`), or none for the
//! baseline, and `broken` in it fails every health probe. `offers a,-b,app:c`
//! is its services report: route `a` open, `b` configured but not open,
//! application `c` admitted, with `reservoir` and `meres:3` read as such.

use std::cell::RefCell;

use sha2::{Digest, Sha256};

use super::status::{Meres, Service, Services};
use super::*;

const BASELINE: &[u8] = b"baseline resident";

#[derive(Default)]
struct State {
    installed: Vec<u8>,
    previous: Option<Vec<u8>>,
    rollback: Option<Vec<u8>>,
    fail_promote: bool,
    probes: usize,
    candidate: Option<Vec<u8>>,
    running: Vec<u8>,
    restarts: Vec<Vec<u8>>,
    fail_swap: bool,
    locked: bool,
}

struct Fake(RefCell<State>);

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn reported(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let version = text.split("reports ").nth(1)?;
    Some(version.split_whitespace().next()?.to_owned())
}

fn offered(bytes: &[u8]) -> Option<Services> {
    let text = std::str::from_utf8(bytes).ok()?;
    let list = text.split("offers ").nth(1)?.split_whitespace().next()?;
    let mut services = Services {
        reservoir: "off".into(),
        meres: Meres { configured: 0, opened: 0 },
        routes: Vec::new(),
        applications: Vec::new(),
    };
    for word in list.split(',') {
        let opened = !word.starts_with('-');
        let name = word.trim_start_matches('-');
        if name == "reservoir" {
            services.reservoir = if opened { "open" } else { "unavailable" }.into();
        } else if let Some(count) = name.strip_prefix("meres:") {
            let opened = count.parse().unwrap();
            services.meres = Meres { configured: 3, opened };
        } else if let Some(app) = name.strip_prefix("app:") {
            services.applications.push(Service { name: app.into(), opened });
        } else {
            services.routes.push(Service { name: name.into(), opened });
        }
    }
    Some(services)
}

impl Platform for Fake {
    fn installed_digest(&self) -> Result<String> {
        Ok(digest(&self.0.borrow().installed))
    }
    fn previous_digest(&self) -> Result<Option<String>> {
        Ok(self.0.borrow().previous.as_deref().map(digest))
    }
    fn probe(&self) -> Result<Probe> {
        self.0.borrow_mut().probes += 1;
        let state = self.0.borrow();
        if state.running != state.installed || state.running.windows(6).any(|w| w == b"broken") {
            return Err(refuse!("unhealthy"));
        }
        Ok(Probe {
            pid: 100 + state.restarts.len() as u32,
            version: reported(&state.running),
            locked: state.locked,
            services: offered(&state.running),
        })
    }
    fn stage(&self, candidate: &mut dyn Read) -> Result<String> {
        let mut bytes = Vec::new();
        candidate.read_to_end(&mut bytes)?;
        let staged = digest(&bytes);
        self.0.borrow_mut().candidate = Some(bytes);
        Ok(staged)
    }
    fn candidate_version(&self) -> Result<String> {
        let state = self.0.borrow();
        reported(state.candidate.as_ref().unwrap()).ok_or(refuse!("no --version"))
    }
    fn rollback_digest(&self) -> Result<Option<String>> {
        Ok(self.0.borrow().rollback.as_deref().map(digest))
    }
    fn keep_rollback(&self) -> Result<()> {
        let mut state = self.0.borrow_mut();
        state.rollback = Some(state.installed.clone());
        Ok(())
    }
    fn promote(&self) -> Result<()> {
        let mut state = self.0.borrow_mut();
        if state.fail_promote {
            return Err(refuse!("promote failed"));
        }
        state.previous = Some(state.rollback.take().ok_or(refuse!("nothing kept"))?);
        Ok(())
    }
    fn forget_rollback(&self) {
        self.0.borrow_mut().rollback = None;
    }
    fn swap(&self) -> Result<()> {
        let mut state = self.0.borrow_mut();
        if state.fail_swap {
            return Err(refuse!("swap failed"));
        }
        state.installed = state.candidate.take().ok_or(refuse!("nothing staged"))?;
        Ok(())
    }
    fn restore(&self) -> Result<()> {
        let mut state = self.0.borrow_mut();
        state.installed = state.rollback.clone().ok_or(refuse!("nothing kept"))?;
        Ok(())
    }
    fn discard_candidate(&self) {
        self.0.borrow_mut().candidate = None;
    }
    fn restart(&self) -> Result<()> {
        let mut state = self.0.borrow_mut();
        state.running = state.installed.clone();
        let running = state.running.clone();
        state.restarts.push(running);
        Ok(())
    }
    fn pause(&self, _: Duration) {}
}

fn upgrade(installed: &[u8]) -> (Upgrade<Fake>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let state = State {
        installed: installed.to_vec(),
        running: installed.to_vec(),
        ..State::default()
    };
    let upgrade = Upgrade {
        platform: Fake(RefCell::new(state)),
        journal: Journal::new(dir.path()),
        baseline: Baseline {
            sha256: digest(BASELINE),
            version: "0.0.2".into(),
        },
        pace: Pace {
            attempts: 5,
            interval: Duration::ZERO,
        },
    };
    (upgrade, dir)
}

fn state(upgrade: &Upgrade<Fake>) -> std::cell::Ref<'_, State> {
    upgrade.platform.0.borrow()
}

#[test]
fn the_baseline_reports_its_version_by_digest_and_others_report_their_own() {
    let (baseline, _dir) = upgrade(BASELINE);
    assert_eq!(baseline.running_version().unwrap(), "0.0.2");
    let (reporting, _dir) = upgrade(b"reports 0.0.3-dev.1");
    assert_eq!(reporting.running_version().unwrap(), "0.0.3-dev.1");
    let (unknown, _dir) = upgrade(b"some other unreported build");
    assert!(unknown.running_version().is_err());
}

#[test]
fn a_healthy_candidate_is_applied_and_the_previous_kept() {
    let (upgrade, _dir) = upgrade(BASELINE);
    let candidate = b"reports 0.0.3-dev.1".to_vec();
    upgrade
        .install("0.0.3-dev.1", &mut candidate.as_slice())
        .unwrap();
    assert_eq!(state(&upgrade).installed, candidate);
    assert_eq!(state(&upgrade).previous.as_deref(), Some(BASELINE));
    assert_eq!(state(&upgrade).restarts, vec![candidate]);
    assert_eq!(upgrade.journal.read().unwrap(), None);
    assert_eq!(upgrade.running_version().unwrap(), "0.0.3-dev.1");
}

#[test]
fn an_unhealthy_candidate_is_rolled_back_to_the_previous() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    let broken = b"reports 0.0.3-dev.2 broken".to_vec();
    let error = upgrade
        .install("0.0.3-dev.2", &mut broken.as_slice())
        .unwrap_err();
    assert!(
        error.0.contains("previous resident was restored"),
        "{error}"
    );
    let state = state(&upgrade);
    assert_eq!(state.installed, b"reports 0.0.3-dev.1");
    assert_eq!(
        state.restarts,
        vec![broken, b"reports 0.0.3-dev.1".to_vec()]
    );
    drop(state);
    assert_eq!(upgrade.journal.read().unwrap(), None);
    assert_eq!(upgrade.running_version().unwrap(), "0.0.3-dev.1");
}

#[test]
fn a_candidate_reporting_another_version_never_reaches_the_service() {
    let (upgrade, _dir) = upgrade(BASELINE);
    let candidate = b"reports 0.0.3-dev.9".to_vec();
    assert!(
        upgrade
            .install("0.0.3-dev.1", &mut candidate.as_slice())
            .is_err()
    );
    let state = state(&upgrade);
    assert_eq!(state.installed, BASELINE);
    assert!(state.restarts.is_empty() && state.candidate.is_none());
}

#[test]
fn the_installed_bytes_again_are_refused() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    let same = b"reports 0.0.3-dev.1".to_vec();
    assert!(
        upgrade
            .install("0.0.3-dev.1", &mut same.as_slice())
            .is_err()
    );
    assert!(state(&upgrade).restarts.is_empty());
}

#[test]
fn an_unhealthy_resident_is_not_upgraded() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1 broken");
    let candidate = b"reports 0.0.3-dev.2".to_vec();
    assert!(
        upgrade
            .install("0.0.3-dev.2", &mut candidate.as_slice())
            .is_err()
    );
    assert!(state(&upgrade).restarts.is_empty());
}

#[test]
fn a_failed_swap_restores_the_previous() {
    let (upgrade, _dir) = upgrade(BASELINE);
    upgrade.platform.0.borrow_mut().fail_swap = true;
    let candidate = b"reports 0.0.3-dev.1".to_vec();
    assert!(
        upgrade
            .install("0.0.3-dev.1", &mut candidate.as_slice())
            .is_err()
    );
    assert_eq!(state(&upgrade).installed, BASELINE);
    assert_eq!(upgrade.journal.read().unwrap(), None);
}

#[test]
fn an_interrupted_swap_is_rolled_back_on_the_next_call() {
    let (upgrade, _dir) = upgrade(BASELINE);
    {
        let mut state = upgrade.platform.0.borrow_mut();
        state.rollback = Some(BASELINE.to_vec());
        state.installed = b"reports 0.0.3-dev.1 broken".to_vec();
    }
    upgrade
        .journal
        .write(&Pending {
            previous_sha256: digest(BASELINE),
            previous_version: "0.0.2".into(),
            version: "0.0.3-dev.1".into(),
        })
        .unwrap();
    assert_eq!(upgrade.running_version().unwrap(), "0.0.2");
    assert_eq!(state(&upgrade).installed, BASELINE);
    assert_eq!(upgrade.journal.read().unwrap(), None);
}

#[test]
fn a_tampered_rollback_is_not_restored() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1 broken");
    upgrade.platform.0.borrow_mut().rollback = Some(b"something else".to_vec());
    upgrade
        .journal
        .write(&Pending {
            previous_sha256: digest(BASELINE),
            previous_version: "0.0.2".into(),
            version: "0.0.3-dev.1".into(),
        })
        .unwrap();
    assert!(upgrade.running_version().is_err());
    assert_eq!(state(&upgrade).installed, b"reports 0.0.3-dev.1 broken");
    assert!(upgrade.journal.read().unwrap().is_some());
}

#[test]
fn a_malformed_version_is_refused() {
    let (upgrade, _dir) = upgrade(BASELINE);
    for version in ["", "1.2", "0.0.3 dev", "0.0.3/../x"] {
        assert!(
            upgrade.install(version, &mut &b"x"[..]).is_err(),
            "{version:?}"
        );
    }
}

#[test]
fn a_locked_resident_reports_its_version_but_is_not_upgraded() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    upgrade.platform.0.borrow_mut().locked = true;
    assert_eq!(upgrade.running_version().unwrap(), "0.0.3-dev.1");
    let candidate = b"reports 0.0.3-dev.2".to_vec();
    let error = upgrade
        .install("0.0.3-dev.2", &mut candidate.as_slice())
        .unwrap_err();
    assert!(error.0.contains("unlock it in Djinn"), "{error}");
    let state = state(&upgrade);
    assert_eq!(state.installed, b"reports 0.0.3-dev.1");
    assert!(state.restarts.is_empty() && state.candidate.is_none());
    assert!(state.previous.is_none() && state.rollback.is_none());
    drop(state);
    assert_eq!(upgrade.journal.read().unwrap(), None);
}

/// D59, D73: a failed install leaves the kept previous binary as it was, and
/// a healthy one replaces it.
#[test]
fn a_failed_install_does_not_replace_the_kept_binary() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    upgrade.platform.0.borrow_mut().previous = Some(BASELINE.to_vec());
    let broken = b"reports 0.0.3-dev.2 broken".to_vec();
    upgrade
        .install("0.0.3-dev.2", &mut broken.as_slice())
        .unwrap_err();
    assert_eq!(state(&upgrade).previous.as_deref(), Some(BASELINE));
    assert_eq!(state(&upgrade).installed, b"reports 0.0.3-dev.1");
    assert_eq!(state(&upgrade).rollback, None);
    let next = b"reports 0.0.3-dev.3".to_vec();
    upgrade
        .install("0.0.3-dev.3", &mut next.as_slice())
        .unwrap();
    assert_eq!(
        state(&upgrade).previous.as_deref(),
        Some(&b"reports 0.0.3-dev.1"[..])
    );
    assert_eq!(state(&upgrade).rollback, None);
}

/// Stopped between making the old binary the previous one and clearing the
/// journal, the install was healthy: the next call accepts it.
#[test]
fn an_install_interrupted_after_it_was_accepted_stays() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    upgrade.platform.0.borrow_mut().previous = Some(BASELINE.to_vec());
    upgrade
        .journal
        .write(&Pending {
            previous_sha256: digest(BASELINE),
            previous_version: "0.0.2".into(),
            version: "0.0.3-dev.1".into(),
        })
        .unwrap();
    assert_eq!(upgrade.running_version().unwrap(), "0.0.3-dev.1");
    assert!(state(&upgrade).restarts.is_empty());
    assert_eq!(upgrade.journal.read().unwrap(), None);
}

#[test]
fn a_kept_binary_that_cannot_be_stored_rolls_the_install_back() {
    let (upgrade, _dir) = upgrade(b"reports 0.0.3-dev.1");
    upgrade.platform.0.borrow_mut().previous = Some(BASELINE.to_vec());
    upgrade.platform.0.borrow_mut().fail_promote = true;
    let next = b"reports 0.0.3-dev.2".to_vec();
    let error = upgrade
        .install("0.0.3-dev.2", &mut next.as_slice())
        .unwrap_err();
    assert!(error.0.contains("previous resident was restored"), "{error}");
    assert_eq!(state(&upgrade).installed, b"reports 0.0.3-dev.1");
    assert_eq!(state(&upgrade).previous.as_deref(), Some(BASELINE));
}

/// D59: the new build is healthy by version, ready and agent, and rolled back
/// for what it lost, whichever kind of service that is.
#[test]
fn a_build_that_lost_an_open_service_is_rolled_back() {
    let before = "reports 0.0.3-dev.1 offers reservoir,meres:3,inference.ask,-site,app:turnstone";
    for (after, lost) in [
        ("-reservoir,meres:3,inference.ask,app:turnstone", "the reservoir (unavailable)"),
        ("meres:3,inference.ask,app:turnstone", "the reservoir (off)"),
        ("reservoir,meres:2,inference.ask,app:turnstone", "meres (2 open, 3 before)"),
        ("reservoir,meres:3,-inference.ask,app:turnstone", "route inference.ask (did not open)"),
        ("reservoir,meres:3,app:turnstone", "route inference.ask (not configured)"),
        ("reservoir,meres:3,inference.ask,-app:turnstone", "application turnstone (did not open)"),
        ("reservoir,meres:3,inference.ask", "application turnstone (not configured)"),
    ] {
        let (upgrade, _dir) = upgrade(before.as_bytes());
        let next = format!("reports 0.0.3-dev.2 offers {after}");
        let error = upgrade
            .install("0.0.3-dev.2", &mut next.as_bytes())
            .unwrap_err();
        assert!(error.0.contains(lost), "{after}: {error}");
        assert!(error.0.contains("previous resident was restored"), "{error}");
        assert_eq!(state(&upgrade).installed, before.as_bytes());
        assert_eq!(upgrade.journal.read().unwrap(), None);
        // It was asked again for the whole pace: a late service is waited for.
        assert!(state(&upgrade).probes > upgrade.pace.attempts as usize);
    }
}

/// What was configured and not open before was not lost; new services and
/// another order are no difference.
#[test]
fn a_build_with_every_open_service_is_applied() {
    let (upgrade, _dir) =
        upgrade(b"reports 0.0.3-dev.1 offers reservoir,meres:2,-site,inference.ask,app:turnstone");
    let next = b"reports 0.0.3-dev.2 offers new,app:turnstone,inference.ask,meres:3,reservoir";
    let check = upgrade.install("0.0.3-dev.2", &mut &next[..]).unwrap();
    assert_eq!(check, ServicesCheck::Compared);
    assert_eq!(state(&upgrade).installed, next);
}

/// D73: with a report missing on either side the check is the one before
/// D59, and its output says so.
#[test]
fn without_both_reports_services_are_not_compared_and_it_says_so() {
    for (before, after, expected) in [
        ("reports 0.0.3-dev.1", "reports 0.0.3-dev.2 offers a", ServicesCheck::NoneBefore),
        ("reports 0.0.3-dev.1 offers a", "reports 0.0.3-dev.2", ServicesCheck::NoneAfter),
        ("reports 0.0.3-dev.1", "reports 0.0.3-dev.2", ServicesCheck::NoneBefore),
    ] {
        let (upgrade, _dir) = upgrade(before.as_bytes());
        let check = upgrade
            .install("0.0.3-dev.2", &mut after.as_bytes())
            .unwrap();
        assert_eq!(check, expected);
        assert!(check.to_string().contains("services were not compared"), "{check}");
        assert_eq!(state(&upgrade).installed, after.as_bytes());
    }
}
